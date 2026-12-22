//! Core domain types and contracts for Psyonic.
//!
//! This crate sits at the center of the dependency graph and has zero external dependencies.
//! All other crates depend on `psyonic-core`, never on each other directly unless explicitly
//! wired in `psyonic-app`.

pub mod error;
pub mod ids;
pub mod library;
pub mod playback;
pub mod server;

pub use error::CoreError;
pub use ids::{AlbumId, ArtistId, CoverArtId, PlaylistId, ServerId, TrackId};
pub use library::{Album, Artist, Playlist, SearchResults, SyncPhase, SyncProgress, Track};
pub use playback::{
    PlayQueue, PlaybackState, PlayerCommand, PlayerEvent, QueueItem, RepeatMode,
    clamp_volume_percent,
};
pub use server::{ByteRange, ConnectionStatus, ServerCapabilities, ServerProfile};
