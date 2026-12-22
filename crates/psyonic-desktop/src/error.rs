//! Error types for desktop environment integrations (`MPRIS` and OS keyring).

use thiserror::Error;

/// Errors produced by `psyonic-desktop`.
#[derive(Debug, Error)]
pub enum DesktopError {
    /// The operating system credential store is unavailable or inaccessible.
    #[error("OS keyring is unavailable: {0}")]
    KeyringUnavailable(String),

    /// A keyring read, write, or delete operation failed.
    #[error("keyring operation failed: {0}")]
    Keyring(String),

    /// A required identifier or secret field was empty or whitespace-only.
    #[error("field `{0}` must not be empty")]
    EmptyField(&'static str),

    /// A Linux `MPRIS` `D-Bus` operation failed.
    #[error("MPRIS D-Bus error: {0}")]
    Mpris(String),

    /// A player command could not be forwarded because the queue is full or closed.
    #[error("player command channel is full or closed")]
    CommandDispatchFailed,
}
