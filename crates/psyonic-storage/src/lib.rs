//! Local library index and cache layer.
//!
//! Responsibilities:
//! - `SQLite` + `FTS5` local index for instant browsing and offline search.
//! - Disk-backed cover art LRU cache and offline track cache.
//!
//! Must never depend on `psyonic-audio`, `psyonic-ui`, or `psyonic-desktop`.

pub mod cache;
pub mod error;
pub mod fts;
pub mod schema;
pub mod store;

use psyonic_core::TrackId;

pub use cache::{CoverArtDiskCache, OfflineAudioCache};
pub use error::StorageError;
pub use fts::build_fts5_prefix_query;
pub use schema::SCHEMA_VERSION;
pub use store::{CoverCacheEntry, OfflineTrackEntry, SqliteLibraryStore, SyncSnapshot};

/// Abstraction for local library metadata and cached media lookups.
pub trait LibraryStore: Send + Sync {
    /// Returns whether audio bytes for the given track are cached locally.
    fn is_track_cached(&self, track_id: &TrackId) -> bool;
}
