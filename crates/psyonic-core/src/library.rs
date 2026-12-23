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

impl Track {
    /// Returns `true` when the track suffix indicates a lossless codec.
    #[must_use]
    pub fn is_lossless(&self) -> bool {
        self.suffix.as_deref().is_some_and(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "flac" | "alac" | "wav" | "aiff" | "aif" | "ape" | "wv" | "dsf" | "dff" | "pcm"
            )
        })
    }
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
    pub created: Option<String>,
    pub changed: Option<String>,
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

/// A single timestamped lyric line for real-time synchronized playback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub start_ms: u64,
    pub text: String,
}

/// Track lyrics supporting both timestamped (synced) and plain-text display.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrackLyrics {
    pub synced: bool,
    pub lines: Vec<LyricLine>,
    pub plain_text: Option<String>,
    pub lang: Option<String>,
}

impl TrackLyrics {
    /// Returns the index of the latest lyric line whose `start_ms <= position_ms`.
    #[must_use]
    pub fn active_line_index(&self, position_ms: u64) -> Option<usize> {
        if !self.synced || self.lines.is_empty() {
            return None;
        }
        let idx = self
            .lines
            .partition_point(|line| line.start_ms <= position_ms);
        idx.checked_sub(1)
    }

    /// Parses standard LRC `[mm:ss.xx]` or `[mm:ss.xxx]` text into synced lines.
    ///
    /// Falls back to unsynced plain text when no valid timestamp tags are found.
    #[must_use]
    pub fn parse_lrc(raw: &str) -> Self {
        let mut lines = Vec::new();
        for row in raw.lines() {
            let mut rest = row.trim();
            let mut stamps = Vec::new();
            while let Some(after_open) = rest.strip_prefix('[') {
                let Some((tag, after_close)) = after_open.split_once(']') else {
                    break;
                };
                if let Some(ms) = parse_lrc_timestamp_ms(tag) {
                    stamps.push(ms);
                    rest = after_close;
                } else {
                    break;
                }
            }
            if !stamps.is_empty() {
                let text = rest.trim().to_owned();
                for start_ms in stamps {
                    lines.push(LyricLine {
                        start_ms,
                        text: text.clone(),
                    });
                }
            }
        }

        if lines.is_empty() {
            let trimmed = raw.trim();
            Self {
                synced: false,
                lines: Vec::new(),
                plain_text: if trimmed.is_empty() {
                    None
                } else {
                    Some(raw.to_owned())
                },
                lang: None,
            }
        } else {
            lines.sort_by_key(|line| line.start_ms);
            Self {
                synced: true,
                lines,
                plain_text: None,
                lang: None,
            }
        }
    }
}

fn parse_lrc_timestamp_ms(tag: &str) -> Option<u64> {
    let (mins_s, secs_part) = tag.split_once(':')?;
    let mins: u64 = mins_s.parse().ok()?;
    let (secs_s, frac_ms) = if let Some((s, frac)) = secs_part.split_once('.') {
        let ms = match frac.len() {
            1 => frac.parse::<u64>().ok()? * 100,
            2 => frac.parse::<u64>().ok()? * 10,
            3 => frac.parse::<u64>().ok()?,
            _ => return None,
        };
        (s, ms)
    } else {
        (secs_part, 0)
    };
    let secs: u64 = secs_s.parse().ok()?;
    if secs >= 60 {
        return None;
    }
    Some(
        mins.saturating_mul(60_000)
            .saturating_add(secs.saturating_mul(1_000))
            .saturating_add(frac_ms),
    )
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

    #[test]
    fn parse_lrc_and_active_line_lookup() {
        let raw = "[00:05.50]First line\n[00:10.00][00:20.250]Chorus\n[ti:Ignored]\n";
        let lyrics = TrackLyrics::parse_lrc(raw);
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines.len(), 3);
        assert_eq!(lyrics.lines[0].start_ms, 5_500);
        assert_eq!(lyrics.lines[1].start_ms, 10_000);
        assert_eq!(lyrics.lines[2].start_ms, 20_250);
        assert_eq!(lyrics.active_line_index(1_000), None);
        assert_eq!(lyrics.active_line_index(5_500), Some(0));
        assert_eq!(lyrics.active_line_index(15_000), Some(1));
        assert_eq!(lyrics.active_line_index(25_000), Some(2));

        let plain = TrackLyrics::parse_lrc("Just plain words");
        assert!(!plain.synced);
        assert_eq!(plain.plain_text.as_deref(), Some("Just plain words"));
        assert_eq!(plain.active_line_index(1_000), None);
    }

    #[test]
    fn track_is_lossless_checks_suffix_case_insensitively() {
        let mut track = Track {
            id: TrackId::new("t1"),
            title: String::from("Song"),
            album_id: None,
            album_title: None,
            artist_id: None,
            artist_name: String::from("Artist"),
            track_number: None,
            disc_number: None,
            duration_ms: 1_000,
            bit_rate_kbps: None,
            sample_rate_hz: None,
            bit_depth: None,
            channels: None,
            content_type: None,
            suffix: Some(String::from("FLAC")),
            size_bytes: None,
            cover_art_id: None,
            starred: false,
            replay_gain_track_db: None,
            replay_gain_album_db: None,
        };
        assert!(track.is_lossless());
        track.suffix = Some(String::from("mp3"));
        assert!(!track.is_lossless());
        track.suffix = None;
        assert!(!track.is_lossless());
    }
}
