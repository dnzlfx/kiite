//! Linux `MPRIS` 2 `D-Bus` server implemented via `zbus`.

use std::collections::HashMap;

use psyonic_core::PlayerCommand;
use zbus::connection::Builder as ConnectionBuilder;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedValue, Str, Value};
use zbus::{Connection, fdo, interface};

use crate::error::DesktopError;
use crate::mpris_state::{
    MPRIS_BUS_NAME_PREFIX, MPRIS_NO_TRACK_PATH, MPRIS_OBJECT_PATH, MprisStateBridge,
    apply_seek_offset_ms, mpris_volume_to_percent, parse_loop_status,
};

struct MediaPlayer2Root;

#[interface(name = "org.mpris.MediaPlayer2")]
impl MediaPlayer2Root {
    #[allow(clippy::unused_self)]
    fn raise(&self) {}

    #[allow(clippy::unused_self)]
    fn quit(&self) {}

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn identity(&self) -> String {
        String::from("Psyonic")
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn desktop_entry(&self) -> String {
        String::from("psyonic")
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec![
            String::from("audio/flac"),
            String::from("audio/mpeg"),
            String::from("audio/ogg"),
            String::from("audio/aac"),
            String::from("audio/wav"),
        ]
    }
}

struct MediaPlayer2Player {
    bridge: MprisStateBridge,
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl MediaPlayer2Player {
    fn next(&self) -> fdo::Result<()> {
        self.bridge
            .dispatch_command(PlayerCommand::NextTrack)
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    fn previous(&self) -> fdo::Result<()> {
        self.bridge
            .dispatch_command(PlayerCommand::PreviousTrack)
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    fn pause(&self) -> fdo::Result<()> {
        self.bridge
            .dispatch_command(PlayerCommand::Pause)
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    fn play_pause(&self) -> fdo::Result<()> {
        self.bridge
            .dispatch_command(PlayerCommand::TogglePlayPause)
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    fn stop(&self) -> fdo::Result<()> {
        self.bridge
            .dispatch_command(PlayerCommand::Stop)
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    fn play(&self) -> fdo::Result<()> {
        self.bridge
            .dispatch_command(PlayerCommand::Resume)
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    fn seek(&self, offset_us: i64) -> fdo::Result<()> {
        let snap = self.bridge.snapshot();
        let target_ms =
            apply_seek_offset_ms(snap.position_ms, offset_us, snap.metadata.duration_ms);
        self.bridge
            .dispatch_command(PlayerCommand::SeekMs(target_ms))
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    #[allow(clippy::needless_pass_by_value)]
    fn set_position(&self, track_id: ObjectPath<'_>, position_us: i64) -> fdo::Result<()> {
        let _ = track_id;
        let target_ms = if position_us <= 0 {
            0_u64
        } else {
            u64::try_from(position_us / 1_000).unwrap_or(0)
        };
        self.bridge
            .dispatch_command(PlayerCommand::SeekMs(target_ms))
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    #[zbus(property)]
    fn playback_status(&self) -> String {
        String::from(self.bridge.snapshot().playback_status_str())
    }

    #[zbus(property)]
    fn loop_status(&self) -> String {
        String::from(self.bridge.snapshot().loop_status_str())
    }

    #[zbus(property)]
    fn set_loop_status(&self, status: &str) -> fdo::Result<()> {
        let mode = parse_loop_status(status)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("invalid LoopStatus: {status}")))?;
        self.bridge
            .dispatch_command(PlayerCommand::SetRepeatMode(mode))
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.bridge.snapshot().shuffle
    }

    #[zbus(property)]
    fn set_shuffle(&self, enabled: bool) -> fdo::Result<()> {
        self.bridge
            .dispatch_command(PlayerCommand::SetShuffle(enabled))
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let snap = self.bridge.snapshot();
        let mut map = HashMap::new();

        let track_path_str = snap.mpris_track_object_path();
        let track_path = ObjectPath::try_from(track_path_str.as_str())
            .or_else(|_| ObjectPath::try_from(MPRIS_NO_TRACK_PATH));
        if let Ok(path) = track_path
            && let Ok(val) = OwnedValue::try_from(Value::ObjectPath(path))
        {
            map.insert(String::from("mpris:trackid"), val);
        }

        if snap.metadata.duration_ms > 0
            && let Ok(val) = OwnedValue::try_from(Value::I64(snap.length_us()))
        {
            map.insert(String::from("mpris:length"), val);
        }

        if !snap.metadata.title.is_empty()
            && let Ok(val) = OwnedValue::try_from(Value::Str(Str::from(snap.metadata.title)))
        {
            map.insert(String::from("xesam:title"), val);
        }

        if !snap.metadata.artists.is_empty()
            && let Ok(val) = OwnedValue::try_from(Value::from(snap.metadata.artists))
        {
            map.insert(String::from("xesam:artist"), val);
        }

        if let Some(album) = snap.metadata.album
            && let Ok(val) = OwnedValue::try_from(Value::Str(Str::from(album)))
        {
            map.insert(String::from("xesam:album"), val);
        }

        if let Some(art_url) = snap.metadata.art_url
            && let Ok(val) = OwnedValue::try_from(Value::Str(Str::from(art_url)))
        {
            map.insert(String::from("mpris:artUrl"), val);
        }

        map
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.bridge.snapshot().volume_f64()
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) -> fdo::Result<()> {
        let percent = mpris_volume_to_percent(volume);
        self.bridge
            .dispatch_command(PlayerCommand::SetVolumePercent(percent))
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        self.bridge.snapshot().position_us()
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.bridge.snapshot().can_go_next
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.bridge.snapshot().can_go_previous
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn can_seek(&self) -> bool {
        true
    }

    #[zbus(property)]
    #[allow(clippy::unused_self)]
    fn can_control(&self) -> bool {
        true
    }
}

/// Active Linux `MPRIS` 2 `D-Bus` server handle.
pub struct MprisServerHandle {
    connection: Connection,
    bus_name: String,
    bridge: MprisStateBridge,
}

impl MprisServerHandle {
    /// Registers Psyonic on the session `D-Bus` and serves `org.mpris.MediaPlayer2`.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopError::Mpris`] if connecting or exporting interfaces fails.
    pub async fn start(bridge: MprisStateBridge) -> Result<Self, DesktopError> {
        let bus_name = format!("{MPRIS_BUS_NAME_PREFIX}.instance{}", std::process::id());
        let player = MediaPlayer2Player {
            bridge: bridge.clone(),
        };

        let connection = ConnectionBuilder::session()
            .map_err(|err| DesktopError::Mpris(err.to_string()))?
            .name(bus_name.as_str())
            .map_err(|err| DesktopError::Mpris(err.to_string()))?
            .serve_at(MPRIS_OBJECT_PATH, MediaPlayer2Root)
            .map_err(|err| DesktopError::Mpris(err.to_string()))?
            .serve_at(MPRIS_OBJECT_PATH, player)
            .map_err(|err| DesktopError::Mpris(err.to_string()))?
            .build()
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;

        Ok(Self {
            connection,
            bus_name,
            bridge,
        })
    }

    /// Emits `PropertiesChanged` signals for updated `MPRIS` player properties.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopError::Mpris`] if the interface handle cannot be resolved or signaling
    /// fails.
    pub async fn notify_player_properties_changed(&self) -> Result<(), DesktopError> {
        let iface_ref = self
            .connection
            .object_server()
            .interface::<_, MediaPlayer2Player>(MPRIS_OBJECT_PATH)
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        let emitter = SignalEmitter::new(&self.connection, MPRIS_OBJECT_PATH)
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        let player = iface_ref.get().await;

        player
            .playback_status_changed(&emitter)
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        player
            .metadata_changed(&emitter)
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        player
            .volume_changed(&emitter)
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        player
            .loop_status_changed(&emitter)
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        player
            .shuffle_changed(&emitter)
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        player
            .can_go_next_changed(&emitter)
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        player
            .can_go_previous_changed(&emitter)
            .await
            .map_err(|err| DesktopError::Mpris(err.to_string()))?;
        Ok(())
    }

    /// Returns the registered `D-Bus` bus name.
    #[must_use]
    pub fn bus_name(&self) -> &str {
        &self.bus_name
    }

    /// Returns a reference to the shared [`MprisStateBridge`].
    #[must_use]
    pub const fn bridge(&self) -> &MprisStateBridge {
        &self.bridge
    }
}
