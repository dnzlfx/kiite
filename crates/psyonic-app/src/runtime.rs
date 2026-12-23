//! Application runtime wiring all 6 domain crates together via `psyonic-core`.

use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use iced::Task;
use psyonic_audio::{AudioEngine, MediaInput, PlaybackEngine, StreamMediaSource};
use psyonic_core::{
    AlbumId, ArtistId, ConnectionStatus, CoverArtId, PlayerCommand, PlayerEvent, PlaylistId,
    ServerId, ServerProfile, SyncPhase, SyncProgress, Track, TrackId,
};
use psyonic_desktop::{
    CredentialStore, DesktopBridge, MprisStateBridge, NowPlayingMetadata, OsKeyringStore,
    SecretPassword,
};
use psyonic_storage::{CoverArtDiskCache, OfflineAudioCache, SqliteLibraryStore};
use psyonic_subsonic::{AlbumListType, Credentials, RangeStreamConfig, SubsonicHttpClient};
use psyonic_ui::{Message, UiEffect};

use crate::paths::AppPaths;

const DEFAULT_COVER_CACHE_MAX_BYTES: u64 = 256 * 1024 * 1024;
const DEFAULT_SERVER_ID: &str = "primary";
const SYNC_PAGE_SIZE: u32 = 500;
const SYNC_ALBUM_CONCURRENCY: usize = 8;

/// Orchestrates `subsonic`, `storage`, `audio`, and `desktop` crates on behalf of `psyonic-ui`.
#[derive(Clone)]
pub struct AppRuntime {
    tokio_rt: Arc<tokio::runtime::Runtime>,
    store: Arc<SqliteLibraryStore>,
    cover_cache: Arc<CoverArtDiskCache>,
    offline_cache: Arc<OfflineAudioCache>,
    credentials: Arc<dyn CredentialStore>,
    active_server: Arc<RwLock<Option<ServerProfile>>>,
    subsonic: Arc<RwLock<Option<SubsonicHttpClient>>>,
    audio: Arc<Mutex<Option<PlaybackEngine>>>,
    mpris_bridge: Arc<Mutex<MprisStateBridge>>,
    mpris_cmd_rx: Arc<Mutex<Receiver<PlayerCommand>>>,
    #[cfg(target_os = "linux")]
    mpris_server: Arc<tokio::sync::Mutex<Option<psyonic_desktop::MprisServerHandle>>>,
}

impl AppRuntime {
    /// Initializes storage, keyring, audio engine (best-effort if headless), and `MPRIS`.
    ///
    /// # Errors
    ///
    /// Returns an error string if the `Tokio` runtime or local `SQLite` database cannot start.
    pub fn new(paths: &AppPaths) -> Result<Self, String> {
        let tokio_rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|err| format!("failed to start async runtime: {err}"))?,
        );

        let store = Arc::new(
            SqliteLibraryStore::open(&paths.library_db)
                .map_err(|err| format!("failed to open library database: {err}"))?,
        );
        let cover_cache = Arc::new(CoverArtDiskCache::new(
            &paths.cover_cache_dir,
            DEFAULT_COVER_CACHE_MAX_BYTES,
        ));
        let offline_cache = Arc::new(OfflineAudioCache::new(&paths.offline_audio_dir));
        let credentials: Arc<dyn CredentialStore> = Arc::new(OsKeyringStore::new());

        let audio_engine = PlaybackEngine::new_with_cpal(48_000 * 3 / 2).ok();
        let (mpris_tx, mpris_rx) = std::sync::mpsc::sync_channel(64);
        let mpris_bridge_inner = MprisStateBridge::new(mpris_tx);

        #[cfg(target_os = "linux")]
        let mpris_server = Arc::new(tokio::sync::Mutex::new(None));
        #[cfg(target_os = "linux")]
        {
            let server_slot = Arc::clone(&mpris_server);
            let bridge_clone = mpris_bridge_inner.clone();
            tokio_rt.spawn(async move {
                if let Ok(handle) = psyonic_desktop::MprisServerHandle::start(bridge_clone).await {
                    let mut guard = server_slot.lock().await;
                    *guard = Some(handle);
                }
            });
        }

        Ok(Self {
            tokio_rt,
            store,
            cover_cache,
            offline_cache,
            credentials,
            active_server: Arc::new(RwLock::new(None)),
            subsonic: Arc::new(RwLock::new(None)),
            audio: Arc::new(Mutex::new(audio_engine)),
            mpris_bridge: Arc::new(Mutex::new(mpris_bridge_inner)),
            mpris_cmd_rx: Arc::new(Mutex::new(mpris_rx)),
            #[cfg(target_os = "linux")]
            mpris_server,
        })
    }

    /// Loads saved server profile + cached library artists on startup and reconnects in background.
    pub fn boot_task(&self) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let mut msgs = Vec::new();
                let prefs = rt.store.list_prefs().unwrap_or_default();
                if !prefs.is_empty() {
                    msgs.push(Message::PrefsLoaded(prefs));
                }

                let servers = rt.store.list_servers().unwrap_or_default();
                msgs.push(Message::ServersLoaded(servers.clone()));
                let cover_bytes = rt.store.cover_cache_total_bytes().unwrap_or(0);
                msgs.push(Message::CacheStatsLoaded { cover_bytes });

                let Some(profile) = servers.into_iter().next() else {
                    msgs.push(Message::ConnectionUpdated(ConnectionStatus::Disconnected));
                    return msgs;
                };

                if let Ok(mut guard) = rt.active_server.write() {
                    *guard = Some(profile.clone());
                }
                let cached_artists = rt.store.list_artists(&profile.id).unwrap_or_default();
                let cached_albums = rt.store.list_albums(&profile.id, None).unwrap_or_default();
                let cached_tracks = rt.store.list_tracks(&profile.id, 500).unwrap_or_default();
                let cached_playlists = rt.store.list_playlists(&profile.id).unwrap_or_default();
                let offline_ids = rt
                    .store
                    .list_offline_track_ids(&profile.id)
                    .unwrap_or_default();
                let needs_initial_sync = cached_artists.is_empty() && cached_albums.is_empty();
                msgs.extend([
                    Message::ProfileLoaded(profile.clone()),
                    Message::ArtistsLoaded(cached_artists),
                    Message::AllAlbumsLoaded(cached_albums),
                    Message::AllTracksLoaded(cached_tracks),
                    Message::PlaylistsLoaded(cached_playlists),
                    Message::OfflineTracksLoaded(offline_ids),
                ]);

                let load_creds = Arc::clone(&rt.credentials);
                let load_sid = profile.id.clone();
                let load_user = profile.username.clone();
                let load_res =
                    run_off_runtime(move || load_creds.load_password(&load_sid, &load_user)).await;

                match load_res {
                    Ok(Some(secret)) => {
                        match Credentials::new(&profile.username, secret.expose_secret())
                            .and_then(|c| SubsonicHttpClient::new(profile.clone(), c))
                        {
                            Ok(client) => match client.ping().await {
                                Ok(_) => {
                                    let recent = client
                                        .get_album_list2(AlbumListType::Newest, 20, 0)
                                        .await
                                        .unwrap_or_default();
                                    let discover = client
                                        .get_album_list2(AlbumListType::Random, 20, 0)
                                        .await
                                        .unwrap_or_default();
                                    if let Ok(mut guard) = rt.subsonic.write() {
                                        *guard = Some(client);
                                    }
                                    msgs.push(Message::ConnectionUpdated(
                                        ConnectionStatus::Connected,
                                    ));
                                    msgs.push(Message::RecentAlbumsLoaded(recent));
                                    msgs.push(Message::DiscoverAlbumsLoaded(discover));
                                    if needs_initial_sync {
                                        msgs.push(Message::RefreshLibrary);
                                    }
                                }
                                Err(err) if err.is_auth_error() => {
                                    msgs.push(Message::ConnectionUpdated(
                                        ConnectionStatus::AuthFailed,
                                    ));
                                }
                                Err(err) => {
                                    msgs.push(Message::ConnectionUpdated(
                                        ConnectionStatus::Unreachable(err.to_string()),
                                    ));
                                }
                            },
                            Err(err) => {
                                msgs.push(Message::BannerError(Some(err.to_string())));
                            }
                        }
                    }
                    Ok(None) => {
                        msgs.push(Message::ConnectionUpdated(ConnectionStatus::AuthFailed));
                    }
                    Err(err) => {
                        msgs.push(Message::BannerError(Some(err.to_string())));
                    }
                }
                msgs
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    /// Executes a [`UiEffect`] emitted by `psyonic-ui` off the UI thread.
    pub fn execute_effect(&self, effect: UiEffect) -> Task<Message> {
        match effect {
            UiEffect::ConnectAndSave {
                name,
                base_url,
                username,
                password,
            } => self.connect_and_save(name, base_url, username, password),
            UiEffect::TriggerSync => self.sync_library(),
            UiEffect::TriggerServerScan => self.start_server_scan(),
            UiEffect::LoadAllAlbums => self.load_all_albums(),
            UiEffect::LoadPlaylists => self.load_playlists(),
            UiEffect::SelectArtist(artist_id) => self.load_albums(artist_id),
            UiEffect::SelectAlbum(album_id) => self.load_album_tracks(album_id),
            UiEffect::SelectPlaylist(playlist_id) => self.load_playlist_tracks(playlist_id),
            UiEffect::PlayAlbumById(album_id) => self.play_album_by_id(album_id),
            UiEffect::EnqueueAlbumById(album_id) => self.enqueue_album_by_id(album_id),
            UiEffect::SearchLibrary(query) => self.search_library(query),
            UiEffect::PlayTrackNow(track) => self.play_track(track),
            UiEffect::LoadLyrics {
                track_id,
                artist,
                title,
            } => self.load_lyrics(track_id, artist, title),
            UiEffect::CreatePlaylist { name } => self.create_playlist(name),
            UiEffect::CreatePlaylistWithTracks { name, track_ids } => {
                self.create_playlist_with_tracks(name, track_ids)
            }
            UiEffect::RenamePlaylist { playlist_id, name } => {
                self.update_playlist_meta(playlist_id, Some(name), None)
            }
            UiEffect::TogglePlaylistPublic {
                playlist_id,
                public,
            } => self.update_playlist_meta(playlist_id, None, Some(public)),
            UiEffect::DeletePlaylist(playlist_id) => self.delete_playlist(playlist_id),
            UiEffect::AddTrackToPlaylist {
                playlist_id,
                track_id,
            } => self.add_track_to_playlist(playlist_id, track_id),
            UiEffect::RemoveTrackFromPlaylist { playlist_id, index } => {
                self.remove_track_from_playlist(playlist_id, index)
            }
            UiEffect::ReorderPlaylistTracks {
                playlist_id,
                track_ids,
            } => self.reorder_playlist_tracks(playlist_id, track_ids),
            UiEffect::ToggleTrackStar { track_id, starred } => {
                self.toggle_track_star(track_id, starred)
            }
            UiEffect::ToggleAlbumStar { album_id, starred } => {
                self.toggle_album_star(album_id, starred)
            }
            UiEffect::FetchLuckyMix(count) => self.fetch_lucky_mix(count),
            UiEffect::DownloadTrackOffline(track) => self.download_track_offline(track),
            UiEffect::ClearCoverCache => self.clear_cover_cache(),
            UiEffect::SwitchServer(server_id) => self.switch_server(server_id),
            UiEffect::DeleteServer(server_id) => self.delete_server(server_id),
            UiEffect::SavePref { key, value } => self.save_pref(key, value),
            UiEffect::LoadCustomLogo(path) => self.load_custom_logo(path),
            UiEffect::ScrollLyricsTo(y) => Task::batch([
                iced::widget::operation::snap_to(
                    iced::widget::Id::new(psyonic_ui::QUEUE_LYRICS_SCROLL_ID),
                    iced::widget::operation::RelativeOffset {
                        x: Some(0.0),
                        y: Some(y),
                    },
                ),
                iced::widget::operation::snap_to(
                    iced::widget::Id::new(psyonic_ui::FULLSCREEN_LYRICS_SCROLL_ID),
                    iced::widget::operation::RelativeOffset {
                        x: Some(0.0),
                        y: Some(y),
                    },
                ),
            ]),
            UiEffect::CopyToClipboard(text) => iced::clipboard::write(text),
            UiEffect::DispatchPlayerCommand(cmd) => self.dispatch_player_command(cmd),
            UiEffect::ScrobbleCompleted(track_id) => self.scrobble_completed(track_id),
            UiEffect::LoadCoverArt(cover_id) => self.load_cover_art(cover_id),
        }
    }

    /// Polls playback engine events, active position, and incoming `MPRIS` commands.
    #[must_use]
    pub fn poll_tick(&self) -> Vec<Message> {
        let mut msgs = Vec::new();
        let mut changed = false;

        if let Ok(mut guard) = self.audio.lock()
            && let Some(engine) = guard.as_mut()
        {
            for event in engine.drain_events() {
                if let Ok(mut bridge) = self.mpris_bridge.lock() {
                    bridge.on_player_event(&event);
                }
                msgs.push(Message::PlayerEventReceived(event));
                changed = true;
            }
            let pos = engine.position_ms();
            let pos_evt = PlayerEvent::PositionMs(pos);
            if let Ok(mut bridge) = self.mpris_bridge.lock() {
                bridge.on_player_event(&pos_evt);
            }
            msgs.push(Message::PlayerEventReceived(pos_evt));
        }

        if let Ok(rx) = self.mpris_cmd_rx.lock() {
            while let Ok(cmd) = rx.try_recv() {
                let maybe_msg = match cmd {
                    PlayerCommand::TogglePlayPause | PlayerCommand::Resume => {
                        Some(Message::TogglePlayPause)
                    }
                    PlayerCommand::Pause | PlayerCommand::Stop => Some(Message::Stop),
                    PlayerCommand::NextTrack => Some(Message::NextTrack),
                    PlayerCommand::PreviousTrack => Some(Message::PreviousTrack),
                    PlayerCommand::SeekMs(ms) => Some(Message::SeekToMs(ms)),
                    PlayerCommand::SetVolumePercent(vol) => Some(Message::VolumeChanged(vol)),
                    PlayerCommand::SetRepeatMode(_) => Some(Message::CycleRepeatMode),
                    PlayerCommand::SetShuffle(_) => Some(Message::ToggleShuffle),
                    PlayerCommand::PlayTrack(id) => Some(Message::PlayTrack(id)),
                    PlayerCommand::SetEq(_) => None,
                };
                if let Some(msg) = maybe_msg {
                    msgs.push(msg);
                }
            }
        }

        #[cfg(target_os = "linux")]
        if changed {
            let server = Arc::clone(&self.mpris_server);
            self.tokio_rt.spawn(async move {
                let guard = server.lock().await;
                if let Some(handle) = guard.as_ref() {
                    let _ = handle.notify_player_properties_changed().await;
                }
            });
        }
        #[cfg(not(target_os = "linux"))]
        let _ = changed;

        msgs
    }

    fn connect_and_save(
        &self,
        name: String,
        base_url: String,
        username: String,
        password: String,
    ) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let profile = match ServerProfile::new(
                    ServerId::new(DEFAULT_SERVER_ID),
                    name,
                    base_url,
                    &username,
                ) {
                    Ok(p) => p,
                    Err(err) => {
                        return vec![
                            Message::ConnectionUpdated(ConnectionStatus::Disconnected),
                            Message::BannerError(Some(err.to_string())),
                        ];
                    }
                };
                let secret = match SecretPassword::new(password) {
                    Ok(s) => s,
                    Err(err) => {
                        return vec![
                            Message::ConnectionUpdated(ConnectionStatus::Disconnected),
                            Message::BannerError(Some(err.to_string())),
                        ];
                    }
                };
                let client = match Credentials::new(&username, secret.expose_secret())
                    .and_then(|c| SubsonicHttpClient::new(profile.clone(), c))
                {
                    Ok(c) => c,
                    Err(err) => {
                        return vec![
                            Message::ConnectionUpdated(ConnectionStatus::Disconnected),
                            Message::BannerError(Some(err.to_string())),
                        ];
                    }
                };

                if let Err(err) = client.ping().await {
                    let status = if err.is_auth_error() {
                        ConnectionStatus::AuthFailed
                    } else {
                        ConnectionStatus::Unreachable(err.to_string())
                    };
                    return vec![
                        Message::ConnectionUpdated(status),
                        Message::BannerError(Some(err.to_string())),
                    ];
                }

                let store_creds = Arc::clone(&rt.credentials);
                let store_sid = profile.id.clone();
                let store_user = profile.username.clone();
                let store_secret = secret.clone();
                let store_res = run_off_runtime(move || {
                    store_creds.store_password(&store_sid, &store_user, &store_secret)
                })
                .await;

                if let Err(err) = store_res {
                    return vec![
                        Message::ConnectionUpdated(ConnectionStatus::Disconnected),
                        Message::BannerError(Some(format!(
                            "Connected, but could not save credentials in OS keyring: {err}"
                        ))),
                    ];
                }
                if let Err(err) = rt.store.upsert_server(&profile) {
                    return vec![Message::BannerError(Some(err.to_string()))];
                }
                if let Ok(mut guard) = rt.active_server.write() {
                    *guard = Some(profile.clone());
                }
                if let Ok(mut guard) = rt.subsonic.write() {
                    *guard = Some(client);
                }

                vec![
                    Message::ProfileLoaded(profile),
                    Message::ConnectionUpdated(ConnectionStatus::Connected),
                    Message::RefreshLibrary,
                ]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn start_server_scan(&self) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::SyncStatusMessage(Some(String::from(
                        "Connect to a server in Settings before scanning.",
                    )))];
                };
                match client.start_scan().await {
                    Ok(status) => {
                        eprintln!(
                            "[psyonic scan] scanning={} count={} folders={}",
                            status.scanning, status.count, status.folder_count
                        );
                        let msg = if status.scanning {
                            format!(
                                "Navidrome scan running ({} files indexed so far)…",
                                status.count
                            )
                        } else {
                            format!("Navidrome scan finished ({} files).", status.count)
                        };
                        vec![
                            Message::SyncStatusMessage(Some(msg)),
                            Message::RefreshLibrary,
                        ]
                    }
                    Err(err) => {
                        eprintln!("[psyonic scan] error: {err}");
                        vec![
                            Message::SyncUpdated(SyncProgress {
                                phase: SyncPhase::Failed(err.to_string()),
                                processed: 0,
                                total: None,
                            }),
                            Message::SyncStatusMessage(Some(format!("Server scan failed: {err}"))),
                        ]
                    }
                }
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    #[allow(clippy::too_many_lines)]
    fn sync_library(&self) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![
                        Message::SyncUpdated(SyncProgress {
                            phase: SyncPhase::Failed(String::from("Not connected")),
                            processed: 0,
                            total: None,
                        }),
                        Message::SyncStatusMessage(Some(String::from(
                            "Connect to a server in Settings before syncing.",
                        ))),
                        Message::BannerError(Some(String::from(
                            "Connect to a server in Settings before syncing.",
                        ))),
                    ];
                };
                let server_id = client.profile().id.clone();
                let server_name = client.profile().name.clone();
                let username = client.profile().username.clone();

                let folders = match client.get_music_folders().await {
                    Ok(f) => f,
                    Err(err) => {
                        eprintln!("[psyonic sync] getMusicFolders error: {err}");
                        Vec::new()
                    }
                };
                let scan_status = client.get_scan_status().await.ok();
                let scan_count = scan_status.as_ref().map_or(0, |s| s.count);
                let is_scanning = scan_status.as_ref().is_some_and(|s| s.scanning);

                let mut artists = match client.get_artists().await {
                    Ok(a) => a,
                    Err(err) => {
                        eprintln!("[psyonic sync] getArtists error: {err}");
                        return vec![
                            Message::SyncUpdated(SyncProgress {
                                phase: SyncPhase::Failed(err.to_string()),
                                processed: 0,
                                total: None,
                            }),
                            Message::SyncStatusMessage(Some(format!("Sync failed: {err}"))),
                            Message::BannerError(Some(err.to_string())),
                        ];
                    }
                };
                if artists.is_empty() && !folders.is_empty() {
                    let mut seen = std::collections::HashSet::new();
                    for folder in &folders {
                        if let Ok(folder_artists) =
                            client.get_artists_in_folder(Some(&folder.id)).await
                        {
                            for artist in folder_artists {
                                if seen.insert(artist.id.clone()) {
                                    artists.push(artist);
                                }
                            }
                        }
                    }
                }

                let mut albums = Vec::new();
                let mut offset = 0_u32;
                loop {
                    match client
                        .get_album_list2(AlbumListType::AlphabeticalByName, SYNC_PAGE_SIZE, offset)
                        .await
                    {
                        Ok(page) if page.is_empty() => break,
                        Ok(page) => {
                            let count = u32::try_from(page.len()).unwrap_or(0);
                            albums.extend(page);
                            if count < SYNC_PAGE_SIZE {
                                break;
                            }
                            offset = offset.saturating_add(count);
                        }
                        Err(err) => {
                            eprintln!("[psyonic sync] getAlbumList2 error: {err}");
                            return vec![
                                Message::SyncUpdated(SyncProgress {
                                    phase: SyncPhase::Failed(err.to_string()),
                                    processed: 0,
                                    total: None,
                                }),
                                Message::SyncStatusMessage(Some(format!("Sync failed: {err}"))),
                                Message::BannerError(Some(err.to_string())),
                            ];
                        }
                    }
                }
                if albums.is_empty() && !folders.is_empty() {
                    let mut seen = std::collections::HashSet::new();
                    for folder in &folders {
                        let mut f_offset = 0_u32;
                        loop {
                            match client
                                .get_album_list2_in_folder(
                                    AlbumListType::AlphabeticalByName,
                                    SYNC_PAGE_SIZE,
                                    f_offset,
                                    Some(&folder.id),
                                )
                                .await
                            {
                                Ok(page) if page.is_empty() => break,
                                Ok(page) => {
                                    let count = u32::try_from(page.len()).unwrap_or(0);
                                    for album in page {
                                        if seen.insert(album.id.clone()) {
                                            albums.push(album);
                                        }
                                    }
                                    if count < SYNC_PAGE_SIZE {
                                        break;
                                    }
                                    f_offset = f_offset.saturating_add(count);
                                }
                                Err(_) => break,
                            }
                        }
                    }
                }

                let recent_albums = client
                    .get_album_list2(AlbumListType::Newest, 20, 0)
                    .await
                    .unwrap_or_default();
                let discover_albums = client
                    .get_album_list2(AlbumListType::Random, 20, 0)
                    .await
                    .unwrap_or_default();

                let mut tracks = Vec::new();
                let mut seen_tracks = std::collections::HashSet::new();

                if albums.is_empty() && artists.is_empty() {
                    let mut seen_artists = std::collections::HashSet::new();
                    let mut seen_albums = std::collections::HashSet::new();
                    if let Ok(found) = client.search3("", 200, 200, 500).await {
                        for artist in found.artists {
                            if seen_artists.insert(artist.id.clone()) {
                                artists.push(artist);
                            }
                        }
                        for album in found.albums {
                            if seen_albums.insert(album.id.clone()) {
                                albums.push(album);
                            }
                        }
                        for track in found.tracks {
                            if seen_tracks.insert(track.id.clone()) {
                                tracks.push(track);
                            }
                        }
                    }
                    if let Ok(random_songs) = client.get_random_songs(500).await {
                        for track in random_songs {
                            if seen_tracks.insert(track.id.clone()) {
                                tracks.push(track);
                            }
                        }
                    }
                }

                for chunk in albums.chunks(SYNC_ALBUM_CONCURRENCY) {
                    let mut join_set = tokio::task::JoinSet::new();
                    for album in chunk {
                        let c = client.clone();
                        let aid = album.id.clone();
                        join_set.spawn(async move { c.get_album(&aid).await });
                    }
                    while let Some(res) = join_set.join_next().await {
                        if let Ok(Ok((_, album_tracks))) = res {
                            for track in album_tracks {
                                if seen_tracks.insert(track.id.clone()) {
                                    tracks.push(track);
                                }
                            }
                        }
                    }
                }

                let playlists = client.get_playlists().await.unwrap_or_default();
                let mut playlist_entries = Vec::with_capacity(playlists.len());
                let mut playlist_track_total = 0_usize;
                for pl in &playlists {
                    if let Ok((_, pl_tracks)) = client.get_playlist(&pl.id).await {
                        let track_ids: Vec<TrackId> =
                            pl_tracks.iter().map(|t| t.id.clone()).collect();
                        playlist_track_total += track_ids.len();
                        for track in pl_tracks {
                            if seen_tracks.insert(track.id.clone()) {
                                tracks.push(track);
                            }
                        }
                        playlist_entries.push((pl, track_ids));
                    }
                }

                let folder_names = folders
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                eprintln!(
                    "[psyonic sync] server={server_name} user={username} folders={} \
                     scan_count={scan_count} scanning={is_scanning} artists={} albums={} \
                     tracks={} playlists={} playlist_tracks={playlist_track_total}",
                    folders.len(),
                    artists.len(),
                    albums.len(),
                    tracks.len(),
                    playlists.len(),
                );

                let status_message =
                    if !artists.is_empty() || !albums.is_empty() || !tracks.is_empty() {
                        format!(
                            "Synced {} artists · {} albums · {} tracks · {} playlists",
                            artists.len(),
                            albums.len(),
                            tracks.len(),
                            playlists.len()
                        )
                    } else if folders.is_empty() {
                        format!(
                            "Navidrome returned 0 accessible libraries for user '{username}' \
                         (server scan count: {scan_count}, playlists: {}). In Navidrome Web UI, \
                         open Settings → Users → '{username}' and assign your music library.",
                            playlists.len()
                        )
                    } else if scan_count == 0 {
                        format!(
                            "Navidrome reports 0 scanned files in {folder_names}. \
                         Click 'Scan Server' or verify the music folder path in Navidrome."
                        )
                    } else {
                        format!(
                            "Synced 0 artists, 0 albums, 0 tracks (folders: {folder_names}, \
                         server files: {scan_count}, playlists: {}).",
                            playlists.len()
                        )
                    };

                let now = now_unix_secs();
                match rt
                    .store
                    .replace_server_library(&server_id, &artists, &albums, &tracks, now)
                {
                    Ok(snap) => {
                        for (pl, track_ids) in &playlist_entries {
                            let _ = rt.store.upsert_playlist(&server_id, pl, track_ids);
                        }
                        let ui_tracks: Vec<Track> = tracks.into_iter().take(500).collect();
                        vec![
                            Message::ArtistsLoaded(artists),
                            Message::AllAlbumsLoaded(albums),
                            Message::RecentAlbumsLoaded(recent_albums),
                            Message::DiscoverAlbumsLoaded(discover_albums),
                            Message::AllTracksLoaded(ui_tracks),
                            Message::PlaylistsLoaded(playlists),
                            Message::SyncStatusMessage(Some(status_message)),
                            Message::SyncUpdated(SyncProgress {
                                phase: SyncPhase::Completed,
                                processed: snap.track_count,
                                total: Some(snap.track_count),
                            }),
                        ]
                    }
                    Err(err) => vec![
                        Message::SyncUpdated(SyncProgress {
                            phase: SyncPhase::Failed(err.to_string()),
                            processed: 0,
                            total: None,
                        }),
                        Message::SyncStatusMessage(Some(format!("Database error: {err}"))),
                        Message::BannerError(Some(err.to_string())),
                    ],
                }
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn load_all_albums(&self) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let server_id = self.active_server_id();
        Task::perform(
            async move {
                let Some(sid) = server_id else {
                    return Vec::new();
                };
                store.list_albums(&sid, None).unwrap_or_default()
            },
            Message::AllAlbumsLoaded,
        )
    }

    fn load_playlists(&self) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let server_id = self.active_server_id();
        Task::perform(
            async move {
                let Some(sid) = server_id else {
                    return Vec::new();
                };
                store.list_playlists(&sid).unwrap_or_default()
            },
            Message::PlaylistsLoaded,
        )
    }

    fn load_playlist_tracks(&self, playlist_id: PlaylistId) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let server_id = self.active_server_id();
        Task::perform(
            async move {
                let Some(sid) = server_id else {
                    return Vec::new();
                };
                store
                    .list_playlist_tracks(&sid, &playlist_id)
                    .unwrap_or_default()
            },
            Message::PlaylistTracksLoaded,
        )
    }

    fn scrobble_completed(&self, track_id: TrackId) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                if let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) {
                    let now_ms = u64::try_from(now_unix_secs()).ok().map(|s| s * 1_000);
                    let _ = client.scrobble(&track_id, true, now_ms).await;
                }
            },
            |()| Message::Tick,
        )
    }

    fn load_albums(&self, artist_id: ArtistId) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let server_id = self.active_server_id();
        Task::perform(
            async move {
                let Some(sid) = server_id else {
                    return Vec::new();
                };
                store
                    .list_albums(&sid, Some(&artist_id))
                    .unwrap_or_default()
            },
            Message::AlbumsLoaded,
        )
    }

    fn load_album_tracks(&self, album_id: AlbumId) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let server_id = self.active_server_id();
        Task::perform(
            async move {
                let Some(sid) = server_id else {
                    return Vec::new();
                };
                store.list_album_tracks(&sid, &album_id).unwrap_or_default()
            },
            Message::AlbumTracksLoaded,
        )
    }

    fn play_album_by_id(&self, album_id: AlbumId) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let server_id = self.active_server_id();
        Task::perform(
            async move {
                let Some(sid) = server_id else {
                    return Vec::new();
                };
                store.list_album_tracks(&sid, &album_id).unwrap_or_default()
            },
            |tracks| {
                if tracks.is_empty() {
                    vec![]
                } else {
                    vec![Message::AlbumTracksLoaded(tracks), Message::PlayAlbumTracks]
                }
            },
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn enqueue_album_by_id(&self, album_id: AlbumId) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let server_id = self.active_server_id();
        Task::perform(
            async move {
                let Some(sid) = server_id else {
                    return Vec::new();
                };
                store.list_album_tracks(&sid, &album_id).unwrap_or_default()
            },
            |tracks| {
                let mut msgs = vec![Message::AlbumTracksLoaded(tracks.clone())];
                for t in tracks {
                    msgs.push(Message::EnqueueTrack(t.id));
                }
                msgs
            },
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn load_lyrics(&self, track_id: TrackId, artist: String, title: String) -> Task<Message> {
        let rt = self.clone();
        let req_id = track_id.clone();
        Task::perform(
            async move {
                let client = rt.subsonic.read().ok().and_then(|g| g.clone())?;
                client
                    .get_track_lyrics(&req_id, &artist, &title)
                    .await
                    .ok()
                    .flatten()
            },
            move |lyrics| Message::LyricsLoaded {
                track_id: track_id.clone(),
                lyrics,
            },
        )
    }

    fn create_playlist(&self, name: String) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Connect to a server before creating playlists.",
                    )))];
                };
                match client.create_playlist(&name, &[]).await {
                    Ok((pl, tracks)) => {
                        if let Some(ref sid) = rt.active_server_id() {
                            let ids: Vec<TrackId> = tracks.iter().map(|t| t.id.clone()).collect();
                            let _ = rt.store.upsert_playlist(sid, &pl, &ids);
                        }
                        vec![Message::PlaylistCreated(pl)]
                    }
                    Err(err) => vec![Message::BannerError(Some(err.to_string()))],
                }
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn update_playlist_meta(
        &self,
        playlist_id: PlaylistId,
        name: Option<String>,
        public: Option<bool>,
    ) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Connect to a server before editing playlists.",
                    )))];
                };
                if let Err(err) = client
                    .update_playlist(&playlist_id, name.as_deref(), None, public, &[], &[])
                    .await
                {
                    return vec![Message::BannerError(Some(err.to_string()))];
                }
                if let Ok((pl, tracks)) = client.get_playlist(&playlist_id).await
                    && let Some(ref sid) = rt.active_server_id()
                {
                    let ids: Vec<TrackId> = tracks.iter().map(|t| t.id.clone()).collect();
                    let _ = rt.store.upsert_playlist(sid, &pl, &ids);
                }
                let updated = rt
                    .active_server_id()
                    .and_then(|sid| rt.store.list_playlists(&sid).ok())
                    .unwrap_or_default();
                vec![Message::PlaylistsLoaded(updated)]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn delete_playlist(&self, playlist_id: PlaylistId) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Connect to a server before deleting playlists.",
                    )))];
                };
                if let Err(err) = client.delete_playlist(&playlist_id).await {
                    return vec![Message::BannerError(Some(err.to_string()))];
                }
                if let Some(ref sid) = rt.active_server_id() {
                    let _ = rt.store.delete_playlist(sid, &playlist_id);
                }
                vec![Message::PlaylistDeleted(playlist_id)]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn add_track_to_playlist(&self, playlist_id: PlaylistId, track_id: TrackId) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Connect to a server before editing playlists.",
                    )))];
                };
                if let Err(err) = client
                    .update_playlist(&playlist_id, None, None, None, &[track_id], &[])
                    .await
                {
                    return vec![Message::BannerError(Some(err.to_string()))];
                }
                if let Ok((pl, tracks)) = client.get_playlist(&playlist_id).await
                    && let Some(ref sid) = rt.active_server_id()
                {
                    let _ = rt.store.upsert_tracks(sid, &tracks);
                    let ids: Vec<TrackId> = tracks.iter().map(|t| t.id.clone()).collect();
                    let _ = rt.store.upsert_playlist(sid, &pl, &ids);
                    let all_pls = rt.store.list_playlists(sid).unwrap_or_default();
                    return vec![
                        Message::PlaylistsLoaded(all_pls),
                        Message::PlaylistTracksLoaded(tracks),
                    ];
                }
                Vec::new()
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn remove_track_from_playlist(&self, playlist_id: PlaylistId, index: usize) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Connect to a server before editing playlists.",
                    )))];
                };
                if let Err(err) = client
                    .update_playlist(&playlist_id, None, None, None, &[], &[index])
                    .await
                {
                    return vec![Message::BannerError(Some(err.to_string()))];
                }
                if let Ok((pl, tracks)) = client.get_playlist(&playlist_id).await
                    && let Some(ref sid) = rt.active_server_id()
                {
                    let ids: Vec<TrackId> = tracks.iter().map(|t| t.id.clone()).collect();
                    let _ = rt.store.upsert_playlist(sid, &pl, &ids);
                    let all_pls = rt.store.list_playlists(sid).unwrap_or_default();
                    return vec![
                        Message::PlaylistsLoaded(all_pls),
                        Message::PlaylistTracksLoaded(tracks),
                    ];
                }
                Vec::new()
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn toggle_track_star(&self, track_id: TrackId, starred: bool) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                if let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) {
                    let res = if starred {
                        client.star(Some(&track_id), None, None).await
                    } else {
                        client.unstar(Some(&track_id), None, None).await
                    };
                    if let Err(err) = res {
                        return vec![Message::BannerError(Some(err.to_string()))];
                    }
                }
                if let Some(ref sid) = rt.active_server_id() {
                    let _ = rt.store.set_track_starred(sid, &track_id, starred);
                }
                vec![Message::TrackStarUpdated { track_id, starred }]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn toggle_album_star(&self, album_id: AlbumId, starred: bool) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                if let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) {
                    let res = if starred {
                        client.star(None, Some(&album_id), None).await
                    } else {
                        client.unstar(None, Some(&album_id), None).await
                    };
                    if let Err(err) = res {
                        return vec![Message::BannerError(Some(err.to_string()))];
                    }
                }
                if let Some(ref sid) = rt.active_server_id() {
                    let _ = rt.store.set_album_starred(sid, &album_id, starred);
                }
                vec![Message::AlbumStarUpdated { album_id, starred }]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn save_pref(&self, key: String, value: String) -> Task<Message> {
        let store = Arc::clone(&self.store);
        Task::perform(
            async move {
                let _ = store.set_pref(&key, &value);
            },
            |()| Message::Tick,
        )
    }

    fn create_playlist_with_tracks(&self, name: String, track_ids: Vec<TrackId>) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Connect to a server before saving playlists.",
                    )))];
                };
                match client.create_playlist(&name, &track_ids).await {
                    Ok((pl, tracks)) => {
                        if let Some(ref sid) = rt.active_server_id() {
                            let ids: Vec<TrackId> = tracks.iter().map(|t| t.id.clone()).collect();
                            let _ = rt.store.upsert_playlist(sid, &pl, &ids);
                        }
                        vec![Message::PlaylistCreated(pl)]
                    }
                    Err(err) => vec![Message::BannerError(Some(err.to_string()))],
                }
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn reorder_playlist_tracks(
        &self,
        playlist_id: PlaylistId,
        track_ids: Vec<TrackId>,
    ) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                if let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) {
                    let remove_indexes: Vec<usize> = (0..track_ids.len()).collect();
                    let _ = client
                        .update_playlist(
                            &playlist_id,
                            None,
                            None,
                            None,
                            &track_ids,
                            &remove_indexes,
                        )
                        .await;
                    if let Ok((pl, tracks)) = client.get_playlist(&playlist_id).await
                        && let Some(ref sid) = rt.active_server_id()
                    {
                        let ids: Vec<TrackId> = tracks.iter().map(|t| t.id.clone()).collect();
                        let _ = rt.store.upsert_playlist(sid, &pl, &ids);
                        return vec![Message::PlaylistTracksLoaded(tracks)];
                    }
                }
                Vec::new()
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn fetch_lucky_mix(&self, count: u32) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Connect to a server before starting a Lucky Mix.",
                    )))];
                };
                match client.get_random_songs(count).await {
                    Ok(songs) if !songs.is_empty() => {
                        let first_id = songs[0].id.clone();
                        vec![
                            Message::AlbumTracksLoaded(songs),
                            Message::PlayTrack(first_id),
                        ]
                    }
                    Ok(_) => vec![Message::BannerError(Some(String::from(
                        "Server returned no random songs.",
                    )))],
                    Err(err) => vec![Message::BannerError(Some(err.to_string()))],
                }
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn download_track_offline(&self, track: Track) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Some(sid) = rt.active_server_id() else {
                    return vec![Message::BannerError(Some(String::from(
                        "No active server selected.",
                    )))];
                };
                let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Connect to a server before downloading tracks.",
                    )))];
                };
                let bytes = match client.fetch_stream_bytes(&track.id).await {
                    Ok(b) => b,
                    Err(err) => return vec![Message::BannerError(Some(err.to_string()))],
                };
                let now = now_unix_secs();
                if let Err(err) = rt.offline_cache.put(
                    &rt.store,
                    &sid,
                    &track.id,
                    track.suffix.as_deref(),
                    track.content_type.as_deref(),
                    &bytes,
                    now,
                ) {
                    return vec![Message::BannerError(Some(err.to_string()))];
                }
                let ids = rt.store.list_offline_track_ids(&sid).unwrap_or_default();
                vec![Message::OfflineTracksLoaded(ids)]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn clear_cover_cache(&self) -> Task<Message> {
        let store = Arc::clone(&self.store);
        Task::perform(
            async move {
                if let Ok(paths) = store.clear_cover_cache_entries() {
                    for path in paths {
                        let _ = std::fs::remove_file(path);
                    }
                }
                Message::CacheStatsLoaded { cover_bytes: 0 }
            },
            |msg| msg,
        )
    }

    fn switch_server(&self, server_id: ServerId) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let Ok(Some(profile)) = rt.store.get_server(&server_id) else {
                    return vec![Message::BannerError(Some(String::from(
                        "Server profile not found.",
                    )))];
                };
                if let Ok(mut guard) = rt.active_server.write() {
                    *guard = Some(profile.clone());
                }
                let mut msgs = vec![
                    Message::ProfileLoaded(profile.clone()),
                    Message::ArtistsLoaded(rt.store.list_artists(&profile.id).unwrap_or_default()),
                    Message::AllAlbumsLoaded(
                        rt.store.list_albums(&profile.id, None).unwrap_or_default(),
                    ),
                    Message::AllTracksLoaded(
                        rt.store.list_tracks(&profile.id, 500).unwrap_or_default(),
                    ),
                    Message::PlaylistsLoaded(
                        rt.store.list_playlists(&profile.id).unwrap_or_default(),
                    ),
                    Message::OfflineTracksLoaded(
                        rt.store
                            .list_offline_track_ids(&profile.id)
                            .unwrap_or_default(),
                    ),
                ];

                let load_creds = Arc::clone(&rt.credentials);
                let sid = profile.id.clone();
                let user = profile.username.clone();
                let load_res = run_off_runtime(move || load_creds.load_password(&sid, &user)).await;
                if let Ok(Some(secret)) = load_res
                    && let Ok(client) = Credentials::new(&profile.username, secret.expose_secret())
                        .and_then(|c| SubsonicHttpClient::new(profile.clone(), c))
                {
                    match client.ping().await {
                        Ok(_) => {
                            if let Ok(mut guard) = rt.subsonic.write() {
                                *guard = Some(client);
                            }
                            msgs.push(Message::ConnectionUpdated(ConnectionStatus::Connected));
                        }
                        Err(err) => {
                            msgs.push(Message::ConnectionUpdated(ConnectionStatus::Unreachable(
                                err.to_string(),
                            )));
                        }
                    }
                } else {
                    msgs.push(Message::ConnectionUpdated(ConnectionStatus::AuthFailed));
                }
                msgs
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn delete_server(&self, server_id: ServerId) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                if let Ok(Some(profile)) = rt.store.get_server(&server_id) {
                    let creds = Arc::clone(&rt.credentials);
                    let sid = profile.id.clone();
                    let user = profile.username.clone();
                    let _ = run_off_runtime(move || creds.delete_password(&sid, &user)).await;
                }
                let _ = rt.store.delete_server(&server_id);
                let servers = rt.store.list_servers().unwrap_or_default();
                vec![Message::ServersLoaded(servers)]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn load_custom_logo(&self, path: String) -> Task<Message> {
        let _ = self;
        Task::perform(
            async move {
                let trimmed = path.trim();
                let bytes = match std::fs::read(trimmed) {
                    Ok(b) => b,
                    Err(err) => {
                        return vec![Message::BannerError(Some(format!(
                            "Could not load custom logo '{trimmed}': {err}"
                        )))];
                    }
                };
                let is_svg = trimmed.to_ascii_lowercase().ends_with(".svg");
                vec![Message::CustomLogoLoaded { is_svg, bytes }]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn search_library(&self, query: String) -> Task<Message> {
        let store = Arc::clone(&self.store);
        let server_id = self.active_server_id();
        Task::perform(
            async move {
                let Some(sid) = server_id else {
                    return psyonic_core::SearchResults::default();
                };
                store.search(&sid, &query, 100).unwrap_or_default()
            },
            Message::SearchCompleted,
        )
    }

    fn play_track(&self, track: Track) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let server_id = rt.active_server_id();
                let input = if let Some(ref sid) = server_id
                    && let Ok(Some(path)) = rt.offline_cache.get_path(&rt.store, sid, &track.id)
                {
                    MediaInput::from_file(track.id.clone(), path).map_err(|e| e.to_string())
                } else if let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) {
                    let reader = client.open_range_reader(
                        track.id.clone(),
                        track.size_bytes,
                        rt.tokio_rt.handle().clone(),
                        RangeStreamConfig::default(),
                    );
                    let source = StreamMediaSource::new(reader, track.size_bytes, true);
                    Ok(MediaInput {
                        track_id: track.id.clone(),
                        source: Box::new(source),
                        hint_extension: track.suffix.clone(),
                        hint_mime: track.content_type.clone(),
                    })
                } else {
                    Err(String::from("Not connected to a music server."))
                };

                let media_input = match input {
                    Ok(m) => m,
                    Err(err) => return vec![Message::BannerError(Some(err))],
                };

                if let Ok(mut guard) = rt.audio.lock() {
                    let Some(engine) = guard.as_mut() else {
                        return vec![Message::BannerError(Some(String::from(
                            "No audio output device is available.",
                        )))];
                    };
                    if let Err(err) = engine.load_and_play(media_input) {
                        return vec![Message::BannerError(Some(err.to_string()))];
                    }
                }

                if let Ok(mut bridge) = rt.mpris_bridge.lock() {
                    bridge.update_metadata(NowPlayingMetadata::from_track(&track, None));
                    bridge.on_player_event(&PlayerEvent::TrackChanged(Some(track.id.clone())));
                    bridge.on_player_event(&PlayerEvent::DurationMs(track.duration_ms));
                }

                // Best-effort now-playing report (never blocks or interrupts playback).
                if let Some(client) = rt.subsonic.read().ok().and_then(|g| g.clone()) {
                    let tid = track.id.clone();
                    rt.tokio_rt.spawn(async move {
                        let _ = client.scrobble(&tid, false, None).await;
                    });
                }

                vec![Message::BannerError(None)]
            },
            |msgs| msgs,
        )
        .then(|msgs| Task::batch(msgs.into_iter().map(Task::done)))
    }

    fn dispatch_player_command(&self, cmd: PlayerCommand) -> Task<Message> {
        let audio = Arc::clone(&self.audio);
        Task::perform(
            async move {
                if let Ok(mut guard) = audio.lock()
                    && let Some(engine) = guard.as_mut()
                {
                    let _ = engine.handle_command(cmd);
                }
            },
            |()| Message::Tick,
        )
    }

    fn load_cover_art(&self, cover_id: CoverArtId) -> Task<Message> {
        let rt = self.clone();
        Task::perform(
            async move {
                let server_id = rt.active_server_id()?;
                let now = now_unix_secs();
                if let Ok(Some(cached)) = rt
                    .cover_cache
                    .get(&rt.store, &server_id, &cover_id, 300, now)
                {
                    return Some(Message::CoverArtLoaded {
                        id: cover_id,
                        bytes: cached,
                    });
                }
                let client = rt.subsonic.read().ok().and_then(|g| g.clone())?;
                let bytes = client.get_cover_art(&cover_id, Some(300)).await.ok()?;
                let _ = rt
                    .cover_cache
                    .put(&rt.store, &server_id, &cover_id, 300, &bytes, now);
                Some(Message::CoverArtLoaded {
                    id: cover_id,
                    bytes,
                })
            },
            |opt| opt,
        )
        .then(|opt| opt.map_or_else(Task::none, Task::done))
    }

    fn active_server_id(&self) -> Option<ServerId> {
        self.active_server
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|p| p.id.clone()))
    }
}

/// Runs a blocking closure on a plain OS thread outside any `Tokio` runtime context.
///
/// Required for `keyring` v4 (`zbus-secret-service-keyring-store`), which internally creates or
/// drives its own synchronous runtime via `block_on` and panics if invoked on a `Tokio` worker.
async fn run_off_runtime<T, F>(work: F) -> Result<T, psyonic_desktop::DesktopError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, psyonic_desktop::DesktopError> + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name(String::from("psyonic-keyring"))
        .spawn(move || {
            let _ = tx.send(work());
        })
        .map_err(|err| {
            psyonic_desktop::DesktopError::KeyringUnavailable(format!(
                "failed to spawn keyring worker thread: {err}"
            ))
        })?;
    rx.await.map_err(|_| {
        psyonic_desktop::DesktopError::KeyringUnavailable(String::from(
            "keyring worker thread terminated unexpectedly",
        ))
    })?
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}
