//! Cross-platform `MPRIS` 2 state model, conversions, and command/event bridge.

use std::fmt::Write as _;
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, RwLock};

use psyonic_core::{
    PlaybackState, PlayerCommand, PlayerEvent, RepeatMode, Track, TrackId, clamp_volume_percent,
};

use crate::DesktopBridge;
use crate::error::DesktopError;

/// Base `D-Bus` bus name prefix registered by Psyonic.
pub const MPRIS_BUS_NAME_PREFIX: &str = "org.mpris.MediaPlayer2.psyonic";

/// Standard `MPRIS` 2 `D-Bus` object path.
pub const MPRIS_OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";

/// Standard `MPRIS` 2 sentinel path used when no track is active.
pub const MPRIS_NO_TRACK_PATH: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

/// Track metadata exposed over `MPRIS`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NowPlayingMetadata {
    pub track_id: Option<TrackId>,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: u64,
    pub art_url: Option<String>,
}

impl NowPlayingMetadata {
    /// Converts a core [`Track`] and optional artwork URL into `MPRIS` metadata.
    #[must_use]
    pub fn from_track(track: &Track, art_url: Option<String>) -> Self {
        let artists = if track.artist_name.is_empty() {
            Vec::new()
        } else {
            vec![track.artist_name.clone()]
        };
        Self {
            track_id: Some(track.id.clone()),
            title: track.title.clone(),
            artists,
            album: track.album_title.clone(),
            duration_ms: track.duration_ms,
            art_url,
        }
    }
}

/// Snapshot of player state mapped to `MPRIS` 2 properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MprisSnapshot {
    pub playback_state: PlaybackState,
    pub repeat_mode: RepeatMode,
    pub shuffle: bool,
    pub volume_percent: u8,
    pub position_ms: u64,
    pub metadata: NowPlayingMetadata,
    pub can_go_next: bool,
    pub can_go_previous: bool,
}

impl Default for MprisSnapshot {
    fn default() -> Self {
        Self {
            playback_state: PlaybackState::Stopped,
            repeat_mode: RepeatMode::Off,
            shuffle: false,
            volume_percent: 100,
            position_ms: 0,
            metadata: NowPlayingMetadata::default(),
            can_go_next: false,
            can_go_previous: false,
        }
    }
}

impl MprisSnapshot {
    /// Maps [`PlaybackState`] to the `MPRIS` `PlaybackStatus` string.
    #[must_use]
    pub const fn playback_status_str(&self) -> &'static str {
        match self.playback_state {
            PlaybackState::Playing => "Playing",
            PlaybackState::Paused | PlaybackState::Loading => "Paused",
            PlaybackState::Stopped => "Stopped",
        }
    }

    /// Maps [`RepeatMode`] to the `MPRIS` `LoopStatus` string.
    #[must_use]
    pub const fn loop_status_str(&self) -> &'static str {
        match self.repeat_mode {
            RepeatMode::Off => "None",
            RepeatMode::All => "Playlist",
            RepeatMode::One => "Track",
        }
    }

    /// Returns the volume normalized to `0.0..=1.0`.
    #[must_use]
    pub fn volume_f64(&self) -> f64 {
        f64::from(self.volume_percent) / 100.0
    }

    /// Returns the current position in microseconds clamped to `i64::MAX`.
    #[must_use]
    pub fn position_us(&self) -> i64 {
        let us = self.position_ms.saturating_mul(1_000);
        i64::try_from(us).unwrap_or(i64::MAX)
    }

    /// Returns the active track length in microseconds clamped to `i64::MAX`.
    #[must_use]
    pub fn length_us(&self) -> i64 {
        let us = self.metadata.duration_ms.saturating_mul(1_000);
        i64::try_from(us).unwrap_or(i64::MAX)
    }

    /// Builds a valid `D-Bus` object path representing the current track.
    #[must_use]
    pub fn mpris_track_object_path(&self) -> String {
        let Some(ref id) = self.metadata.track_id else {
            return String::from(MPRIS_NO_TRACK_PATH);
        };
        if id.is_empty() {
            return String::from(MPRIS_NO_TRACK_PATH);
        }
        let mut path = String::with_capacity(19 + id.as_str().len() * 2);
        path.push_str("/dev/psyonic/track/");
        for byte in id.as_str().as_bytes() {
            let _ = write!(&mut path, "{byte:02x}");
        }
        path
    }

    /// Applies an incoming [`PlayerEvent`] to this snapshot.
    pub fn apply_player_event(&mut self, event: &PlayerEvent) {
        match event {
            PlayerEvent::StateChanged(state) => {
                self.playback_state = *state;
            }
            PlayerEvent::TrackChanged(Some(id)) => {
                if self.metadata.track_id.as_ref() != Some(id) {
                    self.metadata.track_id = Some(id.clone());
                    self.position_ms = 0;
                }
            }
            PlayerEvent::TrackChanged(None) => {
                self.metadata = NowPlayingMetadata::default();
                self.position_ms = 0;
            }
            PlayerEvent::PositionMs(ms) => {
                self.position_ms = *ms;
            }
            PlayerEvent::DurationMs(ms) => {
                self.metadata.duration_ms = *ms;
            }
            PlayerEvent::VolumeChanged(vol) => {
                self.volume_percent = clamp_volume_percent(*vol);
            }
            PlayerEvent::QueueChanged | PlayerEvent::Error(_) => {}
        }
    }
}

/// Parses an `MPRIS` `LoopStatus` string into a [`RepeatMode`].
#[must_use]
pub fn parse_loop_status(status: &str) -> Option<RepeatMode> {
    match status {
        "None" => Some(RepeatMode::Off),
        "Playlist" => Some(RepeatMode::All),
        "Track" => Some(RepeatMode::One),
        _ => None,
    }
}

/// Converts an `MPRIS` floating-point volume (`0.0..=1.0`) to a clamped percentage (`0..=100`).
#[must_use]
pub fn mpris_volume_to_percent(volume: f64) -> u8 {
    if !volume.is_finite() || volume <= 0.0 {
        return 0;
    }
    if volume >= 1.0 {
        return 100;
    }
    let scaled = (volume * 100.0).round();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let percent = scaled as u8;
    clamp_volume_percent(percent)
}

/// Applies a signed microsecond seek delta to `current_ms`, clamping within track bounds.
#[must_use]
pub fn apply_seek_offset_ms(current_ms: u64, offset_us: i64, duration_ms: u64) -> u64 {
    let delta_ms = i128::from(offset_us / 1_000);
    let target = i128::from(current_ms).saturating_add(delta_ms);
    let clamped_nonneg = if target < 0 {
        0_u64
    } else {
        u64::try_from(target).unwrap_or(u64::MAX)
    };
    if duration_ms > 0 {
        clamped_nonneg.min(duration_ms)
    } else {
        clamped_nonneg
    }
}

/// Thread-safe bridge connecting `MPRIS` callbacks to the player command channel and event stream.
#[derive(Clone)]
pub struct MprisStateBridge {
    state: Arc<RwLock<MprisSnapshot>>,
    command_tx: SyncSender<PlayerCommand>,
}

impl MprisStateBridge {
    /// Creates a new bridge forwarding `MPRIS` actions to `command_tx`.
    #[must_use]
    pub fn new(command_tx: SyncSender<PlayerCommand>) -> Self {
        Self {
            state: Arc::new(RwLock::new(MprisSnapshot::default())),
            command_tx,
        }
    }

    /// Returns a cloned copy of the current [`MprisSnapshot`].
    #[must_use]
    pub fn snapshot(&self) -> MprisSnapshot {
        self.state
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Updates displayed now-playing track metadata.
    pub fn update_metadata(&self, metadata: NowPlayingMetadata) {
        if let Ok(mut guard) = self.state.write() {
            guard.metadata = metadata;
        }
    }

    /// Updates `CanGoNext` / `CanGoPrevious` flags based on queue state.
    pub fn update_queue_capabilities(&self, can_go_next: bool, can_go_previous: bool) {
        if let Ok(mut guard) = self.state.write() {
            guard.can_go_next = can_go_next;
            guard.can_go_previous = can_go_previous;
        }
    }

    /// Updates repeat and shuffle state exposed via `MPRIS`.
    pub fn update_repeat_shuffle(&self, repeat: RepeatMode, shuffle: bool) {
        if let Ok(mut guard) = self.state.write() {
            guard.repeat_mode = repeat;
            guard.shuffle = shuffle;
        }
    }

    /// Dispatches a [`PlayerCommand`] without blocking the caller.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopError::CommandDispatchFailed`] if the command channel is full or closed.
    pub fn dispatch_command(&self, command: PlayerCommand) -> Result<(), DesktopError> {
        self.command_tx
            .try_send(command)
            .map_err(|_| DesktopError::CommandDispatchFailed)
    }
}

impl DesktopBridge for MprisStateBridge {
    fn on_player_event(&mut self, event: &PlayerEvent) {
        if let Ok(mut guard) = self.state.write() {
            guard.apply_player_event(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use psyonic_core::{AlbumId, ArtistId, CoverArtId};

    use super::*;

    #[test]
    fn playback_and_loop_status_mappings_round_trip() {
        let mut snap = MprisSnapshot::default();
        assert_eq!(snap.playback_status_str(), "Stopped");
        snap.playback_state = PlaybackState::Loading;
        assert_eq!(snap.playback_status_str(), "Paused");
        snap.playback_state = PlaybackState::Playing;
        assert_eq!(snap.playback_status_str(), "Playing");

        for (mode, expected) in [
            (RepeatMode::Off, "None"),
            (RepeatMode::All, "Playlist"),
            (RepeatMode::One, "Track"),
        ] {
            snap.repeat_mode = mode;
            assert_eq!(snap.loop_status_str(), expected);
            assert_eq!(parse_loop_status(expected), Some(mode));
        }
        assert_eq!(parse_loop_status("Invalid"), None);
    }

    #[test]
    fn volume_and_seek_conversions_handle_edge_cases() {
        assert_eq!(mpris_volume_to_percent(-1.0), 0);
        assert_eq!(mpris_volume_to_percent(0.0), 0);
        assert_eq!(mpris_volume_to_percent(0.5), 50);
        assert_eq!(mpris_volume_to_percent(1.0), 100);
        assert_eq!(mpris_volume_to_percent(2.5), 100);
        assert_eq!(mpris_volume_to_percent(f64::NAN), 0);

        assert_eq!(apply_seek_offset_ms(10_000, 5_000_000, 30_000), 15_000);
        assert_eq!(apply_seek_offset_ms(10_000, 50_000_000, 30_000), 30_000);
        assert_eq!(apply_seek_offset_ms(5_000, -10_000_000, 30_000), 0);
        assert_eq!(apply_seek_offset_ms(5_000, 2_000_000, 0), 7_000);
    }

    #[test]
    fn track_object_path_encodes_arbitrary_ids() {
        let mut snap = MprisSnapshot::default();
        assert_eq!(snap.mpris_track_object_path(), MPRIS_NO_TRACK_PATH);

        snap.metadata.track_id = Some(TrackId::new("trk-1/a b"));
        let path = snap.mpris_track_object_path();
        assert!(path.starts_with("/dev/psyonic/track/"));
        assert!(!path.contains(' '));
        assert!(!path.contains('-'));
        assert!(
            path["/dev/psyonic/track/".len()..]
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        );
    }

    #[test]
    fn bridge_applies_events_and_dispatches_commands() -> Result<(), DesktopError> {
        let (tx, rx) = mpsc::sync_channel(8);
        let mut bridge = MprisStateBridge::new(tx);

        let track = Track {
            id: TrackId::new("t-1"),
            title: String::from("Roygbiv"),
            album_id: Some(AlbumId::new("a-1")),
            album_title: Some(String::from("Music Has the Right to Children")),
            artist_id: Some(ArtistId::new("ar-1")),
            artist_name: String::from("Boards of Canada"),
            track_number: Some(5),
            disc_number: Some(1),
            duration_ms: 151_000,
            bit_rate_kbps: Some(900),
            sample_rate_hz: Some(44_100),
            bit_depth: Some(16),
            channels: Some(2),
            content_type: Some(String::from("audio/flac")),
            suffix: Some(String::from("flac")),
            size_bytes: Some(15_000_000),
            cover_art_id: Some(CoverArtId::new("c-1")),
            starred: false,
            replay_gain_track_db: None,
            replay_gain_album_db: None,
        };
        bridge.update_metadata(NowPlayingMetadata::from_track(&track, None));
        bridge.on_player_event(&PlayerEvent::StateChanged(PlaybackState::Playing));
        bridge.on_player_event(&PlayerEvent::PositionMs(12_000));
        bridge.on_player_event(&PlayerEvent::VolumeChanged(140));

        let snap = bridge.snapshot();
        assert_eq!(snap.playback_status_str(), "Playing");
        assert_eq!(snap.position_us(), 12_000_000);
        assert_eq!(snap.length_us(), 151_000_000);
        assert_eq!(snap.volume_percent, 100);
        assert_eq!(snap.metadata.title, "Roygbiv");

        bridge.dispatch_command(PlayerCommand::TogglePlayPause)?;
        assert_eq!(rx.try_recv().ok(), Some(PlayerCommand::TogglePlayPause));
        Ok(())
    }
}
