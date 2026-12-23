//! `OpenSubsonic` and `Navidrome` `JSON` DTOs and conversions into `psyonic-core` types.

use psyonic_core::{
    Album, AlbumId, Artist, ArtistId, CoverArtId, LyricLine, Playlist, PlaylistId, SearchResults,
    ServerCapabilities, Track, TrackId, TrackLyrics,
};
use serde::{Deserialize, Deserializer};

use crate::error::SubsonicError;

/// A music library folder returned by `getMusicFolders.view`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicFolder {
    pub id: String,
    pub name: String,
}

/// Scanner status returned by `getScanStatus.view` and `startScan.view`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanStatus {
    pub scanning: bool,
    pub count: u64,
    pub folder_count: u64,
    pub error: Option<String>,
}

/// A single timestamped lyric line returned by `OpenSubsonic` `getLyricsBySongId`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedLyricLine {
    pub start_ms: u64,
    pub text: String,
}

/// Structured lyrics (synced or unsynced) returned by `OpenSubsonic` servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lyrics {
    pub artist: Option<String>,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub synced: bool,
    pub lines: Vec<SyncedLyricLine>,
    pub plain_text: Option<String>,
}

impl Lyrics {
    /// Converts server lyrics into domain [`TrackLyrics`], parsing LRC timestamps automatically
    /// when the server sends unsynced text containing `[mm:ss.xx]` markers.
    #[must_use]
    pub fn into_core(self) -> TrackLyrics {
        if self.synced && !self.lines.is_empty() {
            let mut lines: Vec<LyricLine> = self
                .lines
                .into_iter()
                .map(|l| LyricLine {
                    start_ms: l.start_ms,
                    text: l.text,
                })
                .collect();
            lines.sort_by_key(|l| l.start_ms);
            return TrackLyrics {
                synced: true,
                lines,
                plain_text: None,
                lang: self.lang,
            };
        }
        if let Some(raw) = self.plain_text {
            let mut parsed = TrackLyrics::parse_lrc(&raw);
            parsed.lang = self.lang;
            return parsed;
        }
        TrackLyrics {
            synced: false,
            lines: Vec::new(),
            plain_text: None,
            lang: self.lang,
        }
    }
}

/// Sort/filter mode accepted by `getAlbumList2.view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlbumListType {
    Random,
    Newest,
    Highest,
    Frequent,
    Recent,
    AlphabeticalByName,
    AlphabeticalByArtist,
    Starred,
}

impl AlbumListType {
    /// Returns the exact Subsonic query parameter value for this list type.
    #[must_use]
    pub const fn as_query_str(self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::Newest => "newest",
            Self::Highest => "highest",
            Self::Frequent => "frequent",
            Self::Recent => "recent",
            Self::AlphabeticalByName => "alphabeticalByName",
            Self::AlphabeticalByArtist => "alphabeticalByArtist",
            Self::Starred => "starred",
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct SubsonicEnvelope<T> {
    #[serde(rename = "subsonic-response")]
    pub response: SubsonicBody<T>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SubsonicBody<T> {
    pub status: String,
    #[serde(default)]
    pub version: String,
    #[serde(rename = "type", default)]
    pub server_type: Option<String>,
    #[serde(default)]
    pub server_version: Option<String>,
    #[serde(default)]
    pub open_subsonic: bool,
    #[serde(default)]
    pub error: Option<ApiErrorDto>,
    #[serde(flatten)]
    pub payload: Option<T>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ApiErrorDto {
    pub code: u32,
    #[serde(default)]
    pub message: String,
}

impl<T> SubsonicBody<T> {
    pub fn to_capabilities(&self) -> ServerCapabilities {
        ServerCapabilities {
            api_version: self.version.clone(),
            server_type: self.server_type.clone(),
            server_version: self.server_version.clone(),
            open_subsonic: self.open_subsonic,
            supports_form_post: false,
            supports_transcode_offset: false,
        }
    }

    pub fn ensure_ok(self) -> Result<(ServerCapabilities, Option<T>), SubsonicError> {
        if self.status == "ok" {
            let caps = self.to_capabilities();
            return Ok((caps, self.payload));
        }

        if let Some(err) = self.error {
            return Err(SubsonicError::Api {
                code: err.code,
                message: err.message,
            });
        }

        Err(SubsonicError::Api {
            code: 0,
            message: format!("unexpected server status `{}`", self.status),
        })
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct EmptyPayload {}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionsPayload {
    #[serde(default)]
    pub open_subsonic_extensions: Vec<OpenSubsonicExtensionDto>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct OpenSubsonicExtensionDto {
    pub name: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub versions: Vec<u32>,
}

impl ExtensionsPayload {
    pub fn apply_to(&self, caps: &mut ServerCapabilities) {
        for ext in &self.open_subsonic_extensions {
            match ext.name.as_str() {
                "formPost" => caps.supports_form_post = true,
                "transcodeOffset" => caps.supports_transcode_offset = true,
                _ => {}
            }
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanStatusPayload {
    #[serde(default)]
    pub scan_status: Option<ScanStatusDto>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScanStatusDto {
    #[serde(default)]
    pub scanning: bool,
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub folder_count: u64,
    #[serde(default)]
    pub error: Option<String>,
}

impl ScanStatusDto {
    pub fn into_domain(self) -> ScanStatus {
        ScanStatus {
            scanning: self.scanning,
            count: self.count,
            folder_count: self.folder_count,
            error: self.error,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RandomSongsPayload {
    #[serde(default)]
    pub random_songs: Option<SongsContainer>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct SongsContainer {
    #[serde(default)]
    pub song: Vec<TrackDto>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MusicFoldersPayload {
    #[serde(default)]
    pub music_folders: Option<MusicFoldersContainer>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MusicFoldersContainer {
    #[serde(default)]
    pub music_folder: Vec<MusicFolderDto>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct MusicFolderDto {
    #[serde(deserialize_with = "deserialize_string_or_int")]
    pub id: String,
    #[serde(default)]
    pub name: String,
}

impl MusicFolderDto {
    pub fn into_domain(self) -> MusicFolder {
        MusicFolder {
            id: self.id,
            name: self.name,
        }
    }
}

fn deserialize_string_or_int<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrInt {
        Str(String),
        Int(i64),
        Uint(u64),
    }

    match StringOrInt::deserialize(deserializer)? {
        StringOrInt::Str(s) => Ok(s),
        StringOrInt::Int(n) => Ok(n.to_string()),
        StringOrInt::Uint(n) => Ok(n.to_string()),
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct ArtistsPayload {
    #[serde(default)]
    pub artists: Option<ArtistsIndexContainer>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct ArtistsIndexContainer {
    #[serde(default)]
    pub index: Vec<ArtistIndexBucket>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct ArtistIndexBucket {
    #[serde(default)]
    pub artist: Vec<ArtistDto>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct SingleArtistPayload {
    pub artist: Option<ArtistDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArtistDto {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub album_count: Option<u32>,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub starred: Option<String>,
    #[serde(default)]
    pub album: Vec<AlbumDto>,
}

impl ArtistDto {
    pub fn into_core(self) -> Artist {
        Artist {
            id: ArtistId::new(self.id),
            name: self.name,
            album_count: self.album_count,
            cover_art_id: self.cover_art.map(CoverArtId::new),
            starred: self.starred.is_some(),
        }
    }

    pub fn into_artist_and_albums(self) -> (Artist, Vec<Album>) {
        let albums = self.album.into_iter().map(AlbumDto::into_core).collect();
        let artist = Artist {
            id: ArtistId::new(self.id),
            name: self.name,
            album_count: self.album_count,
            cover_art_id: self.cover_art.map(CoverArtId::new),
            starred: self.starred.is_some(),
        };
        (artist, albums)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AlbumList2Payload {
    #[serde(default)]
    pub album_list2: Option<AlbumListContainer>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct AlbumListContainer {
    #[serde(default)]
    pub album: Vec<AlbumDto>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct SingleAlbumPayload {
    pub album: Option<AlbumDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AlbumDto {
    pub id: String,
    #[serde(default, alias = "name")]
    pub title: String,
    #[serde(default)]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub year: Option<u16>,
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub song_count: Option<u32>,
    #[serde(default)]
    pub duration: Option<u64>,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub starred: Option<String>,
    #[serde(default)]
    pub song: Vec<TrackDto>,
}

impl AlbumDto {
    pub fn into_core(self) -> Album {
        Album {
            id: AlbumId::new(self.id),
            title: self.title,
            artist_id: self.artist_id.map(ArtistId::new),
            artist_name: self.artist,
            year: self.year,
            genre: self.genre,
            track_count: self.song_count,
            duration_ms: self.duration.map(|secs| secs.saturating_mul(1_000)),
            cover_art_id: self.cover_art.map(CoverArtId::new),
            starred: self.starred.is_some(),
        }
    }

    pub fn into_album_and_tracks(self) -> (Album, Vec<Track>) {
        let tracks = self.song.into_iter().map(TrackDto::into_core).collect();
        let album = Album {
            id: AlbumId::new(self.id),
            title: self.title,
            artist_id: self.artist_id.map(ArtistId::new),
            artist_name: self.artist,
            year: self.year,
            genre: self.genre,
            track_count: self.song_count,
            duration_ms: self.duration.map(|secs| secs.saturating_mul(1_000)),
            cover_art_id: self.cover_art.map(CoverArtId::new),
            starred: self.starred.is_some(),
        };
        (album, tracks)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReplayGainDto {
    #[serde(default)]
    pub track_gain: Option<f32>,
    #[serde(default)]
    pub album_gain: Option<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrackDto {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub album_id: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub track: Option<u32>,
    #[serde(default)]
    pub disc_number: Option<u32>,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub bit_rate: Option<u32>,
    #[serde(default)]
    pub sampling_rate: Option<u32>,
    #[serde(default)]
    pub bit_depth: Option<u8>,
    #[serde(default)]
    pub channel_count: Option<u8>,
    #[serde(default)]
    pub content_type: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub starred: Option<String>,
    #[serde(default)]
    pub replay_gain: Option<ReplayGainDto>,
}

impl TrackDto {
    pub fn into_core(self) -> Track {
        let (rg_track, rg_album) = self
            .replay_gain
            .map_or((None, None), |rg| (rg.track_gain, rg.album_gain));

        Track {
            id: TrackId::new(self.id),
            title: self.title,
            album_id: self.album_id.map(AlbumId::new),
            album_title: self.album,
            artist_id: self.artist_id.map(ArtistId::new),
            artist_name: self.artist,
            track_number: self.track,
            disc_number: self.disc_number,
            duration_ms: self.duration.saturating_mul(1_000),
            bit_rate_kbps: self.bit_rate,
            sample_rate_hz: self.sampling_rate,
            bit_depth: self.bit_depth,
            channels: self.channel_count,
            content_type: self.content_type,
            suffix: self.suffix,
            size_bytes: self.size,
            cover_art_id: self.cover_art.map(CoverArtId::new),
            starred: self.starred.is_some(),
            replay_gain_track_db: rg_track,
            replay_gain_album_db: rg_album,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct PlaylistsPayload {
    #[serde(default)]
    pub playlists: Option<PlaylistsContainer>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct PlaylistsContainer {
    #[serde(default)]
    pub playlist: Vec<PlaylistDto>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct SinglePlaylistPayload {
    pub playlist: Option<PlaylistDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlaylistDto {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub public: bool,
    #[serde(default)]
    pub song_count: u32,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub changed: Option<String>,
    #[serde(default)]
    pub entry: Vec<TrackDto>,
}

impl PlaylistDto {
    pub fn into_core(self) -> Playlist {
        Playlist {
            id: PlaylistId::new(self.id),
            name: self.name,
            comment: self.comment,
            owner: self.owner,
            public: self.public,
            track_count: self.song_count,
            duration_ms: self.duration.saturating_mul(1_000),
            cover_art_id: self.cover_art.map(CoverArtId::new),
            created: self.created,
            changed: self.changed,
        }
    }

    pub fn into_playlist_and_tracks(self) -> (Playlist, Vec<Track>) {
        let tracks = self.entry.into_iter().map(TrackDto::into_core).collect();
        let playlist = Playlist {
            id: PlaylistId::new(self.id),
            name: self.name,
            comment: self.comment,
            owner: self.owner,
            public: self.public,
            track_count: self.song_count,
            duration_ms: self.duration.saturating_mul(1_000),
            cover_art_id: self.cover_art.map(CoverArtId::new),
            created: self.created,
            changed: self.changed,
        };
        (playlist, tracks)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Search3Payload {
    #[serde(default)]
    pub search_result3: Option<Search3Container>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Search3Container {
    #[serde(default)]
    pub artist: Vec<ArtistDto>,
    #[serde(default)]
    pub album: Vec<AlbumDto>,
    #[serde(default)]
    pub song: Vec<TrackDto>,
}

impl Search3Container {
    pub fn into_core(self) -> SearchResults {
        SearchResults {
            artists: self.artist.into_iter().map(ArtistDto::into_core).collect(),
            albums: self.album.into_iter().map(AlbumDto::into_core).collect(),
            tracks: self.song.into_iter().map(TrackDto::into_core).collect(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct LegacyLyricsPayload {
    #[serde(default)]
    pub lyrics: Option<LegacyLyricsDto>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LegacyLyricsDto {
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub artist: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub title: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LyricsListPayload {
    #[serde(default)]
    pub lyrics_list: Option<LyricsListContainer>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LyricsListContainer {
    #[serde(default)]
    pub structured_lyrics: Vec<StructuredLyricsDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StructuredLyricsDto {
    #[serde(default)]
    pub display_artist: Option<String>,
    #[serde(default)]
    pub display_title: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub synced: bool,
    #[serde(default)]
    pub line: Vec<LyricLineDto>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LyricLineDto {
    #[serde(default)]
    pub start: Option<u64>,
    #[serde(default)]
    pub value: String,
}

impl StructuredLyricsDto {
    pub fn into_domain(self) -> Lyrics {
        let mut lines = Vec::with_capacity(self.line.len());
        let mut plain_lines = Vec::with_capacity(self.line.len());

        for entry in self.line {
            if self.synced {
                lines.push(SyncedLyricLine {
                    start_ms: entry.start.unwrap_or(0),
                    text: entry.value,
                });
            } else {
                plain_lines.push(entry.value);
            }
        }

        let plain_text = if plain_lines.is_empty() {
            None
        } else {
            Some(plain_lines.join("\n"))
        };

        Lyrics {
            artist: self.display_artist,
            title: self.display_title,
            lang: self.lang,
            synced: self.synced,
            lines,
            plain_text,
        }
    }
}

/// Parses a `JSON` Subsonic envelope and returns server capabilities plus optional payload.
pub(crate) fn parse_envelope<T>(
    bytes: &[u8],
) -> Result<(ServerCapabilities, Option<T>), SubsonicError>
where
    T: for<'de> Deserialize<'de>,
{
    let envelope: SubsonicEnvelope<T> =
        serde_json::from_slice(bytes).map_err(|err| SubsonicError::Decode(err.to_string()))?;
    envelope.response.ensure_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ping_and_extensions() -> Result<(), SubsonicError> {
        let ping_json = br#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "type": "navidrome",
                "serverVersion": "0.53.3",
                "openSubsonic": true
            }
        }"#;
        let (mut caps, _) = parse_envelope::<EmptyPayload>(ping_json)?;
        assert_eq!(caps.api_version, "1.16.1");
        assert_eq!(caps.server_type.as_deref(), Some("navidrome"));
        assert!(caps.open_subsonic);
        assert!(!caps.supports_form_post);

        let ext_json = br#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "openSubsonicExtensions": [
                    { "name": "formPost", "versions": [1] },
                    { "name": "transcodeOffset", "versions": [1] }
                ]
            }
        }"#;
        let (_, payload) = parse_envelope::<ExtensionsPayload>(ext_json)?;
        if let Some(ext) = payload {
            ext.apply_to(&mut caps);
        }
        assert!(caps.supports_form_post);
        assert!(caps.supports_transcode_offset);
        Ok(())
    }

    #[test]
    fn parses_auth_failure_envelope() {
        let failed_json = br#"{
            "subsonic-response": {
                "status": "failed",
                "version": "1.16.1",
                "error": { "code": 40, "message": "Wrong username or password" }
            }
        }"#;
        let err = parse_envelope::<EmptyPayload>(failed_json);
        assert!(matches!(err, Err(SubsonicError::Api { code: 40, .. })));
        if let Err(e) = err {
            assert!(e.is_auth_error());
        }
    }

    #[test]
    fn parses_album_with_tracks_and_replay_gain() -> Result<(), SubsonicError> {
        let album_json = br#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "album": {
                    "id": "alb-1",
                    "name": "Geogaddi",
                    "artist": "Boards of Canada",
                    "artistId": "art-1",
                    "songCount": 1,
                    "duration": 240,
                    "starred": "2026-01-01T00:00:00Z",
                    "song": [{
                        "id": "trk-1",
                        "title": "Music Is Math",
                        "albumId": "alb-1",
                        "album": "Geogaddi",
                        "artistId": "art-1",
                        "artist": "Boards of Canada",
                        "track": 2,
                        "duration": 321,
                        "bitRate": 920,
                        "samplingRate": 44100,
                        "bitDepth": 16,
                        "channelCount": 2,
                        "contentType": "audio/flac",
                        "suffix": "flac",
                        "size": 36000000,
                        "replayGain": { "trackGain": -7.5, "albumGain": -6.8 }
                    }]
                }
            }
        }"#;
        let (_, payload) = parse_envelope::<SingleAlbumPayload>(album_json)?;
        let Some(album_dto) = payload.and_then(|p| p.album) else {
            panic!("expected album payload");
        };
        let (album, tracks) = album_dto.into_album_and_tracks();
        assert_eq!(album.title, "Geogaddi");
        assert_eq!(album.duration_ms, Some(240_000));
        assert!(album.starred);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].duration_ms, 321_000);
        assert_eq!(tracks[0].sample_rate_hz, Some(44_100));
        assert_eq!(tracks[0].bit_depth, Some(16));
        assert_eq!(tracks[0].replay_gain_track_db, Some(-7.5));
        assert_eq!(tracks[0].replay_gain_album_db, Some(-6.8));
        Ok(())
    }

    #[test]
    fn parses_synced_and_plain_lyrics() -> Result<(), SubsonicError> {
        let synced_json = br#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "lyricsList": {
                    "structuredLyrics": [{
                        "displayArtist": "Artist",
                        "displayTitle": "Song",
                        "lang": "en",
                        "synced": true,
                        "line": [
                            { "start": 1000, "value": "First line" },
                            { "start": 4500, "value": "Second line" }
                        ]
                    }]
                }
            }
        }"#;
        let (_, payload) = parse_envelope::<LyricsListPayload>(synced_json)?;
        let Some(first) = payload
            .and_then(|p| p.lyrics_list)
            .and_then(|l| l.structured_lyrics.into_iter().next())
        else {
            panic!("expected structured lyrics");
        };
        let lyrics = first.into_domain();
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines.len(), 2);
        assert_eq!(lyrics.lines[1].start_ms, 4500);
        assert_eq!(lyrics.plain_text, None);
        Ok(())
    }

    #[test]
    fn parses_music_folders_with_int_or_string_ids() -> Result<(), SubsonicError> {
        let json = br#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "musicFolders": {
                    "musicFolder": [
                        { "id": 1, "name": "Music" },
                        { "id": "2", "name": "Lossless" }
                    ]
                }
            }
        }"#;
        let (_, payload) = parse_envelope::<MusicFoldersPayload>(json)?;
        let folders: Vec<MusicFolder> = payload
            .and_then(|p| p.music_folders)
            .map(|c| {
                c.music_folder
                    .into_iter()
                    .map(MusicFolderDto::into_domain)
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0].id, "1");
        assert_eq!(folders[0].name, "Music");
        assert_eq!(folders[1].id, "2");
        assert_eq!(folders[1].name, "Lossless");
        Ok(())
    }

    #[test]
    fn parses_scan_status_and_random_songs() -> Result<(), SubsonicError> {
        let scan_json = br#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "scanStatus": {
                    "scanning": true,
                    "count": 420,
                    "folderCount": 12,
                    "error": ""
                }
            }
        }"#;
        let (_, payload) = parse_envelope::<ScanStatusPayload>(scan_json)?;
        let Some(status) = payload.and_then(|p| p.scan_status) else {
            panic!("expected scanStatus");
        };
        let status = status.into_domain();
        assert!(status.scanning);
        assert_eq!(status.count, 420);
        assert_eq!(status.folder_count, 12);

        let random_json = br#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "randomSongs": {
                    "song": [{
                        "id": "trk-r1",
                        "title": "Roygbiv",
                        "artist": "Boards of Canada",
                        "duration": 151
                    }]
                }
            }
        }"#;
        let (_, payload) = parse_envelope::<RandomSongsPayload>(random_json)?;
        let songs: Vec<Track> = payload
            .and_then(|p| p.random_songs)
            .map(|c| c.song.into_iter().map(TrackDto::into_core).collect())
            .unwrap_or_default();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Roygbiv");
        assert_eq!(songs[0].duration_ms, 151_000);
        Ok(())
    }
}
