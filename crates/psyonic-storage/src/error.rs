//! Error types for the local `SQLite` + `FTS5` library index and disk caches.

use psyonic_core::CoreError;
use thiserror::Error;

/// Errors produced by `psyonic-storage` database and cache operations.
#[derive(Debug, Error)]
pub enum StorageError {
    /// A `SQLite` operation failed.
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// A filesystem cache operation failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// A core domain validation error occurred while reconstructing stored records.
    #[error(transparent)]
    Core(#[from] CoreError),

    /// The internal database connection mutex was poisoned by a panic.
    #[error("database mutex poisoned")]
    LockPoisoned,

    /// Stored data could not be converted cleanly into domain types.
    #[error("corrupt or invalid stored data: {0}")]
    InvalidData(String),
}
