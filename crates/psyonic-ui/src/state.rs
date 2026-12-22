//! Elm/MVU state, messages, pure reducer, and effect descriptions for `psyonic-ui`.

use std::collections::{HashMap, VecDeque};
use std::fmt;

use iced::widget::image::Handle as ImageHandle;
use psyonic_core::{
    Album, AlbumId, Artist, ArtistId, ConnectionStatus, CoverArtId, EqSettings, PlayQueue,
    PlaybackState, PlayerCommand, PlayerEvent, Playlist, PlaylistId, QueueItem, RepeatMode,
    SearchResults, ServerProfile, SyncPhase, SyncProgress, Track, TrackId, TrackLyrics,
    clamp_band_db, clamp_volume_percent,
};

use crate::UiShell;
use crate::theme::PsyonicTheme;

/// Maximum number of decoded cover art textures retained in UI memory.
pub const MAX_COVER_TEXTURES: usize = 128;

/// Display mode for the sidebar brand logo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrandLogoMode {
    #[default]
    Wordmark,
    Monogram,
    IconOnly,
    TextOnly,
    CustomImage,
    Hidden,
}

impl BrandLogoMode {
    /// Returns all logo modes in selector order.
    #[must_use]
    pub const fn all() -> [Self; 6] {
        [
            Self::Wordmark,
            Self::Monogram,
            Self::IconOnly,
            Self::TextOnly,
            Self::CustomImage,
            Self::Hidden,
        ]
    }

    /// Stable persistence identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Wordmark => "wordmark",
            Self::Monogram => "monogram",
            Self::IconOnly => "icon-only",
            Self::TextOnly => "text-only",
            Self::CustomImage => "custom-image",
            Self::Hidden => "hidden",
        }
    }

    /// Parses a persisted logo mode identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "wordmark" => Some(Self::Wordmark),
            "monogram" => Some(Self::Monogram),
            "icon-only" => Some(Self::IconOnly),
            "text-only" => Some(Self::TextOnly),
            "custom-image" => Some(Self::CustomImage),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }

    /// Human-readable label shown in Settings.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Wordmark => "Wordmark",
            Self::Monogram => "Monogram",
            Self::IconOnly => "Icon",
            Self::TextOnly => "Text",
            Self::CustomImage => "Custom",
            Self::Hidden => "Hidden",
        }
    }
}

/// Customizable branding, logo, and topbar header settings persisted via `app_prefs`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct BrandConfig {
    pub logo_mode: BrandLogoMode,
    pub custom_logo_path: String,
    pub app_title: String,
    pub header_badge_text: String,
    pub show_search_bar: bool,
    pub show_server_status: bool,
    pub show_sync_button: bool,
    pub show_codec_strip: bool,
    pub compact_sidebar: bool,
}

impl Default for BrandConfig {
    fn default() -> Self {
        Self {
            logo_mode: BrandLogoMode::Wordmark,
            custom_logo_path: String::new(),
            app_title: String::from("Psyonic"),
            header_badge_text: String::new(),
            show_search_bar: true,
            show_server_status: true,
            show_sync_button: true,
            show_codec_strip: true,
            compact_sidebar: false,
        }
    }
}

/// Top-level routes matching `Psysonic/psysonic`'s desktop sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum NavSection {
    #[default]
    Mainstage,
    NewReleases,
    AllAlbums,
    AlbumDetail(AlbumId),
    Tracks,
    RandomMix,
    Artists,
    ArtistDetail(ArtistId),
    Genres,
    Favorites,
    Playlists,
    MostPlayed,
    NowPlaying,
    Statistics,
    Equalizer,
    Search,
    Settings,
}

/// Active tab inside the right-hand queue drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QueueTab {
    #[default]
    Queue,
    Lyrics,
    Info,
}

/// Non-persistent server setup form state. Password is cleared immediately upon submission and
/// redacted in [`fmt::Debug`].
#[derive(Clone, PartialEq, Eq, Default)]
pub struct ServerForm {
    pub name: String,
    pub base_url: String,
    pub username: String,
    pub password: String,
}

impl fmt::Debug for ServerForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerForm")
            .field("name", &self.name)
            .field("base_url", &self.base_url)
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .finish()
    }
}

/// Asynchronous side effects emitted by [`AppState::reduce`] and executed by `psyonic-app`.
#[derive(Debug, Clone, PartialEq)]
pub enum UiEffect {
    ConnectAndSave {
        name: String,
        base_url: String,
        username: String,
        password: String,
    },
    TriggerSync,
    TriggerServerScan,
    LoadAllAlbums,
    LoadPlaylists,
    SelectArtist(ArtistId),
    SelectAlbum(AlbumId),
    SelectPlaylist(PlaylistId),
    PlayAlbumById(AlbumId),
    EnqueueAlbumById(AlbumId),
    SearchLibrary(String),
    PlayTrackNow(Track),
    LoadLyrics {
        track_id: TrackId,
        artist: String,
        title: String,
    },
    CreatePlaylist {
        name: String,
    },
    RenamePlaylist {
        playlist_id: PlaylistId,
        name: String,
    },
    TogglePlaylistPublic {
        playlist_id: PlaylistId,
        public: bool,
    },
    DeletePlaylist(PlaylistId),
    AddTrackToPlaylist {
        playlist_id: PlaylistId,
        track_id: TrackId,
    },
    RemoveTrackFromPlaylist {
        playlist_id: PlaylistId,
        index: usize,
    },
    ToggleTrackStar {
        track_id: TrackId,
        starred: bool,
    },
    ToggleAlbumStar {
        album_id: AlbumId,
        starred: bool,
    },
    SavePref {
        key: String,
        value: String,
    },
    LoadCustomLogo(String),
    DispatchPlayerCommand(PlayerCommand),
    ScrobbleCompleted(TrackId),
    LoadCoverArt(CoverArtId),
}

/// Messages processed by [`AppState::reduce`].
#[derive(Debug, Clone)]
pub enum Message {
    // Navigation & layout
    SelectSection(NavSection),
    NavigateBack,
    NavigateForward,
    ToggleQueuePanel,
    SelectQueueTab(QueueTab),
    ToggleFullscreen,
    CloseOverlays,
    SelectTheme(PsyonicTheme),
    OpenArtistDetail(ArtistId),
    OpenAlbumDetail(AlbumId),

    // Branding, logo & header customization
    SelectLogoMode(BrandLogoMode),
    CustomLogoPathChanged(String),
    ApplyCustomLogoPath,
    CustomLogoLoaded {
        is_svg: bool,
        bytes: Vec<u8>,
    },
    AppTitleChanged(String),
    HeaderBadgeChanged(String),
    ToggleShowSearchBar,
    ToggleShowServerStatus,
    ToggleShowSyncButton,
    ToggleShowCodecStrip,
    ToggleCompactSidebar,
    PrefsLoaded(Vec<(String, String)>),

    // Mainstage hero carousel
    HeroPrev,
    HeroNext,
    HeroSelect(usize),
    PlayHeroAlbum,
    EnqueueHeroAlbum,
    PlayRandomMix,

    // Server setup
    ServerNameChanged(String),
    ServerUrlChanged(String),
    ServerUsernameChanged(String),
    ServerPasswordChanged(String),
    SubmitServerConnect,

    // Library & search
    RefreshLibrary,
    TriggerServerScan,
    SyncStatusMessage(Option<String>),
    ArtistSelected(ArtistId),
    AlbumSelected(AlbumId),
    PlaylistSelected(PlaylistId),
    SearchQueryChanged(String),

    // Playlist CRUD & membership
    NewPlaylistNameChanged(String),
    CreatePlaylist,
    PlaylistCreated(Playlist),
    RenamePlaylistDraftChanged(String),
    RenameSelectedPlaylist,
    ToggleSelectedPlaylistPublic,
    RequestDeletePlaylist(Option<PlaylistId>),
    ConfirmDeletePlaylist(PlaylistId),
    PlaylistDeleted(PlaylistId),
    OpenAddToPlaylist(TrackId),
    CloseAddToPlaylist,
    AddTrackToPlaylist {
        playlist_id: PlaylistId,
        track_id: TrackId,
    },
    RemovePlaylistTrack(usize),

    // Favorites / starring
    ToggleTrackStar(TrackId),
    ToggleAlbumStar(AlbumId),
    TrackStarUpdated {
        track_id: TrackId,
        starred: bool,
    },
    AlbumStarUpdated {
        album_id: AlbumId,
        starred: bool,
    },

    // Lyrics timing
    NudgeLyricsOffset(i64),
    ResetLyricsOffset,

    // Equalizer
    ToggleEq,
    SetEqBand {
        band: usize,
        db: i8,
    },
    ApplyEqPreset([i8; 5]),

    // Playback & queue
    PlayTrack(TrackId),
    PlayAlbumTracks,
    PlayPlaylistTracks,
    EnqueuePlaylistTracks,
    EnqueueTrack(TrackId),
    PlayNextTrack(TrackId),
    RemoveQueueItem(usize),
    SelectQueueItem(usize),
    ClearQueue,
    TogglePlayPause,
    Stop,
    NextTrack,
    PreviousTrack,
    SeekToMs(u64),
    VolumeChanged(u8),
    CycleRepeatMode,
    ToggleShuffle,

    // Backend events / loaded snapshots
    ProfileLoaded(ServerProfile),
    ConnectionUpdated(ConnectionStatus),
    SyncUpdated(SyncProgress),
    ArtistsLoaded(Vec<Artist>),
    AllAlbumsLoaded(Vec<Album>),
    RecentAlbumsLoaded(Vec<Album>),
    DiscoverAlbumsLoaded(Vec<Album>),
    AllTracksLoaded(Vec<Track>),
    AlbumsLoaded(Vec<Album>),
    AlbumTracksLoaded(Vec<Track>),
    PlaylistsLoaded(Vec<Playlist>),
    PlaylistTracksLoaded(Vec<Track>),
    SearchCompleted(SearchResults),
    CoverArtLoaded {
        id: CoverArtId,
        bytes: Vec<u8>,
    },
    LyricsLoaded {
        track_id: TrackId,
        lyrics: Option<TrackLyrics>,
    },
    PlayerEventReceived(PlayerEvent),
    Tick,
    BannerError(Option<String>),
}

/// Root UI state model rendered by [`crate::view::view`].
pub struct AppState {
    pub theme: PsyonicTheme,
    pub brand: BrandConfig,
    pub custom_logo_image: Option<ImageHandle>,
    pub custom_logo_svg: Option<Vec<u8>>,
    pub section: NavSection,
    pub back_stack: Vec<NavSection>,
    pub forward_stack: Vec<NavSection>,
    pub queue_panel_open: bool,
    pub queue_tab: QueueTab,
    pub fullscreen_open: bool,
    pub hero_index: usize,
    pub connection: ConnectionStatus,
    pub server_form: ServerForm,
    pub sync_progress: SyncProgress,
    pub sync_status_message: Option<String>,
    pub artists: Vec<Artist>,
    pub selected_artist: Option<ArtistId>,
    pub all_albums: Vec<Album>,
    pub recent_albums: Vec<Album>,
    pub discover_albums: Vec<Album>,
    pub albums: Vec<Album>,
    pub selected_album: Option<AlbumId>,
    pub album_tracks: Vec<Track>,
    pub all_tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub selected_playlist: Option<PlaylistId>,
    pub playlist_tracks: Vec<Track>,
    pub new_playlist_name: String,
    pub rename_playlist_draft: String,
    pub confirm_delete_playlist: Option<PlaylistId>,
    pub add_to_playlist_track: Option<TrackId>,
    pub search_query: String,
    pub search_results: SearchResults,
    pub queue: PlayQueue,
    pub playback_state: PlaybackState,
    pub active_track_id: Option<TrackId>,
    pub active_lyrics: Option<TrackLyrics>,
    pub lyrics_offset_ms: i64,
    pub eq: EqSettings,
    user_stopped: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume_percent: u8,
    pub cover_art_handles: HashMap<CoverArtId, ImageHandle>,
    cover_art_order: VecDeque<CoverArtId>,
    track_cache: HashMap<TrackId, Track>,
    pub error_banner: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Creates an initialized empty [`AppState`] using the default Catppuccin Mocha theme.
    #[must_use]
    pub fn new() -> Self {
        Self {
            theme: PsyonicTheme::default(),
            brand: BrandConfig::default(),
            custom_logo_image: None,
            custom_logo_svg: None,
            section: NavSection::Mainstage,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            queue_panel_open: true,
            queue_tab: QueueTab::Queue,
            fullscreen_open: false,
            hero_index: 0,
            connection: ConnectionStatus::Disconnected,
            server_form: ServerForm::default(),
            sync_progress: SyncProgress::default(),
            sync_status_message: None,
            artists: Vec::new(),
            selected_artist: None,
            all_albums: Vec::new(),
            recent_albums: Vec::new(),
            discover_albums: Vec::new(),
            albums: Vec::new(),
            selected_album: None,
            album_tracks: Vec::new(),
            all_tracks: Vec::new(),
            playlists: Vec::new(),
            selected_playlist: None,
            playlist_tracks: Vec::new(),
            new_playlist_name: String::new(),
            rename_playlist_draft: String::new(),
            confirm_delete_playlist: None,
            add_to_playlist_track: None,
            search_query: String::new(),
            search_results: SearchResults::default(),
            queue: PlayQueue::new(),
            playback_state: PlaybackState::Stopped,
            active_track_id: None,
            active_lyrics: None,
            lyrics_offset_ms: 0,
            eq: EqSettings::default(),
            user_stopped: false,
            position_ms: 0,
            duration_ms: 0,
            volume_percent: 100,
            cover_art_handles: HashMap::new(),
            cover_art_order: VecDeque::new(),
            track_cache: HashMap::new(),
            error_banner: None,
        }
    }

    /// Computes the dynamic OS window title using [`BrandConfig::app_title`] and active track.
    #[must_use]
    pub fn window_title(&self) -> String {
        let base = if self.brand.app_title.trim().is_empty() {
            "Psyonic"
        } else {
            self.brand.app_title.trim()
        };
        if self.playback_state == PlaybackState::Playing
            && let Some(track) = self.active_track()
        {
            return format!("{} — {} · {base}", track.title, track.artist_name);
        }
        base.to_owned()
    }

    /// Effective lyric timestamp (ms) adjusted by [`Self::lyrics_offset_ms`].
    #[must_use]
    pub fn lyrics_position_ms(&self) -> u64 {
        let pos = i64::try_from(self.position_ms).unwrap_or(i64::MAX);
        u64::try_from(pos.saturating_add(self.lyrics_offset_ms).max(0)).unwrap_or(0)
    }

    /// Returns `true` when the centered Login screen should replace the main shell.
    #[must_use]
    pub fn should_show_login(&self) -> bool {
        !matches!(self.connection, ConnectionStatus::Connected)
            && self.artists.is_empty()
            && self.all_albums.is_empty()
            && self.section != NavSection::Settings
    }

    /// Returns the featured albums shown in the Mainstage hero carousel (up to 6).
    #[must_use]
    pub fn hero_albums(&self) -> &[Album] {
        let source = if self.recent_albums.is_empty() {
            &self.all_albums
        } else {
            &self.recent_albums
        };
        let end = source.len().min(6);
        &source[..end]
    }

    /// Returns the currently displayed hero album, if any.
    #[must_use]
    pub fn active_hero_album(&self) -> Option<&Album> {
        let list = self.hero_albums();
        if list.is_empty() {
            None
        } else {
            list.get(self.hero_index % list.len())
        }
    }

    /// Looks up full metadata for the currently playing track.
    #[must_use]
    pub fn active_track(&self) -> Option<&Track> {
        let id = self.active_track_id.as_ref()?;
        self.find_track(id)
    }

    /// Pure deterministic reducer mapping a [`Message`] into state updates and [`UiEffect`]s.
    #[allow(clippy::too_many_lines)]
    pub fn reduce(&mut self, msg: Message) -> Vec<UiEffect> {
        let mut effects = Vec::new();
        match msg {
            Message::SelectSection(section) => {
                self.fullscreen_open = false;
                self.navigate_to(section.clone());
                self.effects_for_section(&section, &mut effects);
            }
            Message::NavigateBack => {
                if let Some(prev) = self.back_stack.pop() {
                    let current = std::mem::replace(&mut self.section, prev.clone());
                    self.forward_stack.push(current);
                    self.effects_for_section(&prev, &mut effects);
                }
            }
            Message::NavigateForward => {
                if let Some(next) = self.forward_stack.pop() {
                    let current = std::mem::replace(&mut self.section, next.clone());
                    self.back_stack.push(current);
                    self.effects_for_section(&next, &mut effects);
                }
            }
            Message::ToggleQueuePanel => {
                self.queue_panel_open = !self.queue_panel_open;
            }
            Message::SelectQueueTab(tab) => {
                self.queue_tab = tab;
            }
            Message::ToggleFullscreen => {
                self.fullscreen_open = !self.fullscreen_open;
            }
            Message::CloseOverlays => {
                self.fullscreen_open = false;
                self.add_to_playlist_track = None;
                self.confirm_delete_playlist = None;
            }
            Message::SelectTheme(theme) => {
                self.theme = theme;
                effects.push(save_pref("ui.theme", theme.id()));
            }
            Message::OpenArtistDetail(id) | Message::ArtistSelected(id) => {
                self.selected_artist = Some(id.clone());
                self.navigate_to(NavSection::ArtistDetail(id.clone()));
                effects.push(UiEffect::SelectArtist(id));
            }
            Message::OpenAlbumDetail(id) | Message::AlbumSelected(id) => {
                self.selected_album = Some(id.clone());
                self.navigate_to(NavSection::AlbumDetail(id.clone()));
                effects.push(UiEffect::SelectAlbum(id));
            }
            Message::SelectLogoMode(mode) => {
                self.brand.logo_mode = mode;
                effects.push(save_pref("brand.logo_mode", mode.id()));
            }
            Message::CustomLogoPathChanged(path) => {
                self.brand.custom_logo_path = path;
            }
            Message::ApplyCustomLogoPath => {
                let path = self.brand.custom_logo_path.trim().to_owned();
                self.brand.custom_logo_path.clone_from(&path);
                effects.push(save_pref("brand.custom_logo_path", &path));
                if !path.is_empty() {
                    self.brand.logo_mode = BrandLogoMode::CustomImage;
                    effects.push(save_pref(
                        "brand.logo_mode",
                        BrandLogoMode::CustomImage.id(),
                    ));
                    effects.push(UiEffect::LoadCustomLogo(path));
                }
            }
            Message::CustomLogoLoaded { is_svg, bytes } => {
                if is_svg {
                    self.custom_logo_svg = Some(bytes);
                    self.custom_logo_image = None;
                } else {
                    self.custom_logo_image = Some(ImageHandle::from_bytes(bytes));
                    self.custom_logo_svg = None;
                }
            }
            Message::AppTitleChanged(title) => {
                self.brand.app_title.clone_from(&title);
                effects.push(save_pref("brand.app_title", &title));
            }
            Message::HeaderBadgeChanged(badge) => {
                self.brand.header_badge_text.clone_from(&badge);
                effects.push(save_pref("brand.header_badge_text", &badge));
            }
            Message::ToggleShowSearchBar => {
                self.brand.show_search_bar = !self.brand.show_search_bar;
                effects.push(save_bool(
                    "brand.show_search_bar",
                    self.brand.show_search_bar,
                ));
            }
            Message::ToggleShowServerStatus => {
                self.brand.show_server_status = !self.brand.show_server_status;
                effects.push(save_bool(
                    "brand.show_server_status",
                    self.brand.show_server_status,
                ));
            }
            Message::ToggleShowSyncButton => {
                self.brand.show_sync_button = !self.brand.show_sync_button;
                effects.push(save_bool(
                    "brand.show_sync_button",
                    self.brand.show_sync_button,
                ));
            }
            Message::ToggleShowCodecStrip => {
                self.brand.show_codec_strip = !self.brand.show_codec_strip;
                effects.push(save_bool(
                    "brand.show_codec_strip",
                    self.brand.show_codec_strip,
                ));
            }
            Message::ToggleCompactSidebar => {
                self.brand.compact_sidebar = !self.brand.compact_sidebar;
                effects.push(save_bool(
                    "brand.compact_sidebar",
                    self.brand.compact_sidebar,
                ));
            }
            Message::PrefsLoaded(prefs) => {
                self.apply_prefs(prefs, &mut effects);
            }
            Message::HeroPrev => {
                let len = self.hero_albums().len();
                if len > 0 {
                    self.hero_index = (self.hero_index + len - 1) % len;
                }
            }
            Message::HeroNext => {
                let len = self.hero_albums().len();
                if len > 0 {
                    self.hero_index = (self.hero_index + 1) % len;
                }
            }
            Message::HeroSelect(idx) => {
                let len = self.hero_albums().len();
                if len > 0 {
                    self.hero_index = idx % len;
                }
            }
            Message::PlayHeroAlbum => {
                if let Some(id) = self.active_hero_album().map(|a| a.id.clone()) {
                    effects.push(UiEffect::PlayAlbumById(id));
                }
            }
            Message::EnqueueHeroAlbum => {
                if let Some(id) = self.active_hero_album().map(|a| a.id.clone()) {
                    effects.push(UiEffect::EnqueueAlbumById(id));
                }
            }
            Message::PlayRandomMix => {
                if !self.all_tracks.is_empty() {
                    let mut mixed = self.all_tracks.clone();
                    mixed.reverse();
                    let take = mixed.len().min(30);
                    self.start_queue_with(&mixed[..take], &mut effects);
                }
            }
            Message::ServerNameChanged(val) => self.server_form.name = val,
            Message::ServerUrlChanged(val) => self.server_form.base_url = val,
            Message::ServerUsernameChanged(val) => self.server_form.username = val,
            Message::ServerPasswordChanged(val) => self.server_form.password = val,
            Message::SubmitServerConnect => {
                if self.server_form.name.trim().is_empty()
                    || self.server_form.base_url.trim().is_empty()
                    || self.server_form.username.trim().is_empty()
                    || self.server_form.password.is_empty()
                {
                    self.error_banner = Some(String::from(
                        "Please complete server name, URL, username, and password.",
                    ));
                    return effects;
                }
                self.error_banner = None;
                self.connection = ConnectionStatus::Connecting;
                let password = std::mem::take(&mut self.server_form.password);
                effects.push(UiEffect::ConnectAndSave {
                    name: self.server_form.name.trim().to_owned(),
                    base_url: self.server_form.base_url.trim().to_owned(),
                    username: self.server_form.username.trim().to_owned(),
                    password,
                });
            }
            Message::RefreshLibrary => {
                self.error_banner = None;
                self.sync_progress.phase = SyncPhase::FetchingArtists;
                self.sync_status_message = Some(String::from("Syncing library…"));
                effects.push(UiEffect::TriggerSync);
            }
            Message::TriggerServerScan => {
                self.error_banner = None;
                self.sync_progress.phase = SyncPhase::FetchingArtists;
                self.sync_status_message = Some(String::from("Triggering Navidrome server scan…"));
                effects.push(UiEffect::TriggerServerScan);
            }
            Message::SyncStatusMessage(msg) => {
                self.sync_status_message = msg;
            }
            Message::PlaylistSelected(id) => {
                if let Some(pl) = self.playlists.iter().find(|p| p.id == id) {
                    self.rename_playlist_draft.clone_from(&pl.name);
                }
                self.confirm_delete_playlist = None;
                self.selected_playlist = Some(id.clone());
                effects.push(UiEffect::SelectPlaylist(id));
            }
            Message::NewPlaylistNameChanged(val) => {
                self.new_playlist_name = val;
            }
            Message::CreatePlaylist => {
                let name = self.new_playlist_name.trim().to_owned();
                if !name.is_empty() {
                    self.new_playlist_name.clear();
                    effects.push(UiEffect::CreatePlaylist { name });
                }
            }
            Message::PlaylistCreated(pl) => {
                let id = pl.id.clone();
                self.rename_playlist_draft.clone_from(&pl.name);
                self.playlists.push(pl);
                self.selected_playlist = Some(id.clone());
                self.playlist_tracks.clear();
                effects.push(UiEffect::SelectPlaylist(id));
            }
            Message::RenamePlaylistDraftChanged(val) => {
                self.rename_playlist_draft = val;
            }
            Message::RenameSelectedPlaylist => {
                let name = self.rename_playlist_draft.trim().to_owned();
                if let Some(ref pid) = self.selected_playlist
                    && !name.is_empty()
                {
                    if let Some(pl) = self.playlists.iter_mut().find(|p| &p.id == pid) {
                        pl.name.clone_from(&name);
                    }
                    effects.push(UiEffect::RenamePlaylist {
                        playlist_id: pid.clone(),
                        name,
                    });
                }
            }
            Message::ToggleSelectedPlaylistPublic => {
                if let Some(ref pid) = self.selected_playlist
                    && let Some(pl) = self.playlists.iter_mut().find(|p| &p.id == pid)
                {
                    pl.public = !pl.public;
                    effects.push(UiEffect::TogglePlaylistPublic {
                        playlist_id: pid.clone(),
                        public: pl.public,
                    });
                }
            }
            Message::RequestDeletePlaylist(pid) => {
                self.confirm_delete_playlist = pid;
            }
            Message::ConfirmDeletePlaylist(pid) => {
                self.confirm_delete_playlist = None;
                effects.push(UiEffect::DeletePlaylist(pid));
            }
            Message::PlaylistDeleted(pid) => {
                self.playlists.retain(|p| p.id != pid);
                if self.selected_playlist.as_ref() == Some(&pid) {
                    self.selected_playlist = None;
                    self.playlist_tracks.clear();
                    self.rename_playlist_draft.clear();
                }
            }
            Message::OpenAddToPlaylist(tid) => {
                self.add_to_playlist_track = Some(tid);
            }
            Message::CloseAddToPlaylist => {
                self.add_to_playlist_track = None;
            }
            Message::AddTrackToPlaylist {
                playlist_id,
                track_id,
            } => {
                self.add_to_playlist_track = None;
                effects.push(UiEffect::AddTrackToPlaylist {
                    playlist_id,
                    track_id,
                });
            }
            Message::RemovePlaylistTrack(index) => {
                if let Some(ref pid) = self.selected_playlist
                    && index < self.playlist_tracks.len()
                {
                    self.playlist_tracks.remove(index);
                    effects.push(UiEffect::RemoveTrackFromPlaylist {
                        playlist_id: pid.clone(),
                        index,
                    });
                }
            }
            Message::ToggleTrackStar(track_id) => {
                let next = !self.find_track(&track_id).is_some_and(|t| t.starred);
                self.set_track_starred_local(&track_id, next);
                effects.push(UiEffect::ToggleTrackStar {
                    track_id,
                    starred: next,
                });
            }
            Message::ToggleAlbumStar(album_id) => {
                let next = !self
                    .all_albums
                    .iter()
                    .find(|a| a.id == album_id)
                    .is_some_and(|a| a.starred);
                self.set_album_starred_local(&album_id, next);
                effects.push(UiEffect::ToggleAlbumStar {
                    album_id,
                    starred: next,
                });
            }
            Message::TrackStarUpdated { track_id, starred } => {
                self.set_track_starred_local(&track_id, starred);
            }
            Message::AlbumStarUpdated { album_id, starred } => {
                self.set_album_starred_local(&album_id, starred);
            }
            Message::NudgeLyricsOffset(delta_ms) => {
                self.lyrics_offset_ms = self.lyrics_offset_ms.saturating_add(delta_ms);
            }
            Message::ResetLyricsOffset => {
                self.lyrics_offset_ms = 0;
            }
            Message::ToggleEq => {
                self.eq.enabled = !self.eq.enabled;
                effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::SetEq(
                    self.eq,
                )));
            }
            Message::SetEqBand { band, db } => {
                if band < 5 {
                    self.eq.bands_db[band] = clamp_band_db(db);
                    effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::SetEq(
                        self.eq,
                    )));
                }
            }
            Message::ApplyEqPreset(bands) => {
                self.eq.enabled = true;
                self.eq.bands_db = bands;
                self.eq = self.eq.clamped();
                effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::SetEq(
                    self.eq,
                )));
            }
            Message::SearchQueryChanged(query) => {
                self.search_query.clone_from(&query);
                if self.section != NavSection::Search && !query.is_empty() {
                    self.navigate_to(NavSection::Search);
                }
                effects.push(UiEffect::SearchLibrary(query));
            }
            Message::PlayTrack(track_id) => {
                if let Some(track) = self.find_track(&track_id).cloned() {
                    self.start_queue_with(&[track], &mut effects);
                }
            }
            Message::PlayAlbumTracks => {
                let tracks = self.album_tracks.clone();
                if !tracks.is_empty() {
                    self.start_queue_with(&tracks, &mut effects);
                }
            }
            Message::PlayPlaylistTracks => {
                let tracks = self.playlist_tracks.clone();
                if !tracks.is_empty() {
                    self.start_queue_with(&tracks, &mut effects);
                }
            }
            Message::EnqueuePlaylistTracks => {
                let tracks = self.playlist_tracks.clone();
                for track in tracks {
                    self.queue.enqueue(QueueItem::from_track(&track));
                    self.track_cache.insert(track.id.clone(), track);
                }
            }
            Message::EnqueueTrack(track_id) => {
                if let Some(track) = self.find_track(&track_id).cloned() {
                    self.queue.enqueue(QueueItem::from_track(&track));
                    self.track_cache.insert(track.id.clone(), track);
                }
            }
            Message::PlayNextTrack(track_id) => {
                if let Some(track) = self.find_track(&track_id).cloned() {
                    self.queue.insert_next(QueueItem::from_track(&track));
                    self.track_cache.insert(track.id.clone(), track);
                }
            }
            Message::RemoveQueueItem(idx) => {
                self.queue.remove(idx);
            }
            Message::SelectQueueItem(idx) => {
                if let Some(item) = self.queue.select(idx) {
                    let tid = item.track_id.clone();
                    self.play_cached_track(&tid, &mut effects);
                }
            }
            Message::ClearQueue => {
                self.queue.clear();
                self.active_track_id = None;
                self.active_lyrics = None;
                self.user_stopped = true;
                self.position_ms = 0;
                self.duration_ms = 0;
                effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::Stop));
            }
            Message::TogglePlayPause => {
                effects.push(UiEffect::DispatchPlayerCommand(
                    PlayerCommand::TogglePlayPause,
                ));
            }
            Message::Stop => {
                self.user_stopped = true;
                self.position_ms = 0;
                effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::Stop));
            }
            Message::NextTrack => {
                self.advance_next(&mut effects);
            }
            Message::PreviousTrack => {
                if let Some(item) = self.queue.previous() {
                    let tid = item.track_id.clone();
                    self.play_cached_track(&tid, &mut effects);
                }
            }
            Message::SeekToMs(ms) => {
                self.position_ms = ms;
                effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::SeekMs(ms)));
            }
            Message::VolumeChanged(vol) => {
                let clamped = clamp_volume_percent(vol);
                self.volume_percent = clamped;
                effects.push(UiEffect::DispatchPlayerCommand(
                    PlayerCommand::SetVolumePercent(clamped),
                ));
            }
            Message::CycleRepeatMode => {
                let next = match self.queue.repeat_mode() {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                self.queue.set_repeat_mode(next);
                effects.push(UiEffect::DispatchPlayerCommand(
                    PlayerCommand::SetRepeatMode(next),
                ));
            }
            Message::ToggleShuffle => {
                let next = !self.queue.is_shuffle();
                self.queue.set_shuffle(next);
                effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::SetShuffle(
                    next,
                )));
            }
            Message::ProfileLoaded(profile) => {
                self.server_form.name = profile.name;
                self.server_form.base_url = profile.base_url;
                self.server_form.username = profile.username;
            }
            Message::ConnectionUpdated(status) => {
                self.connection = status;
            }
            Message::SyncUpdated(progress) => {
                self.sync_progress = progress;
            }
            Message::ArtistsLoaded(artists) => {
                self.artists = artists;
            }
            Message::AllAlbumsLoaded(albums) => {
                self.queue_cover_loads(&albums, 48, &mut effects);
                self.all_albums = albums;
                self.hero_index = 0;
            }
            Message::RecentAlbumsLoaded(albums) => {
                self.queue_cover_loads(&albums, 24, &mut effects);
                self.recent_albums = albums;
                self.hero_index = 0;
            }
            Message::DiscoverAlbumsLoaded(albums) => {
                self.queue_cover_loads(&albums, 24, &mut effects);
                self.discover_albums = albums;
            }
            Message::AllTracksLoaded(tracks) => {
                self.cache_tracks(&tracks);
                self.all_tracks = tracks;
            }
            Message::AlbumsLoaded(albums) => {
                self.queue_cover_loads(&albums, 40, &mut effects);
                self.albums = albums;
            }
            Message::AlbumTracksLoaded(tracks) => {
                self.cache_tracks(&tracks);
                self.album_tracks = tracks;
            }
            Message::PlaylistsLoaded(playlists) => {
                self.playlists = playlists;
            }
            Message::PlaylistTracksLoaded(tracks) => {
                self.cache_tracks(&tracks);
                self.playlist_tracks = tracks;
            }
            Message::SearchCompleted(results) => {
                self.queue_cover_loads(&results.albums, 24, &mut effects);
                self.cache_tracks(&results.tracks);
                self.search_results = results;
            }
            Message::CoverArtLoaded { id, bytes } => {
                self.insert_cover_art(id, ImageHandle::from_bytes(bytes));
            }
            Message::LyricsLoaded { track_id, lyrics } => {
                if self.active_track_id.as_ref() == Some(&track_id) {
                    self.active_lyrics = lyrics;
                }
            }
            Message::PlayerEventReceived(event) => self.apply_player_event(event, &mut effects),
            Message::Tick => {}
            Message::BannerError(err) => {
                self.error_banner = err;
            }
        }
        effects
    }

    fn apply_prefs(&mut self, prefs: Vec<(String, String)>, effects: &mut Vec<UiEffect>) {
        for (k, v) in prefs {
            match k.as_str() {
                "ui.theme" => {
                    if let Some(t) = PsyonicTheme::from_id(&v) {
                        self.theme = t;
                    }
                }
                "brand.logo_mode" => {
                    if let Some(mode) = BrandLogoMode::from_id(&v) {
                        self.brand.logo_mode = mode;
                    }
                }
                "brand.custom_logo_path" => {
                    if !v.trim().is_empty() {
                        effects.push(UiEffect::LoadCustomLogo(v.clone()));
                    }
                    self.brand.custom_logo_path = v;
                }
                "brand.app_title" => {
                    if !v.trim().is_empty() {
                        self.brand.app_title = v;
                    }
                }
                "brand.header_badge_text" => self.brand.header_badge_text = v,
                "brand.show_search_bar" => self.brand.show_search_bar = v == "true",
                "brand.show_server_status" => self.brand.show_server_status = v == "true",
                "brand.show_sync_button" => self.brand.show_sync_button = v == "true",
                "brand.show_codec_strip" => self.brand.show_codec_strip = v == "true",
                "brand.compact_sidebar" => self.brand.compact_sidebar = v == "true",
                _ => {}
            }
        }
    }

    fn set_track_starred_local(&mut self, track_id: &TrackId, starred: bool) {
        if let Some(t) = self.track_cache.get_mut(track_id) {
            t.starred = starred;
        }
        for list in [
            &mut self.album_tracks,
            &mut self.playlist_tracks,
            &mut self.all_tracks,
            &mut self.search_results.tracks,
        ] {
            for t in list.iter_mut().filter(|t| &t.id == track_id) {
                t.starred = starred;
            }
        }
    }

    fn set_album_starred_local(&mut self, album_id: &AlbumId, starred: bool) {
        for list in [
            &mut self.all_albums,
            &mut self.recent_albums,
            &mut self.discover_albums,
            &mut self.albums,
            &mut self.search_results.albums,
        ] {
            for a in list.iter_mut().filter(|a| &a.id == album_id) {
                a.starred = starred;
            }
        }
    }

    fn navigate_to(&mut self, target: NavSection) {
        if self.section == target {
            return;
        }
        let prev = std::mem::replace(&mut self.section, target);
        self.back_stack.push(prev);
        self.forward_stack.clear();
    }

    fn effects_for_section(&self, section: &NavSection, effects: &mut Vec<UiEffect>) {
        match section {
            NavSection::Mainstage
            | NavSection::NewReleases
            | NavSection::AllAlbums
            | NavSection::Genres
            | NavSection::Favorites
            | NavSection::MostPlayed
            | NavSection::Statistics
                if self.all_albums.is_empty() =>
            {
                effects.push(UiEffect::LoadAllAlbums);
            }
            NavSection::Playlists if self.playlists.is_empty() => {
                effects.push(UiEffect::LoadPlaylists);
            }
            NavSection::AlbumDetail(id) => effects.push(UiEffect::SelectAlbum(id.clone())),
            NavSection::ArtistDetail(id) => effects.push(UiEffect::SelectArtist(id.clone())),
            _ => {}
        }
    }

    fn start_queue_with(&mut self, tracks: &[Track], effects: &mut Vec<UiEffect>) {
        self.cache_tracks(tracks);
        let first = tracks[0].clone();
        let items: Vec<QueueItem> = tracks.iter().map(QueueItem::from_track).collect();
        self.queue.replace(items, Some(0));
        self.active_track_id = Some(first.id.clone());
        self.active_lyrics = None;
        self.lyrics_offset_ms = 0;
        self.user_stopped = false;
        self.duration_ms = first.duration_ms;
        self.position_ms = 0;
        if let Some(ref cid) = first.cover_art_id
            && !self.cover_art_handles.contains_key(cid)
        {
            effects.push(UiEffect::LoadCoverArt(cid.clone()));
        }
        effects.push(UiEffect::LoadLyrics {
            track_id: first.id.clone(),
            artist: first.artist_name.clone(),
            title: first.title.clone(),
        });
        effects.push(UiEffect::PlayTrackNow(first));
    }

    fn advance_next(&mut self, effects: &mut Vec<UiEffect>) {
        if let Some(item) = self.queue.next() {
            let tid = item.track_id.clone();
            self.play_cached_track(&tid, effects);
        } else {
            self.user_stopped = true;
            self.active_track_id = None;
            self.active_lyrics = None;
            effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::Stop));
        }
    }

    fn play_cached_track(&mut self, tid: &TrackId, effects: &mut Vec<UiEffect>) {
        if let Some(track) = self.find_track(tid).cloned() {
            self.active_track_id = Some(track.id.clone());
            self.active_lyrics = None;
            self.lyrics_offset_ms = 0;
            self.user_stopped = false;
            self.duration_ms = track.duration_ms;
            self.position_ms = 0;
            if let Some(ref cid) = track.cover_art_id
                && !self.cover_art_handles.contains_key(cid)
            {
                effects.push(UiEffect::LoadCoverArt(cid.clone()));
            }
            effects.push(UiEffect::LoadLyrics {
                track_id: track.id.clone(),
                artist: track.artist_name.clone(),
                title: track.title.clone(),
            });
            effects.push(UiEffect::PlayTrackNow(track));
        }
    }

    fn apply_player_event(&mut self, event: PlayerEvent, effects: &mut Vec<UiEffect>) {
        match event {
            PlayerEvent::StateChanged(state) => {
                let prev = self.playback_state;
                self.playback_state = state;
                if prev == PlaybackState::Playing
                    && state == PlaybackState::Stopped
                    && !self.user_stopped
                {
                    if let Some(finished_id) = self.active_track_id.take() {
                        effects.push(UiEffect::ScrobbleCompleted(finished_id));
                    }
                    self.advance_next(effects);
                }
            }
            PlayerEvent::TrackChanged(None) => {
                self.position_ms = 0;
            }
            PlayerEvent::TrackChanged(Some(id)) => {
                self.active_track_id = Some(id);
            }
            PlayerEvent::QueueChanged => {}
            PlayerEvent::PositionMs(ms) => {
                self.position_ms = ms;
            }
            PlayerEvent::DurationMs(ms) => {
                self.duration_ms = ms;
            }
            PlayerEvent::VolumeChanged(vol) => {
                self.volume_percent = clamp_volume_percent(vol);
            }
            PlayerEvent::Error(msg) => {
                self.error_banner = Some(msg);
            }
        }
    }

    fn cache_tracks(&mut self, tracks: &[Track]) {
        for track in tracks {
            self.track_cache.insert(track.id.clone(), track.clone());
        }
    }

    fn find_track(&self, id: &TrackId) -> Option<&Track> {
        self.track_cache
            .get(id)
            .or_else(|| self.album_tracks.iter().find(|t| &t.id == id))
            .or_else(|| self.playlist_tracks.iter().find(|t| &t.id == id))
            .or_else(|| self.all_tracks.iter().find(|t| &t.id == id))
            .or_else(|| self.search_results.tracks.iter().find(|t| &t.id == id))
    }

    fn queue_cover_loads(&self, albums: &[Album], max_count: usize, effects: &mut Vec<UiEffect>) {
        for album in albums.iter().take(max_count) {
            if let Some(ref cid) = album.cover_art_id
                && !self.cover_art_handles.contains_key(cid)
            {
                effects.push(UiEffect::LoadCoverArt(cid.clone()));
            }
        }
    }

    fn insert_cover_art(&mut self, id: CoverArtId, handle: ImageHandle) {
        if self.cover_art_handles.contains_key(&id) {
            self.cover_art_order.retain(|existing| existing != &id);
        } else if self.cover_art_handles.len() >= MAX_COVER_TEXTURES
            && let Some(oldest) = self.cover_art_order.pop_front()
        {
            self.cover_art_handles.remove(&oldest);
        }
        self.cover_art_order.push_back(id.clone());
        self.cover_art_handles.insert(id, handle);
    }
}

fn save_pref(key: &str, value: &str) -> UiEffect {
    UiEffect::SavePref {
        key: key.to_owned(),
        value: value.to_owned(),
    }
}

fn save_bool(key: &str, value: bool) -> UiEffect {
    save_pref(key, if value { "true" } else { "false" })
}

impl UiShell for AppState {
    fn set_playback_state(&mut self, state: PlaybackState) {
        self.playback_state = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(id: &str, title: &str) -> Track {
        Track {
            id: TrackId::new(id),
            title: title.to_owned(),
            album_id: Some(AlbumId::new("alb-1")),
            album_title: Some(String::from("Album")),
            artist_id: Some(ArtistId::new("art-1")),
            artist_name: String::from("Artist"),
            track_number: Some(1),
            disc_number: Some(1),
            duration_ms: 180_000,
            bit_rate_kbps: Some(900),
            sample_rate_hz: Some(44_100),
            bit_depth: Some(16),
            channels: Some(2),
            content_type: Some(String::from("audio/flac")),
            suffix: Some(String::from("flac")),
            size_bytes: Some(20_000_000),
            cover_art_id: None,
            starred: false,
            replay_gain_track_db: None,
            replay_gain_album_db: None,
        }
    }

    #[test]
    fn server_form_redacts_password_and_submit_clears_it() {
        let mut state = AppState::new();
        assert!(state.should_show_login());

        state.server_form.name = String::from("Home");
        state.server_form.base_url = String::from("https://music.example.com");
        state.server_form.username = String::from("alice");
        state.server_form.password = String::from("my-secret-pw");

        assert!(!format!("{:?}", state.server_form).contains("my-secret-pw"));

        let effects = state.reduce(Message::SubmitServerConnect);
        assert_eq!(state.connection, ConnectionStatus::Connecting);
        assert!(state.server_form.password.is_empty());
        assert!(matches!(
            effects.first(),
            Some(UiEffect::ConnectAndSave { .. })
        ));
    }

    #[test]
    fn navigation_history_theme_and_queue_drawer() {
        let mut state = AppState::new();
        assert_eq!(state.theme, PsyonicTheme::CatppuccinMocha);

        let fx = state.reduce(Message::SelectTheme(PsyonicTheme::StarkHud));
        assert_eq!(state.theme, PsyonicTheme::StarkHud);
        assert!(matches!(fx.first(), Some(UiEffect::SavePref { .. })));

        state.reduce(Message::ToggleQueuePanel);
        assert!(!state.queue_panel_open);

        state.reduce(Message::SelectSection(NavSection::AllAlbums));
        state.reduce(Message::OpenAlbumDetail(AlbumId::new("alb-1")));
        assert_eq!(
            state.section,
            NavSection::AlbumDetail(AlbumId::new("alb-1"))
        );

        state.reduce(Message::NavigateBack);
        assert_eq!(state.section, NavSection::AllAlbums);
        state.reduce(Message::NavigateForward);
        assert_eq!(
            state.section,
            NavSection::AlbumDetail(AlbumId::new("alb-1"))
        );
    }

    #[test]
    fn natural_eof_scrobbles_and_auto_advances_queue() {
        let mut state = AppState::new();
        state.reduce(Message::AlbumTracksLoaded(vec![
            sample_track("t1", "First"),
            sample_track("t2", "Second"),
        ]));
        state.reduce(Message::PlayAlbumTracks);
        state.playback_state = PlaybackState::Playing;

        let effects = state.reduce(Message::PlayerEventReceived(PlayerEvent::StateChanged(
            PlaybackState::Stopped,
        )));
        assert!(effects.contains(&UiEffect::ScrobbleCompleted(TrackId::new("t1"))));
        assert!(effects.iter().any(|fx| matches!(
            fx,
            UiEffect::PlayTrackNow(t) if t.id == TrackId::new("t2")
        )));
    }

    #[test]
    fn branding_prefs_eq_and_lyrics_offset_work() {
        let mut state = AppState::new();
        state.reduce(Message::PrefsLoaded(vec![
            (String::from("ui.theme"), String::from("vision-navy")),
            (String::from("brand.logo_mode"), String::from("monogram")),
            (String::from("brand.app_title"), String::from("MyHiFi")),
            (
                String::from("brand.header_badge_text"),
                String::from("FLAC"),
            ),
        ]));
        assert_eq!(state.theme, PsyonicTheme::VisionNavy);
        assert_eq!(state.brand.logo_mode, BrandLogoMode::Monogram);
        assert_eq!(state.window_title(), "MyHiFi");
        assert_eq!(state.brand.header_badge_text, "FLAC");

        let fx = state.reduce(Message::ApplyEqPreset([6, 4, 0, 2, 5]));
        assert!(state.eq.enabled);
        assert_eq!(state.eq.bands_db, [6, 4, 0, 2, 5]);
        assert!(matches!(
            fx.first(),
            Some(UiEffect::DispatchPlayerCommand(PlayerCommand::SetEq(_)))
        ));

        state.position_ms = 5_000;
        state.reduce(Message::NudgeLyricsOffset(-1_000));
        assert_eq!(state.lyrics_position_ms(), 4_000);
        state.reduce(Message::ResetLyricsOffset);
        assert_eq!(state.lyrics_position_ms(), 5_000);
    }

    #[test]
    fn volume_clamping_repeat_cycle_and_cover_cache_cap() {
        let mut state = AppState::new();
        let fx = state.reduce(Message::VolumeChanged(250));
        assert_eq!(state.volume_percent, 100);
        assert_eq!(
            fx,
            vec![UiEffect::DispatchPlayerCommand(
                PlayerCommand::SetVolumePercent(100)
            )]
        );

        state.reduce(Message::CycleRepeatMode);
        assert_eq!(state.queue.repeat_mode(), RepeatMode::All);
        state.reduce(Message::CycleRepeatMode);
        assert_eq!(state.queue.repeat_mode(), RepeatMode::One);
        state.reduce(Message::CycleRepeatMode);
        assert_eq!(state.queue.repeat_mode(), RepeatMode::Off);

        for idx in 0..=MAX_COVER_TEXTURES {
            state.reduce(Message::CoverArtLoaded {
                id: CoverArtId::new(format!("cov-{idx}")),
                bytes: vec![1, 2, 3, 4],
            });
        }
        assert_eq!(state.cover_art_handles.len(), MAX_COVER_TEXTURES);
        assert!(
            !state
                .cover_art_handles
                .contains_key(&CoverArtId::new("cov-0"))
        );
    }
}
