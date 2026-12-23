//! Async `OpenSubsonic` and `Navidrome` `HTTP` client.

use std::time::Duration;

use psyonic_core::{
    Album, AlbumId, Artist, ArtistId, ByteRange, CoverArtId, Playlist, PlaylistId, SearchResults,
    ServerCapabilities, ServerProfile, Track, TrackId,
};
use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, RANGE};
use serde::Deserialize;
use url::Url;

use crate::SubsonicClient;
use crate::auth::{AuthParams, Credentials};
use crate::dto::{
    AlbumList2Payload, AlbumListType, ArtistsPayload, EmptyPayload, ExtensionsPayload,
    LegacyLyricsPayload, Lyrics, LyricsListPayload, MusicFolder, MusicFoldersPayload,
    PlaylistsPayload, RandomSongsPayload, ScanStatus, ScanStatusPayload, Search3Payload,
    SingleAlbumPayload, SingleArtistPayload, SinglePlaylistPayload, parse_envelope,
};
use crate::error::SubsonicError;
use crate::range::{
    HttpRangeReader, RangeChunk, RangeStreamConfig, ReqwestRangeFetcher, parse_content_range,
};

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Concrete async client for `OpenSubsonic`- and `Navidrome`-compatible servers.
#[derive(Clone)]
pub struct SubsonicHttpClient {
    profile: ServerProfile,
    credentials: Credentials,
    http: reqwest::Client,
}

impl SubsonicHttpClient {
    /// Creates a new client with sensible default timeouts and user-agent.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::Http`] if the underlying `HTTP` client cannot be initialized.
    pub fn new(profile: ServerProfile, credentials: Credentials) -> Result<Self, SubsonicError> {
        let user_agent = format!("Psyonic/{}", env!("CARGO_PKG_VERSION"));
        let http = reqwest::Client::builder()
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
            .timeout(DEFAULT_REQUEST_TIMEOUT)
            .user_agent(user_agent)
            .build()
            .map_err(|err| SubsonicError::from_reqwest(&err))?;

        Ok(Self {
            profile,
            credentials,
            http,
        })
    }

    /// Creates a client reusing a caller-supplied `reqwest::Client`.
    #[must_use]
    pub const fn with_http_client(
        profile: ServerProfile,
        credentials: Credentials,
        http: reqwest::Client,
    ) -> Self {
        Self {
            profile,
            credentials,
            http,
        }
    }

    /// Returns the non-secret server profile metadata.
    #[must_use]
    pub const fn profile(&self) -> &ServerProfile {
        &self.profile
    }

    /// Builds an unauthenticated endpoint URL under `<base_url>/rest/<endpoint>`.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::InvalidUrl`] if the resulting URL cannot be parsed.
    pub fn endpoint_url(&self, endpoint: &str) -> Result<Url, SubsonicError> {
        let endpoint = endpoint.trim_start_matches('/');
        let raw = format!("{}/rest/{endpoint}", self.profile.base_url);
        Url::parse(&raw).map_err(|err| SubsonicError::InvalidUrl(err.to_string()))
    }

    /// Builds an authenticated endpoint URL using fresh token+salt parameters.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::InvalidUrl`] or [`SubsonicError::Entropy`].
    pub fn authenticated_url(
        &self,
        endpoint: &str,
        extra_params: &[(&str, &str)],
    ) -> Result<Url, SubsonicError> {
        let mut url = self.endpoint_url(endpoint)?;
        let auth = AuthParams::generate(&self.credentials)?;
        {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in auth.query_pairs() {
                pairs.append_pair(k, v);
            }
            for (k, v) in extra_params {
                pairs.append_pair(k, v);
            }
        }
        Ok(url)
    }

    /// Builds an authenticated URL for `getCoverArt.view`.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::InvalidUrl`] or [`SubsonicError::Entropy`].
    pub fn cover_art_url(
        &self,
        cover_art_id: &CoverArtId,
        size_px: Option<u32>,
    ) -> Result<Url, SubsonicError> {
        let size_str = size_px.map(|s| s.to_string());
        let mut params = vec![("id", cover_art_id.as_str())];
        if let Some(ref s) = size_str {
            params.push(("size", s.as_str()));
        }
        self.authenticated_url("getCoverArt.view", &params)
    }

    /// Builds an authenticated URL for `stream.view`.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::InvalidUrl`] or [`SubsonicError::Entropy`].
    pub fn stream_url(&self, track_id: &TrackId) -> Result<Url, SubsonicError> {
        self.authenticated_url("stream.view", &[("id", track_id.as_str())])
    }

    /// Verifies server connectivity and credentials, and probes `OpenSubsonic` extensions when
    /// supported.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on network, auth, or decoding failures.
    pub async fn ping(&self) -> Result<ServerCapabilities, SubsonicError> {
        let (mut caps, _) = self.get_json::<EmptyPayload>("ping.view", &[]).await?;
        if caps.open_subsonic
            && let Ok((_, Some(exts))) = self
                .get_json::<ExtensionsPayload>("getOpenSubsonicExtensions.view", &[])
                .await
        {
            exts.apply_to(&mut caps);
        }
        Ok(caps)
    }

    /// Fetches all music library folders configured on the server (`getMusicFolders.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn get_music_folders(&self) -> Result<Vec<MusicFolder>, SubsonicError> {
        let (_, payload) = self
            .get_json::<MusicFoldersPayload>("getMusicFolders.view", &[])
            .await?;
        Ok(payload
            .and_then(|p| p.music_folders)
            .map(|c| {
                c.music_folder
                    .into_iter()
                    .map(crate::dto::MusicFolderDto::into_domain)
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Queries the server's library scan status (`getScanStatus.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn get_scan_status(&self) -> Result<ScanStatus, SubsonicError> {
        let (_, payload) = self
            .get_json::<ScanStatusPayload>("getScanStatus.view", &[])
            .await?;
        Ok(payload
            .and_then(|p| p.scan_status)
            .map(crate::dto::ScanStatusDto::into_domain)
            .unwrap_or_default())
    }

    /// Triggers an on-demand library scan on the server (`startScan.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn start_scan(&self) -> Result<ScanStatus, SubsonicError> {
        let (_, payload) = self
            .get_json::<ScanStatusPayload>("startScan.view", &[])
            .await?;
        Ok(payload
            .and_then(|p| p.scan_status)
            .map(crate::dto::ScanStatusDto::into_domain)
            .unwrap_or_default())
    }

    /// Fetches random songs across the library (`getRandomSongs.view`).
    ///
    /// Returns `Ok(Vec::new())` when the server responds with Subsonic code `70`.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn get_random_songs(&self, size: u32) -> Result<Vec<Track>, SubsonicError> {
        let size_s = size.to_string();
        match self
            .get_json::<RandomSongsPayload>("getRandomSongs.view", &[("size", size_s.as_str())])
            .await
        {
            Ok((_, payload)) => Ok(payload
                .and_then(|p| p.random_songs)
                .map(|c| {
                    c.song
                        .into_iter()
                        .map(crate::dto::TrackDto::into_core)
                        .collect()
                })
                .unwrap_or_default()),
            Err(SubsonicError::Api { code: 70, .. }) => Ok(Vec::new()),
            Err(err) => Err(err),
        }
    }

    /// Fetches all indexed artists (`getArtists.view`).
    ///
    /// Returns `Ok(Vec::new())` when the server responds with Subsonic code `70` (empty library).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn get_artists(&self) -> Result<Vec<Artist>, SubsonicError> {
        self.get_artists_in_folder(None).await
    }

    /// Fetches indexed artists optionally scoped to a specific music folder (`getArtists.view`).
    ///
    /// Returns `Ok(Vec::new())` when the server responds with Subsonic code `70` (empty library).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn get_artists_in_folder(
        &self,
        music_folder_id: Option<&str>,
    ) -> Result<Vec<Artist>, SubsonicError> {
        let mut params = Vec::new();
        if let Some(fid) = music_folder_id {
            params.push(("musicFolderId", fid));
        }
        match self
            .get_json::<ArtistsPayload>("getArtists.view", &params)
            .await
        {
            Ok((_, payload)) => Ok(payload
                .and_then(|p| p.artists)
                .map(|container| {
                    container
                        .index
                        .into_iter()
                        .flat_map(|bucket| bucket.artist)
                        .map(crate::dto::ArtistDto::into_core)
                        .collect()
                })
                .unwrap_or_default()),
            Err(SubsonicError::Api { code: 70, .. }) => Ok(Vec::new()),
            Err(err) => Err(err),
        }
    }

    /// Fetches a single artist and their albums (`getArtist.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, decode failure, or missing artist payload.
    pub async fn get_artist_albums(
        &self,
        artist_id: &ArtistId,
    ) -> Result<(Artist, Vec<Album>), SubsonicError> {
        let (_, payload) = self
            .get_json::<SingleArtistPayload>("getArtist.view", &[("id", artist_id.as_str())])
            .await?;
        payload
            .and_then(|p| p.artist)
            .map(crate::dto::ArtistDto::into_artist_and_albums)
            .ok_or_else(|| SubsonicError::Decode(String::from("missing `artist` field")))
    }

    /// Fetches a paginated album list (`getAlbumList2.view`).
    ///
    /// Returns `Ok(Vec::new())` when the server responds with Subsonic code `70` (empty library).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn get_album_list2(
        &self,
        list_type: AlbumListType,
        size: u32,
        offset: u32,
    ) -> Result<Vec<Album>, SubsonicError> {
        self.get_album_list2_in_folder(list_type, size, offset, None)
            .await
    }

    /// Fetches a paginated album list optionally scoped to a specific music folder.
    ///
    /// Returns `Ok(Vec::new())` when the server responds with Subsonic code `70` (empty library).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn get_album_list2_in_folder(
        &self,
        list_type: AlbumListType,
        size: u32,
        offset: u32,
        music_folder_id: Option<&str>,
    ) -> Result<Vec<Album>, SubsonicError> {
        let size_s = size.to_string();
        let offset_s = offset.to_string();
        let mut params = vec![
            ("type", list_type.as_query_str()),
            ("size", size_s.as_str()),
            ("offset", offset_s.as_str()),
        ];
        if let Some(fid) = music_folder_id {
            params.push(("musicFolderId", fid));
        }
        match self
            .get_json::<AlbumList2Payload>("getAlbumList2.view", &params)
            .await
        {
            Ok((_, payload)) => Ok(payload
                .and_then(|p| p.album_list2)
                .map(|c| {
                    c.album
                        .into_iter()
                        .map(crate::dto::AlbumDto::into_core)
                        .collect()
                })
                .unwrap_or_default()),
            Err(SubsonicError::Api { code: 70, .. }) => Ok(Vec::new()),
            Err(err) => Err(err),
        }
    }

    /// Fetches a single album and its tracks (`getAlbum.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, decode failure, or missing album payload.
    pub async fn get_album(
        &self,
        album_id: &AlbumId,
    ) -> Result<(Album, Vec<Track>), SubsonicError> {
        let (_, payload) = self
            .get_json::<SingleAlbumPayload>("getAlbum.view", &[("id", album_id.as_str())])
            .await?;
        payload
            .and_then(|p| p.album)
            .map(crate::dto::AlbumDto::into_album_and_tracks)
            .ok_or_else(|| SubsonicError::Decode(String::from("missing `album` field")))
    }

    /// Fetches all visible playlists (`getPlaylists.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn get_playlists(&self) -> Result<Vec<Playlist>, SubsonicError> {
        let (_, payload) = self
            .get_json::<PlaylistsPayload>("getPlaylists.view", &[])
            .await?;
        let playlists = payload
            .and_then(|p| p.playlists)
            .map(|c| {
                c.playlist
                    .into_iter()
                    .map(crate::dto::PlaylistDto::into_core)
                    .collect()
            })
            .unwrap_or_default();
        Ok(playlists)
    }

    /// Fetches a single playlist and its tracks (`getPlaylist.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, decode failure, or missing playlist payload.
    pub async fn get_playlist(
        &self,
        playlist_id: &PlaylistId,
    ) -> Result<(Playlist, Vec<Track>), SubsonicError> {
        let (_, payload) = self
            .get_json::<SinglePlaylistPayload>("getPlaylist.view", &[("id", playlist_id.as_str())])
            .await?;
        payload
            .and_then(|p| p.playlist)
            .map(crate::dto::PlaylistDto::into_playlist_and_tracks)
            .ok_or_else(|| SubsonicError::Decode(String::from("missing `playlist` field")))
    }

    /// Creates a new playlist on the server (`createPlaylist.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn create_playlist(
        &self,
        name: &str,
        song_ids: &[TrackId],
    ) -> Result<(Playlist, Vec<Track>), SubsonicError> {
        let mut params: Vec<(&str, &str)> = vec![("name", name)];
        for id in song_ids {
            params.push(("songId", id.as_str()));
        }
        let (_, payload) = self
            .get_json::<SinglePlaylistPayload>("createPlaylist.view", &params)
            .await?;
        payload
            .and_then(|p| p.playlist)
            .map(crate::dto::PlaylistDto::into_playlist_and_tracks)
            .ok_or_else(|| SubsonicError::Decode(String::from("missing `playlist` field")))
    }

    /// Updates playlist metadata or membership on the server (`updatePlaylist.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport or API failure.
    pub async fn update_playlist(
        &self,
        playlist_id: &PlaylistId,
        name: Option<&str>,
        comment: Option<&str>,
        public: Option<bool>,
        songs_to_add: &[TrackId],
        song_indexes_to_remove: &[usize],
    ) -> Result<(), SubsonicError> {
        let remove_strs: Vec<String> = song_indexes_to_remove
            .iter()
            .map(ToString::to_string)
            .collect();
        let mut params: Vec<(&str, &str)> = vec![("playlistId", playlist_id.as_str())];
        if let Some(n) = name {
            params.push(("name", n));
        }
        if let Some(c) = comment {
            params.push(("comment", c));
        }
        if let Some(p) = public {
            params.push(("public", if p { "true" } else { "false" }));
        }
        for id in songs_to_add {
            params.push(("songIdToAdd", id.as_str()));
        }
        for idx in &remove_strs {
            params.push(("songIndexToRemove", idx.as_str()));
        }
        self.get_json::<EmptyPayload>("updatePlaylist.view", &params)
            .await?;
        Ok(())
    }

    /// Deletes a playlist on the server (`deletePlaylist.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport or API failure.
    pub async fn delete_playlist(&self, playlist_id: &PlaylistId) -> Result<(), SubsonicError> {
        self.get_json::<EmptyPayload>("deletePlaylist.view", &[("id", playlist_id.as_str())])
            .await?;
        Ok(())
    }

    /// Stars a track, album, or artist (`star.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport or API failure.
    pub async fn star(
        &self,
        track_id: Option<&TrackId>,
        album_id: Option<&AlbumId>,
        artist_id: Option<&ArtistId>,
    ) -> Result<(), SubsonicError> {
        self.toggle_star("star.view", track_id, album_id, artist_id)
            .await
    }

    /// Unstars a track, album, or artist (`unstar.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport or API failure.
    pub async fn unstar(
        &self,
        track_id: Option<&TrackId>,
        album_id: Option<&AlbumId>,
        artist_id: Option<&ArtistId>,
    ) -> Result<(), SubsonicError> {
        self.toggle_star("unstar.view", track_id, album_id, artist_id)
            .await
    }

    async fn toggle_star(
        &self,
        endpoint: &str,
        track_id: Option<&TrackId>,
        album_id: Option<&AlbumId>,
        artist_id: Option<&ArtistId>,
    ) -> Result<(), SubsonicError> {
        let mut params = Vec::new();
        if let Some(id) = track_id {
            params.push(("id", id.as_str()));
        }
        if let Some(id) = album_id {
            params.push(("albumId", id.as_str()));
        }
        if let Some(id) = artist_id {
            params.push(("artistId", id.as_str()));
        }
        self.get_json::<EmptyPayload>(endpoint, &params).await?;
        Ok(())
    }

    /// Executes a server-side search (`search3.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, API, or decode failure.
    pub async fn search3(
        &self,
        query: &str,
        artist_count: u32,
        album_count: u32,
        song_count: u32,
    ) -> Result<SearchResults, SubsonicError> {
        let artists_s = artist_count.to_string();
        let albums_s = album_count.to_string();
        let songs_s = song_count.to_string();
        let (_, payload) = self
            .get_json::<Search3Payload>(
                "search3.view",
                &[
                    ("query", query),
                    ("artistCount", artists_s.as_str()),
                    ("albumCount", albums_s.as_str()),
                    ("songCount", songs_s.as_str()),
                ],
            )
            .await?;
        Ok(payload
            .and_then(|p| p.search_result3)
            .map(crate::dto::Search3Container::into_core)
            .unwrap_or_default())
    }

    /// Downloads raw cover artwork bytes (`getCoverArt.view`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport or non-success `HTTP` status.
    pub async fn get_cover_art(
        &self,
        cover_art_id: &CoverArtId,
        size_px: Option<u32>,
    ) -> Result<Vec<u8>, SubsonicError> {
        let url = self.cover_art_url(cover_art_id, size_px)?;
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|err| SubsonicError::from_reqwest(&err))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(SubsonicError::Http {
                status: Some(status.as_u16()),
                message: format!("getCoverArt returned HTTP {}", status.as_u16()),
            });
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|err| SubsonicError::from_reqwest(&err))?;
        Ok(bytes.to_vec())
    }

    /// Fetches structured lyrics for a track (`getLyricsBySongId.view`).
    ///
    /// Returns `Ok(None)` when the server has no lyrics or responds with Subsonic code `70`.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, auth, or decode failure.
    pub async fn get_lyrics(&self, track_id: &TrackId) -> Result<Option<Lyrics>, SubsonicError> {
        match self
            .get_json::<LyricsListPayload>("getLyricsBySongId.view", &[("id", track_id.as_str())])
            .await
        {
            Ok((_, payload)) => Ok(payload
                .and_then(|p| p.lyrics_list)
                .and_then(|l| l.structured_lyrics.into_iter().next())
                .map(crate::dto::StructuredLyricsDto::into_domain)),
            Err(SubsonicError::Api { code: 70, .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Fetches synced/LRC or plain lyrics using `getLyricsBySongId.view` with fallback to legacy
    /// `getLyrics.view`.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport, auth, or decode failure.
    pub async fn get_track_lyrics(
        &self,
        track_id: &TrackId,
        artist: &str,
        title: &str,
    ) -> Result<Option<psyonic_core::TrackLyrics>, SubsonicError> {
        if let Ok(Some(structured)) = self.get_lyrics(track_id).await {
            let core = structured.into_core();
            if core.synced || core.plain_text.is_some() {
                return Ok(Some(core));
            }
        }
        match self
            .get_json::<LegacyLyricsPayload>(
                "getLyrics.view",
                &[("artist", artist), ("title", title)],
            )
            .await
        {
            Ok((_, payload)) => Ok(payload
                .and_then(|p| p.lyrics)
                .map(|l| psyonic_core::TrackLyrics::parse_lrc(&l.value))
                .filter(|t| t.synced || t.plain_text.is_some())),
            Err(SubsonicError::Api { code: 70, .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Reports now-playing (`submission = false`) or a completed play (`submission = true`).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport or API failure.
    pub async fn scrobble(
        &self,
        track_id: &TrackId,
        submission: bool,
        timestamp_ms: Option<u64>,
    ) -> Result<(), SubsonicError> {
        let submission_s = if submission { "true" } else { "false" };
        let time_s = timestamp_ms.map(|t| t.to_string());
        let mut params = vec![("id", track_id.as_str()), ("submission", submission_s)];
        if let Some(ref ts) = time_s {
            params.push(("time", ts.as_str()));
        }
        self.get_json::<EmptyPayload>("scrobble.view", &params)
            .await?;
        Ok(())
    }

    /// Downloads raw audio bytes for a track (`stream.view`) for offline caching.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] on transport or non-success `HTTP` status.
    pub async fn fetch_stream_bytes(&self, track_id: &TrackId) -> Result<Vec<u8>, SubsonicError> {
        let url = self.stream_url(track_id)?;
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|err| SubsonicError::from_reqwest(&err))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(SubsonicError::Http {
                status: Some(status.as_u16()),
                message: format!("stream returned HTTP {}", status.as_u16()),
            });
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|err| SubsonicError::from_reqwest(&err))?;
        Ok(bytes.to_vec())
    }

    /// Fetches an exact byte range from `stream.view` using an `HTTP` `Range` request.
    ///
    /// Supports both `206 Partial Content` (with `Content-Range` validation) and servers that
    /// ignore `Range` and respond `200 OK` (safely slicing the returned body).
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::InvalidRangeResponse`] on malformed or unsatisfiable ranges, or
    /// [`SubsonicError::Http`] on transport/status failures.
    pub async fn fetch_stream_range(
        &self,
        track_id: &TrackId,
        range: ByteRange,
    ) -> Result<RangeChunk, SubsonicError> {
        let url = self.stream_url(track_id)?;
        let resp = self
            .http
            .get(url)
            .header(RANGE, range.http_range_header())
            .send()
            .await
            .map_err(|err| SubsonicError::from_reqwest(&err))?;

        let status = resp.status();
        let content_type = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);

        match status {
            StatusCode::PARTIAL_CONTENT => {
                let cr_header = resp
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| {
                        SubsonicError::InvalidRangeResponse(String::from(
                            "missing Content-Range header on 206 response",
                        ))
                    })?;
                let parsed = parse_content_range(cr_header)?;
                if parsed.start != range.start() {
                    return Err(SubsonicError::InvalidRangeResponse(format!(
                        "server returned start offset {} instead of requested {}",
                        parsed.start,
                        range.start()
                    )));
                }
                let data = resp
                    .bytes()
                    .await
                    .map_err(|err| SubsonicError::from_reqwest(&err))?
                    .to_vec();
                Ok(RangeChunk {
                    range,
                    total_size: parsed.total_size,
                    data,
                    content_type,
                })
            }
            StatusCode::OK => {
                let body = resp
                    .bytes()
                    .await
                    .map_err(|err| SubsonicError::from_reqwest(&err))?;
                let total_u64 = u64::try_from(body.len()).unwrap_or(0);
                if range.start() >= total_u64 {
                    return Err(SubsonicError::InvalidRangeResponse(format!(
                        "requested start {} beyond response length {total_u64}",
                        range.start()
                    )));
                }
                let start = usize::try_from(range.start()).unwrap_or(usize::MAX);
                let end = usize::try_from(range.end_exclusive().min(total_u64)).unwrap_or(0);
                Ok(RangeChunk {
                    range,
                    total_size: Some(total_u64),
                    data: body[start..end].to_vec(),
                    content_type,
                })
            }
            StatusCode::RANGE_NOT_SATISFIABLE => Err(SubsonicError::InvalidRangeResponse(
                String::from("server returned 416 Range Not Satisfiable"),
            )),
            other => Err(SubsonicError::Http {
                status: Some(other.as_u16()),
                message: format!("stream returned HTTP {}", other.as_u16()),
            }),
        }
    }

    /// Opens a blocking `Read + Seek` [`HttpRangeReader`] for `track_id`.
    ///
    /// Use the returned reader only from a dedicated blocking/decoder thread.
    #[must_use]
    pub fn open_range_reader(
        &self,
        track_id: TrackId,
        total_size: Option<u64>,
        runtime: tokio::runtime::Handle,
        config: RangeStreamConfig,
    ) -> HttpRangeReader<ReqwestRangeFetcher> {
        let fetcher = ReqwestRangeFetcher::new(self.clone(), track_id, runtime);
        HttpRangeReader::new(fetcher, total_size, config)
    }

    async fn get_json<T>(
        &self,
        endpoint: &str,
        extra_params: &[(&str, &str)],
    ) -> Result<(ServerCapabilities, Option<T>), SubsonicError>
    where
        T: for<'de> Deserialize<'de>,
    {
        let url = self.authenticated_url(endpoint, extra_params)?;
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|err| SubsonicError::from_reqwest(&err))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(SubsonicError::Http {
                status: Some(status.as_u16()),
                message: format!("{endpoint} returned HTTP {}", status.as_u16()),
            });
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|err| SubsonicError::from_reqwest(&err))?;
        parse_envelope::<T>(&bytes)
    }
}

impl SubsonicClient for SubsonicHttpClient {
    fn server_name(&self) -> &str {
        &self.profile.name
    }

    fn stream_path(&self, track_id: &TrackId) -> String {
        format!("/rest/stream.view?id={}", track_id.as_str())
    }
}
