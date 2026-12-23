//! Playback state, queue management, and player command/event contracts.

use crate::ids::{CoverArtId, TrackId};
use crate::library::Track;

/// High-level playback state exposed across audio, desktop, and UI layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
}

/// Repeat behavior when navigating or finishing tracks in the playback queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

/// Clamps a requested volume percentage into the valid `0..=100` range.
#[must_use]
pub const fn clamp_volume_percent(volume: u8) -> u8 {
    if volume > 100 { 100 } else { volume }
}

/// Clamps an equalizer band gain in decibels into `-12..=12`.
#[must_use]
pub const fn clamp_band_db(db: i8) -> i8 {
    if db < -12 {
        -12
    } else if db > 12 {
        12
    } else {
        db
    }
}

/// 5-band peaking equalizer configuration shared across core, audio, and UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EqSettings {
    pub enabled: bool,
    pub bands_db: [i8; 5],
}

impl EqSettings {
    /// Returns a copy with all band gains clamped to `-12..=12` dB.
    #[must_use]
    pub const fn clamped(self) -> Self {
        Self {
            enabled: self.enabled,
            bands_db: [
                clamp_band_db(self.bands_db[0]),
                clamp_band_db(self.bands_db[1]),
                clamp_band_db(self.bands_db[2]),
                clamp_band_db(self.bands_db[3]),
                clamp_band_db(self.bands_db[4]),
            ],
        }
    }
}

/// Lightweight track entry stored in the playback queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    pub track_id: TrackId,
    pub title: String,
    pub artist_name: String,
    pub album_title: Option<String>,
    pub duration_ms: u64,
    pub cover_art_id: Option<CoverArtId>,
}

impl QueueItem {
    /// Builds a queue entry from full track metadata.
    #[must_use]
    pub fn from_track(track: &Track) -> Self {
        Self {
            track_id: track.id.clone(),
            title: track.title.clone(),
            artist_name: track.artist_name.clone(),
            album_title: track.album_title.clone(),
            duration_ms: track.duration_ms,
            cover_art_id: track.cover_art_id.clone(),
        }
    }
}

/// Ordered playback queue with active cursor, repeat mode, and shuffle flag.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlayQueue {
    items: Vec<QueueItem>,
    current_index: Option<usize>,
    repeat: RepeatMode,
    shuffle: bool,
}

impl PlayQueue {
    /// Creates an empty queue with repeat off and shuffle disabled.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` if the queue contains no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns the number of items in the queue.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns a slice of all queued items.
    #[must_use]
    pub fn items(&self) -> &[QueueItem] {
        &self.items
    }

    /// Returns the currently active queue item, if any.
    #[must_use]
    pub fn current(&self) -> Option<&QueueItem> {
        self.current_index.and_then(|idx| self.items.get(idx))
    }

    /// Returns the active cursor index, if any.
    #[must_use]
    pub const fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    /// Returns the current repeat mode.
    #[must_use]
    pub const fn repeat_mode(&self) -> RepeatMode {
        self.repeat
    }

    /// Sets the repeat mode.
    pub const fn set_repeat_mode(&mut self, mode: RepeatMode) {
        self.repeat = mode;
    }

    /// Returns whether shuffle is enabled.
    #[must_use]
    pub const fn is_shuffle(&self) -> bool {
        self.shuffle
    }

    /// Enables or disables shuffle mode.
    pub const fn set_shuffle(&mut self, enabled: bool) {
        self.shuffle = enabled;
    }

    /// Replaces the entire queue and optionally selects `start_index` if in bounds.
    pub fn replace(
        &mut self,
        items: Vec<QueueItem>,
        start_index: Option<usize>,
    ) -> Option<&QueueItem> {
        self.items = items;
        self.current_index = start_index.filter(|&idx| idx < self.items.len());
        self.current()
    }

    /// Appends an item to the end of the queue without changing the active cursor.
    pub fn enqueue(&mut self, item: QueueItem) {
        self.items.push(item);
    }

    /// Inserts an item immediately after the active item, or at index `0` if none is active.
    pub fn insert_next(&mut self, item: QueueItem) {
        let insert_at = self.current_index.map_or(0, |idx| idx + 1);
        self.items.insert(insert_at.min(self.items.len()), item);
    }

    /// Removes the item at `index`, keeping `current_index` consistent.
    pub fn remove(&mut self, index: usize) -> Option<QueueItem> {
        if index >= self.items.len() {
            return None;
        }
        let removed = self.items.remove(index);
        if let Some(curr) = self.current_index {
            if index < curr {
                self.current_index = Some(curr - 1);
            } else if index == curr && curr >= self.items.len() {
                self.current_index = None;
            }
        }
        Some(removed)
    }

    /// Selects the item at `index` if in bounds.
    pub fn select(&mut self, index: usize) -> Option<&QueueItem> {
        if index >= self.items.len() {
            return None;
        }
        self.current_index = Some(index);
        self.current()
    }

    /// Advances to the next item according to `repeat_mode`.
    ///
    /// With [`RepeatMode::Off`], advancing past the last item clears `current_index` and returns
    /// `None`.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&QueueItem> {
        if self.items.is_empty() {
            self.current_index = None;
            return None;
        }
        let next_idx = match self.current_index {
            None => Some(0),
            Some(curr) if self.repeat == RepeatMode::One => Some(curr),
            Some(curr) if curr + 1 < self.items.len() => Some(curr + 1),
            Some(_) if self.repeat == RepeatMode::All => Some(0),
            Some(_) => None,
        };
        self.current_index = next_idx;
        self.current()
    }

    /// Moves to the previous item according to `repeat_mode`.
    ///
    /// With [`RepeatMode::Off`], moving backward from index `0` keeps `current_index` at
    /// `Some(0)` and returns `None`.
    pub fn previous(&mut self) -> Option<&QueueItem> {
        if self.items.is_empty() {
            self.current_index = None;
            return None;
        }
        match self.current_index {
            None => {
                self.current_index = Some(self.items.len() - 1);
                self.current()
            }
            Some(curr) if self.repeat == RepeatMode::One => self.items.get(curr),
            Some(curr) if curr > 0 => {
                self.current_index = Some(curr - 1);
                self.current()
            }
            Some(_) if self.repeat == RepeatMode::All => {
                self.current_index = Some(self.items.len() - 1);
                self.current()
            }
            Some(_) => {
                self.current_index = Some(0);
                None
            }
        }
    }

    /// Moves an item from `from` to `to`, keeping `current_index` pointing at the same track.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        if let Some(curr) = self.current_index {
            if curr == from {
                self.current_index = Some(to);
            } else if from < curr && curr <= to {
                self.current_index = Some(curr - 1);
            } else if to <= curr && curr < from {
                self.current_index = Some(curr + 1);
            }
        }
        true
    }

    /// Shuffles upcoming items using deterministic xorshift64 (preserving the currently playing
    /// track at `current_index`).
    pub fn shuffle_upcoming(&mut self, seed: u64) {
        let start = self.current_index.map_or(0, |idx| idx + 1);
        if start + 1 >= self.items.len() {
            return;
        }
        let mut state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        let len = self.items.len();
        for i in (start + 1..len).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let span = (i - start) + 1;
            let span_u64 = u64::try_from(span).unwrap_or(1);
            let offset = usize::try_from(state % span_u64).unwrap_or(0);
            self.items.swap(i, start + offset);
        }
    }

    /// Returns the total duration of all queued items in milliseconds.
    #[must_use]
    pub fn total_duration_ms(&self) -> u64 {
        self.items
            .iter()
            .fold(0_u64, |acc, item| acc.saturating_add(item.duration_ms))
    }

    /// Clears all items and resets `current_index` to `None`.
    pub fn clear(&mut self) {
        self.items.clear();
        self.current_index = None;
    }
}

/// Commands dispatched from UI or desktop integrations (e.g. MPRIS) to the player controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerCommand {
    PlayTrack(TrackId),
    Pause,
    Resume,
    TogglePlayPause,
    Stop,
    NextTrack,
    PreviousTrack,
    SeekMs(u64),
    SetVolumePercent(u8),
    SetRepeatMode(RepeatMode),
    SetShuffle(bool),
    SetEq(EqSettings),
}

/// Events emitted by the player controller to UI and desktop integrations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerEvent {
    StateChanged(PlaybackState),
    TrackChanged(Option<TrackId>),
    PositionMs(u64),
    DurationMs(u64),
    VolumeChanged(u8),
    QueueChanged,
    Error(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(id: &str) -> QueueItem {
        QueueItem {
            track_id: TrackId::new(id),
            title: format!("Track {id}"),
            artist_name: String::from("Artist"),
            album_title: Some(String::from("Album")),
            duration_ms: 180_000,
            cover_art_id: None,
        }
    }

    #[test]
    fn playback_state_defaults_to_stopped() {
        assert_eq!(PlaybackState::default(), PlaybackState::Stopped);
    }

    #[test]
    fn clamp_volume_caps_above_hundred() {
        assert_eq!(clamp_volume_percent(0), 0);
        assert_eq!(clamp_volume_percent(50), 50);
        assert_eq!(clamp_volume_percent(100), 100);
        assert_eq!(clamp_volume_percent(150), 100);
        assert_eq!(clamp_volume_percent(u8::MAX), 100);
    }

    #[test]
    fn queue_replace_enqueue_insert_next_and_clear() {
        let mut queue = PlayQueue::new();
        assert!(queue.is_empty());
        assert_eq!(queue.next(), None);
        assert_eq!(queue.previous(), None);

        queue.insert_next(sample_item("first"));
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.items()[0].track_id, TrackId::new("first"));

        assert_eq!(
            queue.replace(vec![sample_item("a"), sample_item("b")], Some(9)),
            None
        );
        assert_eq!(queue.current_index(), None);

        let selected = queue.replace(vec![sample_item("a"), sample_item("b")], Some(0));
        assert_eq!(selected.map(|i| i.track_id.as_str()), Some("a"));

        queue.insert_next(sample_item("next"));
        queue.enqueue(sample_item("last"));
        let order: Vec<&str> = queue.items().iter().map(|i| i.track_id.as_str()).collect();
        assert_eq!(order, vec!["a", "next", "b", "last"]);

        queue.clear();
        assert!(queue.is_empty());
        assert_eq!(queue.current_index(), None);
    }

    #[test]
    fn queue_remove_adjusts_current_index() {
        let mut queue = PlayQueue::new();
        queue.replace(
            vec![sample_item("a"), sample_item("b"), sample_item("c")],
            Some(1),
        );

        assert_eq!(queue.remove(99), None);
        assert_eq!(queue.remove(0).map(|i| i.track_id), Some(TrackId::new("a")));
        assert_eq!(queue.current_index(), Some(0));
        assert_eq!(queue.current().map(|i| i.track_id.as_str()), Some("b"));

        assert_eq!(queue.select(1).map(|i| i.track_id.as_str()), Some("c"));
        assert_eq!(queue.remove(1).map(|i| i.track_id), Some(TrackId::new("c")));
        assert_eq!(queue.current_index(), None);
    }

    #[test]
    fn queue_next_and_previous_respect_repeat_modes() {
        let mut queue = PlayQueue::new();
        queue.replace(vec![sample_item("1"), sample_item("2")], Some(0));

        // RepeatMode::Off
        assert_eq!(queue.previous(), None);
        assert_eq!(queue.current_index(), Some(0));
        assert_eq!(queue.next().map(|i| i.track_id.as_str()), Some("2"));
        assert_eq!(queue.next(), None);
        assert_eq!(queue.current_index(), None);
        assert_eq!(queue.previous().map(|i| i.track_id.as_str()), Some("2"));

        // RepeatMode::All
        queue.set_repeat_mode(RepeatMode::All);
        assert_eq!(queue.next().map(|i| i.track_id.as_str()), Some("1"));
        assert_eq!(queue.previous().map(|i| i.track_id.as_str()), Some("2"));

        // RepeatMode::One
        queue.set_repeat_mode(RepeatMode::One);
        assert_eq!(queue.next().map(|i| i.track_id.as_str()), Some("2"));
        assert_eq!(queue.previous().map(|i| i.track_id.as_str()), Some("2"));
    }

    #[test]
    fn queue_item_from_track_copies_display_fields() {
        let track = Track {
            id: TrackId::new("t-42"),
            title: String::from("Dayvan Cowboy"),
            album_id: None,
            album_title: Some(String::from("The Campfire Headphase")),
            artist_id: None,
            artist_name: String::from("Boards of Canada"),
            track_number: Some(4),
            disc_number: Some(1),
            duration_ms: 300_000,
            bit_rate_kbps: Some(900),
            sample_rate_hz: Some(44_100),
            bit_depth: Some(16),
            channels: Some(2),
            content_type: Some(String::from("audio/flac")),
            suffix: Some(String::from("flac")),
            size_bytes: Some(33_000_000),
            cover_art_id: Some(CoverArtId::new("cov-1")),
            starred: true,
            replay_gain_track_db: Some(-6.2),
            replay_gain_album_db: Some(-5.8),
        };

        let item = QueueItem::from_track(&track);
        assert_eq!(item.track_id, track.id);
        assert_eq!(item.title, track.title);
        assert_eq!(item.artist_name, track.artist_name);
        assert_eq!(item.album_title, track.album_title);
        assert_eq!(item.duration_ms, track.duration_ms);
        assert_eq!(item.cover_art_id, track.cover_art_id);
    }

    #[test]
    fn queue_move_shuffle_and_total_duration() {
        let mut queue = PlayQueue::new();
        queue.replace(
            vec![
                sample_item("a"),
                sample_item("b"),
                sample_item("c"),
                sample_item("d"),
            ],
            Some(1),
        );
        assert_eq!(queue.total_duration_ms(), 720_000);

        assert!(queue.move_item(0, 2));
        let order: Vec<&str> = queue.items().iter().map(|i| i.track_id.as_str()).collect();
        assert_eq!(order, vec!["b", "c", "a", "d"]);
        assert_eq!(queue.current().map(|i| i.track_id.as_str()), Some("b"));

        queue.shuffle_upcoming(42);
        assert_eq!(queue.current().map(|i| i.track_id.as_str()), Some("b"));
        assert_eq!(queue.len(), 4);
    }
}
