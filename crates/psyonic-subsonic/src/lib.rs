//! `OpenSubsonic` and `Navidrome` API client.
//!
//! Responsibilities:
//! - Token+salt authentication and server capability negotiation.
//! - Library browsing, search, playlists, lyrics, and scrobbling.
//! - `HTTP` `Range` stream reader support for instant seeking on large lossless files.
//!
//! Must never depend on `psyonic-audio`, `psyonic-ui`, or `psyonic-desktop`.

pub mod auth;
pub mod client;
pub mod dto;
pub mod error;
pub mod range;

use psyonic_core::TrackId;

pub use auth::{AuthParams, CLIENT_NAME, Credentials, SUBSONIC_API_VERSION};
pub use client::SubsonicHttpClient;
pub use dto::{AlbumListType, Lyrics, MusicFolder, ScanStatus, SyncedLyricLine};
pub use error::SubsonicError;
pub use range::{
    ContentRange, DEFAULT_CHUNK_SIZE, DEFAULT_MAX_CACHED_CHUNKS, HttpRangeReader, RangeChunk,
    RangeFetcher, RangeStreamConfig, ReqwestRangeFetcher, parse_content_range,
};

/// Abstraction for communicating with a Subsonic-compatible music server.
pub trait SubsonicClient: Send + Sync {
    /// Returns the name/identifier of the configured server.
    fn server_name(&self) -> &str;

    /// Builds the streaming endpoint path for a given track identifier.
    fn stream_path(&self, track_id: &TrackId) -> String;
}
