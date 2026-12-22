//! Library metadata, search result, and synchronization progress types.

use crate::ids::{AlbumId, ArtistId, CoverArtId, PlaylistId, TrackId};

/// Artist metadata synchronized from a Subsonic-compatible server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artist {
    pub id: ArtistId,
    pub name: String,
    pub album_count: Option<u32>,
    pub cover_art_id: Option<CoverArtId>,
    pub starred: bool,
}

/// Album metadata synchronized from a Subsonic-compatible server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Album {
    pub id: AlbumId,
    pub title: String,
    pub artist_id: Option<ArtistId>,
    pub artist_name: String,
    pub year: Option<u16>,
    pub genre: Option<String>,
    pub track_count: Option<u32>,
    pub duration_ms: Option<u64>,
    pub cover_art_id: Option<CoverArtId>,
    pub starred: bool,
}

/// Track metadata and audio stream properties.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: TrackId,
    pub title: String,
    pub album_id: Option<AlbumId>,
    pub album_title: Option<String>,
    pub artist_id: Option<ArtistId>,
    pub artist_name: String,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration_ms: u64,
    pub bit_rate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub content_type: Option<String>,
    pub suffix: Option<String>,
    pub size_bytes: Option<u64>,
    pub cover_art_id: Option<CoverArtId>,
    pub starred: bool,
    pub replay_gain_track_db: Option<f32>,
    pub replay_gain_album_db: Option<f32>,
}

/// Playlist metadata synchronized from a Subsonic-compatible server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: String,
    pub comment: Option<String>,
    pub owner: Option<String>,
    pub public: bool,
    pub track_count: u32,
    pub duration_ms: u64,
    pub cover_art_id: Option<CoverArtId>,
}

/// Aggregated search results across artists, albums, and tracks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SearchResults {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub tracks: Vec<Track>,
}

impl SearchResults {
    /// Returns `true` if no artists, albums, or tracks matched.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.artists.is_empty() && self.albums.is_empty() && self.tracks.is_empty()
    }
}

/// Current phase of library synchronization.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SyncPhase {
    #[default]
    Idle,
    FetchingArtists,
    FetchingAlbums,
    FetchingTracks,
    Indexing,
    Completed,
    Failed(String),
}

/// Progress snapshot emitted during library synchronization.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncProgress {
    pub phase: SyncPhase,
    pub processed: u64,
    pub total: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_results_reports_empty_correctly() {
        let mut results = SearchResults::default();
        assert!(results.is_empty());

        results.artists.push(Artist {
            id: ArtistId::new("a1"),
            name: String::from("Boards of Canada"),
            album_count: Some(4),
            cover_art_id: None,
            starred: false,
        });
        assert!(!results.is_empty());
    }
}
