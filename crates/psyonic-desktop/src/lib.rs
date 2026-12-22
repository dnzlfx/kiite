//! Desktop environment integrations.
//!
//! Responsibilities:
//! - `MPRIS` media controls (Linux `D-Bus`) and cross-platform media control state model.
//! - Discord Rich Presence (planned Phase 2).
//! - OS keyring credential storage (never store passwords in plaintext files).

pub mod error;
pub mod keyring;
#[cfg(target_os = "linux")]
pub mod mpris_linux;
pub mod mpris_state;

use psyonic_core::PlayerEvent;

pub use error::DesktopError;
pub use keyring::{
    CredentialStore, InMemoryCredentialStore, KEYRING_SERVICE_NAME, OsKeyringStore, SecretPassword,
    keyring_account_key,
};
#[cfg(target_os = "linux")]
pub use mpris_linux::MprisServerHandle;
pub use mpris_state::{
    MPRIS_BUS_NAME_PREFIX, MPRIS_NO_TRACK_PATH, MPRIS_OBJECT_PATH, MprisSnapshot, MprisStateBridge,
    NowPlayingMetadata, apply_seek_offset_ms, mpris_volume_to_percent, parse_loop_status,
};

/// Abstraction for desktop integration adapters reacting to player events.
pub trait DesktopBridge: Send {
    /// Publishes a player event to OS/desktop integrations.
    fn on_player_event(&mut self, event: &PlayerEvent);
}
