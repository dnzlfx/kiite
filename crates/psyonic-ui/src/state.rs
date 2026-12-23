//! Elm/MVU state, messages, pure reducer, sorting/filtering, and effect descriptions for
//! `psyonic-ui`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;

use iced::widget::image::Handle as ImageHandle;
use iced::widget::text_editor;
use psyonic_core::{
    Album, AlbumId, Artist, ArtistId, ConnectionStatus, CoverArtId, EqSettings, PlayQueue,
    PlaybackState, PlayerCommand, PlayerEvent, Playlist, PlaylistId, QueueItem, RepeatMode,
    SearchResults, ServerId, ServerProfile, SyncPhase, SyncProgress, Track, TrackId, TrackLyrics,
    clamp_band_db, clamp_volume_percent,
};

use crate::UiShell;
use crate::theme::PsyonicTheme;

/// Maximum number of decoded cover art textures retained in UI memory.
pub const MAX_COVER_TEXTURES: usize = 512;

/// Sort direction used across track and playlist-song tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDir {
    #[default]
    Asc,
    Desc,
}

impl SortDir {
    /// Flips ascending ↔ descending.
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }

    /// Short label for buttons.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Asc => "Asc",
            Self::Desc => "Desc",
        }
    }
}

/// Ordering modes for the Playlists grid (matching `Psysonic`'s `playlistListSort.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaylistListSort {
    #[default]
    Name,
    CreatedNewest,
    CreatedOldest,
    MostTracks,
    LongestDuration,
}

impl PlaylistListSort {
    #[must_use]
    pub const fn all() -> [Self; 5] {
        [
            Self::Name,
            Self::CreatedNewest,
            Self::CreatedOldest,
            Self::MostTracks,
            Self::LongestDuration,
        ]
    }

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::CreatedNewest => "created-newest",
            Self::CreatedOldest => "created-oldest",
            Self::MostTracks => "most-tracks",
            Self::LongestDuration => "duration",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "name" => Some(Self::Name),
            "created-newest" => Some(Self::CreatedNewest),
            "created-oldest" => Some(Self::CreatedOldest),
            "most-tracks" => Some(Self::MostTracks),
            "duration" => Some(Self::LongestDuration),
            _ => None,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::CreatedNewest => "Newest",
            Self::CreatedOldest => "Oldest",
            Self::MostTracks => "Most Tracks",
            Self::LongestDuration => "Duration",
        }
    }
}

/// Ownership/visibility filter for the Playlists grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaylistOwnershipFilter {
    #[default]
    All,
    Mine,
    Public,
    Private,
}

impl PlaylistOwnershipFilter {
    #[must_use]
    pub const fn all() -> [Self; 4] {
        [Self::All, Self::Mine, Self::Public, Self::Private]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Mine => "Mine",
            Self::Public => "Public",
            Self::Private => "Private",
        }
    }
}

/// Sort keys for songs inside a playlist (matching `playlistDisplayedSongs.ts`).
///
/// `Position` + `Desc` = Newest → Oldest (reverse playlist order); `Position` + `Asc` = Oldest →
/// Newest (load order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaylistTrackSort {
    #[default]
    Position,
    Title,
    Artist,
    Album,
    Duration,
    Favorites,
    Bitrate,
}

impl PlaylistTrackSort {
    #[must_use]
    pub const fn all() -> [Self; 7] {
        [
            Self::Position,
            Self::Title,
            Self::Artist,
            Self::Album,
            Self::Duration,
            Self::Favorites,
            Self::Bitrate,
        ]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Position => "Added",
            Self::Title => "Title",
            Self::Artist => "Artist",
            Self::Album => "Album",
            Self::Duration => "Duration",
            Self::Favorites => "Favorites",
            Self::Bitrate => "Bitrate",
        }
    }
}

/// Ordering modes for album grids (`All Albums`, `New Releases`, `Most Played`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlbumSort {
    #[default]
    Title,
    Artist,
    YearNewest,
    YearOldest,
    MostTracks,
    Duration,
}

impl AlbumSort {
    #[must_use]
    pub const fn all() -> [Self; 6] {
        [
            Self::Title,
            Self::Artist,
            Self::YearNewest,
            Self::YearOldest,
            Self::MostTracks,
            Self::Duration,
        ]
    }

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::YearNewest => "year-newest",
            Self::YearOldest => "year-oldest",
            Self::MostTracks => "most-tracks",
            Self::Duration => "duration",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "title" => Some(Self::Title),
            "artist" => Some(Self::Artist),
            "year-newest" => Some(Self::YearNewest),
            "year-oldest" => Some(Self::YearOldest),
            "most-tracks" => Some(Self::MostTracks),
            "duration" => Some(Self::Duration),
            _ => None,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Artist => "Artist",
            Self::YearNewest => "Newest Year",
            Self::YearOldest => "Oldest Year",
            Self::MostTracks => "Most Tracks",
            Self::Duration => "Duration",
        }
    }
}

/// Sort keys for the global `Tracks` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackSort {
    #[default]
    Default,
    Title,
    Artist,
    Album,
    Duration,
    Bitrate,
    Favorites,
}

impl TrackSort {
    #[must_use]
    pub const fn all() -> [Self; 7] {
        [
            Self::Default,
            Self::Title,
            Self::Artist,
            Self::Album,
            Self::Duration,
            Self::Bitrate,
            Self::Favorites,
        ]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Title => "Title",
            Self::Artist => "Artist",
            Self::Album => "Album",
            Self::Duration => "Duration",
            Self::Bitrate => "Bitrate",
            Self::Favorites => "Favorites",
        }
    }
}

/// Ordering modes for the `Artists` directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArtistSort {
    #[default]
    NameAsc,
    NameDesc,
    MostAlbums,
}

impl ArtistSort {
    #[must_use]
    pub const fn all() -> [Self; 3] {
        [Self::NameAsc, Self::NameDesc, Self::MostAlbums]
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NameAsc => "A–Z",
            Self::NameDesc => "Z–A",
            Self::MostAlbums => "Most Albums",
        }
    }
}

/// Display mode for the sidebar brand header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrandLogoMode {
    #[default]
    TextOnly,
    Hidden,
    Monogram,
    IconOnly,
    CustomImage,
}

impl BrandLogoMode {
    #[must_use]
    pub const fn all() -> [Self; 5] {
        [
            Self::TextOnly,
            Self::Hidden,
            Self::Monogram,
            Self::IconOnly,
            Self::CustomImage,
        ]
    }

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::TextOnly => "text-only",
            Self::Hidden => "hidden",
            Self::Monogram => "monogram",
            Self::IconOnly => "icon-only",
            Self::CustomImage => "custom-image",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "wordmark" | "text-only" => Some(Self::TextOnly),
            "monogram" => Some(Self::Monogram),
            "icon-only" => Some(Self::IconOnly),
            "custom-image" => Some(Self::CustomImage),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TextOnly => "Text",
            Self::Hidden => "Hidden",
            Self::Monogram => "Monogram",
            Self::IconOnly => "Icon",
            Self::CustomImage => "Custom",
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
            logo_mode: BrandLogoMode::TextOnly,
            custom_logo_path: String::new(),
            app_title: String::from("Kiite"),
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
    GenreDetail(String),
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
    CreatePlaylistWithTracks {
        name: String,
        track_ids: Vec<TrackId>,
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
    ReorderPlaylistTracks {
        playlist_id: PlaylistId,
        track_ids: Vec<TrackId>,
    },
    ToggleTrackStar {
        track_id: TrackId,
        starred: bool,
    },
    ToggleAlbumStar {
        album_id: AlbumId,
        starred: bool,
    },
    FetchLuckyMix(u32),
    DownloadTrackOffline(Track),
    ClearCoverCache,
    SwitchServer(ServerId),
    DeleteServer(ServerId),
    SavePref {
        key: String,
        value: String,
    },
    LoadCustomLogo(String),
    ScrollLyricsTo(f32),
    CopyToClipboard(String),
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
    OpenGenreDetail(String),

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

    // Random Mix builder
    SetMixCount(usize),
    SetMixGenre(Option<String>),
    MixYearFromChanged(String),
    MixYearToChanged(String),
    ToggleMixFavorites,
    ToggleMixLossless,
    StartConfiguredMix,
    EnqueueConfiguredMix,
    StartLuckyMix,
    PlayGenre(String),

    // Server setup & multi-server
    ServerNameChanged(String),
    ServerUrlChanged(String),
    ServerUsernameChanged(String),
    ServerPasswordChanged(String),
    SubmitServerConnect,
    ServersLoaded(Vec<ServerProfile>),
    SwitchServer(ServerId),
    DeleteServer(ServerId),

    // Library & search
    RefreshLibrary,
    TriggerServerScan,
    SyncStatusMessage(Option<String>),
    ArtistSelected(ArtistId),
    AlbumSelected(AlbumId),
    PlaylistSelected(PlaylistId),
    SearchQueryChanged(String),

    // Sorting & filtering controls
    SetPlaylistListSort(PlaylistListSort),
    SetPlaylistOwnershipFilter(PlaylistOwnershipFilter),
    PlaylistListQueryChanged(String),
    SetPlaylistTrackSort(PlaylistTrackSort),
    TogglePlaylistTrackSortDir,
    PlaylistTrackQueryChanged(String),
    SetAlbumSort(AlbumSort),
    AlbumQueryChanged(String),
    ToggleAlbumFavoritesOnly,
    ToggleAlbumLosslessOnly,
    SetTrackSort(TrackSort),
    ToggleTrackSortDir,
    TrackQueryChanged(String),
    ToggleTrackFavoritesOnly,
    ToggleTrackLosslessOnly,
    PlayVisibleTracks,
    ShuffleVisibleTracks,
    SetArtistSort(ArtistSort),
    ArtistQueryChanged(String),
    ToggleArtistFavoritesOnly,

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
    MovePlaylistTrack {
        from: usize,
        to: usize,
    },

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

    // Offline cache & storage
    DownloadTrackOffline(TrackId),
    OfflineTracksLoaded(Vec<TrackId>),
    CacheStatsLoaded {
        cover_bytes: u64,
    },
    ClearCoverCache,

    // Lyrics timing, auto-scroll & copy
    NudgeLyricsOffset(i64),
    ResetLyricsOffset,
    ToggleLyricsAutoScroll,
    ToggleLyricsSelectMode,
    LyricsEditorAction(text_editor::Action),
    CopyAllLyrics,
    CopyLyricText(String),
    HoverLyricLine(usize),
    UnhoverLyricLine(usize),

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
    PlaySortedPlaylistTracks,
    EnqueuePlaylistTracks,
    EnqueueTrack(TrackId),
    PlayNextTrack(TrackId),
    RemoveQueueItem(usize),
    MoveQueueItemUp(usize),
    MoveQueueItemDown(usize),
    ShuffleQueue,
    ToggleSaveQueuePrompt,
    SaveQueueNameChanged(String),
    SaveQueueAsPlaylist,
    SelectQueueItem(usize),
    ClearQueue,
    TogglePlayPause,
    Stop,
    NextTrack,
    PreviousTrack,
    SeekToMs(u64),
    VolumeChanged(u8),
    ToggleMute,
    SetSleepTimerMinutes(Option<u64>),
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
#[allow(clippy::struct_excessive_bools)]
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
    pub servers: Vec<ServerProfile>,
    pub active_server_id: Option<ServerId>,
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
    // Sorting & filtering state
    pub playlist_list_sort: PlaylistListSort,
    pub playlist_ownership_filter: PlaylistOwnershipFilter,
    pub playlist_list_query: String,
    pub playlist_track_sort: PlaylistTrackSort,
    pub playlist_track_sort_dir: SortDir,
    pub playlist_track_query: String,
    pub album_sort: AlbumSort,
    pub album_query: String,
    pub album_favorites_only: bool,
    pub album_lossless_only: bool,
    pub track_sort: TrackSort,
    pub track_sort_dir: SortDir,
    pub track_query: String,
    pub track_favorites_only: bool,
    pub track_lossless_only: bool,
    pub artist_sort: ArtistSort,
    pub artist_query: String,
    pub artist_favorites_only: bool,
    // Random Mix builder
    pub mix_count: usize,
    pub mix_genre: Option<String>,
    pub mix_year_from: String,
    pub mix_year_to: String,
    pub mix_favorites_only: bool,
    pub mix_lossless_only: bool,
    // Queue extras, mute & sleep timer
    pub save_queue_open: bool,
    pub save_queue_name: String,
    pub last_nonzero_volume: u8,
    pub sleep_timer_remaining_secs: Option<u64>,
    tick_counter: u64,
    // Offline & cache
    pub offline_track_ids: HashSet<TrackId>,
    pub cover_cache_bytes: u64,
    // Search & playback
    pub search_query: String,
    pub search_results: SearchResults,
    pub queue: PlayQueue,
    pub playback_state: PlaybackState,
    pub active_track_id: Option<TrackId>,
    pub active_lyrics: Option<TrackLyrics>,
    pub lyrics_offset_ms: i64,
    pub lyrics_auto_scroll: bool,
    last_scrolled_lyric_idx: Option<usize>,
    pub lyrics_select_mode: bool,
    pub hovered_lyric_idx: Option<usize>,
    pub lyrics_editor: text_editor::Content,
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
            servers: Vec::new(),
            active_server_id: None,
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
            playlist_list_sort: PlaylistListSort::default(),
            playlist_ownership_filter: PlaylistOwnershipFilter::default(),
            playlist_list_query: String::new(),
            playlist_track_sort: PlaylistTrackSort::default(),
            playlist_track_sort_dir: SortDir::Asc,
            playlist_track_query: String::new(),
            album_sort: AlbumSort::default(),
            album_query: String::new(),
            album_favorites_only: false,
            album_lossless_only: false,
            track_sort: TrackSort::default(),
            track_sort_dir: SortDir::Asc,
            track_query: String::new(),
            track_favorites_only: false,
            track_lossless_only: false,
            artist_sort: ArtistSort::default(),
            artist_query: String::new(),
            artist_favorites_only: false,
            mix_count: 30,
            mix_genre: None,
            mix_year_from: String::new(),
            mix_year_to: String::new(),
            mix_favorites_only: false,
            mix_lossless_only: false,
            save_queue_open: false,
            save_queue_name: String::new(),
            last_nonzero_volume: 100,
            sleep_timer_remaining_secs: None,
            tick_counter: 0,
            offline_track_ids: HashSet::new(),
            cover_cache_bytes: 0,
            search_query: String::new(),
            search_results: SearchResults::default(),
            queue: PlayQueue::new(),
            playback_state: PlaybackState::Stopped,
            active_track_id: None,
            active_lyrics: None,
            lyrics_offset_ms: 0,
            lyrics_auto_scroll: true,
            last_scrolled_lyric_idx: None,
            lyrics_select_mode: false,
            hovered_lyric_idx: None,
            lyrics_editor: text_editor::Content::new(),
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
            "Kiite"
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

    /// Filtered and sorted playlists matching the current ownership filter, query, and sort.
    #[must_use]
    pub fn filtered_sorted_playlists(&self) -> Vec<&Playlist> {
        let q = self.playlist_list_query.trim().to_ascii_lowercase();
        let current_user = self.server_form.username.trim();
        let mut out: Vec<&Playlist> = self
            .playlists
            .iter()
            .filter(|pl| match self.playlist_ownership_filter {
                PlaylistOwnershipFilter::All => true,
                PlaylistOwnershipFilter::Mine => pl
                    .owner
                    .as_deref()
                    .is_some_and(|o| o.eq_ignore_ascii_case(current_user)),
                PlaylistOwnershipFilter::Public => pl.public,
                PlaylistOwnershipFilter::Private => !pl.public,
            })
            .filter(|pl| q.is_empty() || pl.name.to_ascii_lowercase().contains(&q))
            .collect();

        out.sort_by(|a, b| {
            let cmp = match self.playlist_list_sort {
                PlaylistListSort::Name => a
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase()),
                PlaylistListSort::CreatedNewest => {
                    let ak = a.created.as_deref().unwrap_or("");
                    let bk = b.created.as_deref().unwrap_or("");
                    bk.cmp(ak)
                }
                PlaylistListSort::CreatedOldest => {
                    let ak = a.created.as_deref().unwrap_or("9999");
                    let bk = b.created.as_deref().unwrap_or("9999");
                    ak.cmp(bk)
                }
                PlaylistListSort::MostTracks => b.track_count.cmp(&a.track_count),
                PlaylistListSort::LongestDuration => b.duration_ms.cmp(&a.duration_ms),
            };
            cmp.then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        });
        out
    }

    /// Filtered and sorted songs for the selected playlist, preserving original 0-based index.
    #[must_use]
    pub fn filtered_sorted_playlist_tracks(&self) -> Vec<(usize, &Track)> {
        let q = self.playlist_track_query.trim().to_ascii_lowercase();
        let mut rows: Vec<(usize, &Track)> = self
            .playlist_tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                q.is_empty()
                    || t.title.to_ascii_lowercase().contains(&q)
                    || t.artist_name.to_ascii_lowercase().contains(&q)
                    || t.album_title
                        .as_deref()
                        .is_some_and(|a| a.to_ascii_lowercase().contains(&q))
            })
            .collect();

        if self.playlist_track_sort == PlaylistTrackSort::Position {
            if self.playlist_track_sort_dir == SortDir::Desc {
                rows.reverse();
            }
            return rows;
        }

        let dir = self.playlist_track_sort_dir;
        rows.sort_by(|(_, a), (_, b)| {
            let ord = match self.playlist_track_sort {
                PlaylistTrackSort::Position => std::cmp::Ordering::Equal,
                PlaylistTrackSort::Title => a
                    .title
                    .to_ascii_lowercase()
                    .cmp(&b.title.to_ascii_lowercase()),
                PlaylistTrackSort::Artist => a
                    .artist_name
                    .to_ascii_lowercase()
                    .cmp(&b.artist_name.to_ascii_lowercase()),
                PlaylistTrackSort::Album => a
                    .album_title
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .cmp(&b.album_title.as_deref().unwrap_or("").to_ascii_lowercase()),
                PlaylistTrackSort::Duration => a.duration_ms.cmp(&b.duration_ms),
                PlaylistTrackSort::Favorites => a.starred.cmp(&b.starred),
                PlaylistTrackSort::Bitrate => a.bit_rate_kbps.cmp(&b.bit_rate_kbps),
            };
            if dir == SortDir::Desc {
                ord.reverse()
            } else {
                ord
            }
        });
        rows
    }

    /// Filtered and sorted albums from `source`.
    #[must_use]
    pub fn filtered_sorted_albums<'a>(&self, source: &'a [Album]) -> Vec<&'a Album> {
        let q = self.album_query.trim().to_ascii_lowercase();
        let lossless_album_ids: HashSet<&AlbumId> = if self.album_lossless_only {
            self.all_tracks
                .iter()
                .filter(|t| t.is_lossless())
                .filter_map(|t| t.album_id.as_ref())
                .collect()
        } else {
            HashSet::new()
        };

        let mut out: Vec<&'a Album> = source
            .iter()
            .filter(|a| !self.album_favorites_only || a.starred)
            .filter(|a| !self.album_lossless_only || lossless_album_ids.contains(&a.id))
            .filter(|a| {
                q.is_empty()
                    || a.title.to_ascii_lowercase().contains(&q)
                    || a.artist_name.to_ascii_lowercase().contains(&q)
                    || a.genre
                        .as_deref()
                        .is_some_and(|g| g.to_ascii_lowercase().contains(&q))
            })
            .collect();

        out.sort_by(|a, b| {
            let cmp = match self.album_sort {
                AlbumSort::Title => a
                    .title
                    .to_ascii_lowercase()
                    .cmp(&b.title.to_ascii_lowercase()),
                AlbumSort::Artist => a
                    .artist_name
                    .to_ascii_lowercase()
                    .cmp(&b.artist_name.to_ascii_lowercase()),
                AlbumSort::YearNewest => b.year.unwrap_or(0).cmp(&a.year.unwrap_or(0)),
                AlbumSort::YearOldest => {
                    a.year.unwrap_or(u16::MAX).cmp(&b.year.unwrap_or(u16::MAX))
                }
                AlbumSort::MostTracks => {
                    b.track_count.unwrap_or(0).cmp(&a.track_count.unwrap_or(0))
                }
                AlbumSort::Duration => b.duration_ms.unwrap_or(0).cmp(&a.duration_ms.unwrap_or(0)),
            };
            cmp.then_with(|| {
                a.title
                    .to_ascii_lowercase()
                    .cmp(&b.title.to_ascii_lowercase())
            })
        });
        out
    }

    /// Filtered and sorted tracks from `self.all_tracks`.
    #[must_use]
    pub fn filtered_sorted_tracks(&self) -> Vec<&Track> {
        let q = self.track_query.trim().to_ascii_lowercase();
        let mut out: Vec<&Track> = self
            .all_tracks
            .iter()
            .filter(|t| !self.track_favorites_only || t.starred)
            .filter(|t| !self.track_lossless_only || t.is_lossless())
            .filter(|t| {
                q.is_empty()
                    || t.title.to_ascii_lowercase().contains(&q)
                    || t.artist_name.to_ascii_lowercase().contains(&q)
                    || t.album_title
                        .as_deref()
                        .is_some_and(|a| a.to_ascii_lowercase().contains(&q))
            })
            .collect();

        if self.track_sort == TrackSort::Default {
            if self.track_sort_dir == SortDir::Desc {
                out.reverse();
            }
            return out;
        }

        let dir = self.track_sort_dir;
        out.sort_by(|a, b| {
            let ord = match self.track_sort {
                TrackSort::Default => std::cmp::Ordering::Equal,
                TrackSort::Title => a
                    .title
                    .to_ascii_lowercase()
                    .cmp(&b.title.to_ascii_lowercase()),
                TrackSort::Artist => a
                    .artist_name
                    .to_ascii_lowercase()
                    .cmp(&b.artist_name.to_ascii_lowercase()),
                TrackSort::Album => a
                    .album_title
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .cmp(&b.album_title.as_deref().unwrap_or("").to_ascii_lowercase()),
                TrackSort::Duration => a.duration_ms.cmp(&b.duration_ms),
                TrackSort::Bitrate => a.bit_rate_kbps.cmp(&b.bit_rate_kbps),
                TrackSort::Favorites => a.starred.cmp(&b.starred),
            };
            if dir == SortDir::Desc {
                ord.reverse()
            } else {
                ord
            }
        });
        out
    }

    /// Filtered and sorted artists from `self.artists`.
    #[must_use]
    pub fn filtered_sorted_artists(&self) -> Vec<&Artist> {
        let q = self.artist_query.trim().to_ascii_lowercase();
        let mut out: Vec<&Artist> = self
            .artists
            .iter()
            .filter(|a| !self.artist_favorites_only || a.starred)
            .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
            .collect();

        out.sort_by(|a, b| match self.artist_sort {
            ArtistSort::NameAsc => a
                .name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase()),
            ArtistSort::NameDesc => b
                .name
                .to_ascii_lowercase()
                .cmp(&a.name.to_ascii_lowercase()),
            ArtistSort::MostAlbums => b
                .album_count
                .unwrap_or(0)
                .cmp(&a.album_count.unwrap_or(0))
                .then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                }),
        });
        out
    }

    /// Distinct genres derived from cached albums, sorted alphabetically.
    #[must_use]
    pub fn available_genres(&self) -> Vec<String> {
        let mut genres: Vec<String> = self
            .all_albums
            .iter()
            .filter_map(|a| a.genre.clone())
            .filter(|g| !g.trim().is_empty())
            .collect();
        genres.sort_by_key(|g| g.to_ascii_lowercase());
        genres.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        genres
    }

    /// Builds a filtered/shuffled track list using the Random Mix builder parameters.
    #[must_use]
    pub fn build_configured_mix(&self) -> Vec<Track> {
        let year_from: Option<u16> = self.mix_year_from.trim().parse().ok();
        let year_to: Option<u16> = self.mix_year_to.trim().parse().ok();
        let album_map: HashMap<&AlbumId, &Album> =
            self.all_albums.iter().map(|a| (&a.id, a)).collect();

        let mut pool: Vec<Track> = self
            .all_tracks
            .iter()
            .filter(|t| !self.mix_favorites_only || t.starred)
            .filter(|t| !self.mix_lossless_only || t.is_lossless())
            .filter(|t| {
                let Some(ref wanted_genre) = self.mix_genre else {
                    return true;
                };
                t.album_id
                    .as_ref()
                    .and_then(|aid| album_map.get(aid))
                    .and_then(|a| a.genre.as_deref())
                    .is_some_and(|g| g.eq_ignore_ascii_case(wanted_genre))
            })
            .filter(|t| {
                if year_from.is_none() && year_to.is_none() {
                    return true;
                }
                let Some(year) = t
                    .album_id
                    .as_ref()
                    .and_then(|aid| album_map.get(aid))
                    .and_then(|a| a.year)
                else {
                    return false;
                };
                year_from.is_none_or(|min| year >= min) && year_to.is_none_or(|max| year <= max)
            })
            .cloned()
            .collect();

        // Deterministic xorshift64 shuffle seeded by tick_counter + track count.
        let mut seed = self
            .tick_counter
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(u64::try_from(pool.len()).unwrap_or(1));
        if seed == 0 {
            seed = 0x517C_C1B7_2722_0A95;
        }
        for i in (1..pool.len()).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let span = u64::try_from(i + 1).unwrap_or(1);
            let j = usize::try_from(seed % span).unwrap_or(0);
            pool.swap(i, j);
        }

        pool.truncate(self.mix_count.max(1));
        pool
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
            Message::ToggleQueuePanel => self.queue_panel_open = !self.queue_panel_open,
            Message::SelectQueueTab(tab) => self.queue_tab = tab,
            Message::ToggleFullscreen => self.fullscreen_open = !self.fullscreen_open,
            Message::CloseOverlays => {
                self.fullscreen_open = false;
                self.add_to_playlist_track = None;
                self.confirm_delete_playlist = None;
                self.save_queue_open = false;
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
            Message::OpenGenreDetail(genre) => {
                self.navigate_to(NavSection::GenreDetail(genre));
            }
            Message::SelectLogoMode(mode) => {
                self.brand.logo_mode = mode;
                effects.push(save_pref("brand.logo_mode", mode.id()));
            }
            Message::CustomLogoPathChanged(path) => self.brand.custom_logo_path = path,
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
            Message::PrefsLoaded(prefs) => self.apply_prefs(prefs, &mut effects),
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
            Message::SetMixCount(n) => self.mix_count = n.clamp(1, 250),
            Message::SetMixGenre(g) => self.mix_genre = g,
            Message::MixYearFromChanged(v) => self.mix_year_from = v,
            Message::MixYearToChanged(v) => self.mix_year_to = v,
            Message::ToggleMixFavorites => self.mix_favorites_only = !self.mix_favorites_only,
            Message::ToggleMixLossless => self.mix_lossless_only = !self.mix_lossless_only,
            Message::StartConfiguredMix => {
                let tracks = self.build_configured_mix();
                if !tracks.is_empty() {
                    self.start_queue_with(&tracks, &mut effects);
                }
            }
            Message::EnqueueConfiguredMix => {
                let tracks = self.build_configured_mix();
                for track in tracks {
                    self.queue.enqueue(QueueItem::from_track(&track));
                    self.track_cache.insert(track.id.clone(), track);
                }
            }
            Message::StartLuckyMix => {
                let count = u32::try_from(self.mix_count.clamp(1, 250)).unwrap_or(30);
                effects.push(UiEffect::FetchLuckyMix(count));
            }
            Message::PlayGenre(genre) => {
                let album_ids: HashSet<&AlbumId> = self
                    .all_albums
                    .iter()
                    .filter(|a| {
                        a.genre
                            .as_deref()
                            .is_some_and(|g| g.eq_ignore_ascii_case(&genre))
                    })
                    .map(|a| &a.id)
                    .collect();
                let tracks: Vec<Track> = self
                    .all_tracks
                    .iter()
                    .filter(|t| t.album_id.as_ref().is_some_and(|id| album_ids.contains(id)))
                    .cloned()
                    .collect();
                if !tracks.is_empty() {
                    self.start_queue_with(&tracks, &mut effects);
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
            Message::ServersLoaded(servers) => self.servers = servers,
            Message::SwitchServer(sid) => {
                self.connection = ConnectionStatus::Connecting;
                self.error_banner = None;
                effects.push(UiEffect::SwitchServer(sid));
            }
            Message::DeleteServer(sid) => {
                effects.push(UiEffect::DeleteServer(sid));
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
            Message::SyncStatusMessage(msg) => self.sync_status_message = msg,
            Message::PlaylistSelected(id) => {
                if let Some(pl) = self.playlists.iter().find(|p| p.id == id) {
                    self.rename_playlist_draft.clone_from(&pl.name);
                }
                self.confirm_delete_playlist = None;
                self.selected_playlist = Some(id.clone());
                effects.push(UiEffect::SelectPlaylist(id));
            }
            Message::SetPlaylistListSort(sort) => {
                self.playlist_list_sort = sort;
                effects.push(save_pref("ui.playlist_list_sort", sort.id()));
            }
            Message::SetPlaylistOwnershipFilter(filter) => {
                self.playlist_ownership_filter = filter;
            }
            Message::PlaylistListQueryChanged(q) => self.playlist_list_query = q,
            Message::SetPlaylistTrackSort(sort) => {
                if self.playlist_track_sort == sort {
                    self.playlist_track_sort_dir = self.playlist_track_sort_dir.toggle();
                } else {
                    self.playlist_track_sort = sort;
                    self.playlist_track_sort_dir = match sort {
                        PlaylistTrackSort::Duration
                        | PlaylistTrackSort::Favorites
                        | PlaylistTrackSort::Bitrate => SortDir::Desc,
                        _ => SortDir::Asc,
                    };
                }
            }
            Message::TogglePlaylistTrackSortDir => {
                self.playlist_track_sort_dir = self.playlist_track_sort_dir.toggle();
            }
            Message::PlaylistTrackQueryChanged(q) => self.playlist_track_query = q,
            Message::SetAlbumSort(sort) => {
                self.album_sort = sort;
                effects.push(save_pref("ui.album_sort", sort.id()));
                self.queue_visible_album_covers(&mut effects);
            }
            Message::AlbumQueryChanged(q) => {
                self.album_query = q;
                self.queue_visible_album_covers(&mut effects);
            }
            Message::ToggleAlbumFavoritesOnly => {
                self.album_favorites_only = !self.album_favorites_only;
                self.queue_visible_album_covers(&mut effects);
            }
            Message::ToggleAlbumLosslessOnly => {
                self.album_lossless_only = !self.album_lossless_only;
                self.queue_visible_album_covers(&mut effects);
            }
            Message::SetTrackSort(sort) => {
                if self.track_sort == sort {
                    self.track_sort_dir = self.track_sort_dir.toggle();
                } else {
                    self.track_sort = sort;
                    self.track_sort_dir = match sort {
                        TrackSort::Duration | TrackSort::Bitrate | TrackSort::Favorites => {
                            SortDir::Desc
                        }
                        _ => SortDir::Asc,
                    };
                }
                self.queue_visible_track_covers(&mut effects);
            }
            Message::ToggleTrackSortDir => {
                self.track_sort_dir = self.track_sort_dir.toggle();
                self.queue_visible_track_covers(&mut effects);
            }
            Message::TrackQueryChanged(q) => {
                self.track_query = q;
                self.queue_visible_track_covers(&mut effects);
            }
            Message::ToggleTrackFavoritesOnly => {
                self.track_favorites_only = !self.track_favorites_only;
            }
            Message::ToggleTrackLosslessOnly => {
                self.track_lossless_only = !self.track_lossless_only;
            }
            Message::PlayVisibleTracks => {
                let tracks: Vec<Track> =
                    self.filtered_sorted_tracks().into_iter().cloned().collect();
                if !tracks.is_empty() {
                    self.start_queue_with(&tracks, &mut effects);
                }
            }
            Message::ShuffleVisibleTracks => {
                let mut tracks: Vec<Track> =
                    self.filtered_sorted_tracks().into_iter().cloned().collect();
                if !tracks.is_empty() {
                    let mut seed = self
                        .tick_counter
                        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                        .wrapping_add(u64::try_from(tracks.len()).unwrap_or(1));
                    if seed == 0 {
                        seed = 0xDEAD_BEEF_CAFE_BABE;
                    }
                    for i in (1..tracks.len()).rev() {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        let span = u64::try_from(i + 1).unwrap_or(1);
                        let j = usize::try_from(seed % span).unwrap_or(0);
                        tracks.swap(i, j);
                    }
                    self.start_queue_with(&tracks, &mut effects);
                }
            }
            Message::SetArtistSort(sort) => self.artist_sort = sort,
            Message::ArtistQueryChanged(q) => self.artist_query = q,
            Message::ToggleArtistFavoritesOnly => {
                self.artist_favorites_only = !self.artist_favorites_only;
            }
            Message::NewPlaylistNameChanged(val) => self.new_playlist_name = val,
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
            Message::RenamePlaylistDraftChanged(val) => self.rename_playlist_draft = val,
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
            Message::RequestDeletePlaylist(pid) => self.confirm_delete_playlist = pid,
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
            Message::OpenAddToPlaylist(tid) => self.add_to_playlist_track = Some(tid),
            Message::CloseAddToPlaylist => self.add_to_playlist_track = None,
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
            Message::MovePlaylistTrack { from, to } => {
                if let Some(ref pid) = self.selected_playlist
                    && from < self.playlist_tracks.len()
                    && to < self.playlist_tracks.len()
                    && from != to
                {
                    let track = self.playlist_tracks.remove(from);
                    self.playlist_tracks.insert(to, track);
                    let track_ids: Vec<TrackId> =
                        self.playlist_tracks.iter().map(|t| t.id.clone()).collect();
                    effects.push(UiEffect::ReorderPlaylistTracks {
                        playlist_id: pid.clone(),
                        track_ids,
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
            Message::DownloadTrackOffline(tid) => {
                if let Some(track) = self.find_track(&tid).cloned() {
                    effects.push(UiEffect::DownloadTrackOffline(track));
                }
            }
            Message::OfflineTracksLoaded(ids) => {
                self.offline_track_ids = ids.into_iter().collect();
            }
            Message::CacheStatsLoaded { cover_bytes } => {
                self.cover_cache_bytes = cover_bytes;
            }
            Message::ClearCoverCache => {
                self.cover_art_handles.clear();
                self.cover_art_order.clear();
                effects.push(UiEffect::ClearCoverCache);
            }
            Message::NudgeLyricsOffset(delta_ms) => {
                self.lyrics_offset_ms = self.lyrics_offset_ms.saturating_add(delta_ms);
                self.last_scrolled_lyric_idx = None;
                self.maybe_scroll_lyrics(&mut effects);
            }
            Message::ResetLyricsOffset => {
                self.lyrics_offset_ms = 0;
                self.last_scrolled_lyric_idx = None;
                self.maybe_scroll_lyrics(&mut effects);
            }
            Message::ToggleLyricsAutoScroll => {
                self.lyrics_auto_scroll = !self.lyrics_auto_scroll;
                if self.lyrics_auto_scroll {
                    self.last_scrolled_lyric_idx = None;
                    self.maybe_scroll_lyrics(&mut effects);
                }
            }
            Message::ToggleLyricsSelectMode => {
                self.lyrics_select_mode = !self.lyrics_select_mode;
                self.hovered_lyric_idx = None;
            }
            Message::LyricsEditorAction(action) => {
                if !action.is_edit() {
                    self.lyrics_editor.perform(action);
                }
            }
            Message::CopyAllLyrics => {
                let text = self.full_lyrics_text();
                if !text.is_empty() {
                    effects.push(UiEffect::CopyToClipboard(text));
                }
            }
            Message::CopyLyricText(text) => {
                if !text.is_empty() {
                    effects.push(UiEffect::CopyToClipboard(text));
                }
            }
            Message::HoverLyricLine(idx) => {
                self.hovered_lyric_idx = Some(idx);
            }
            Message::UnhoverLyricLine(idx) => {
                if self.hovered_lyric_idx == Some(idx) {
                    self.hovered_lyric_idx = None;
                }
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
            Message::PlaySortedPlaylistTracks => {
                let tracks: Vec<Track> = self
                    .filtered_sorted_playlist_tracks()
                    .into_iter()
                    .map(|(_, t)| t.clone())
                    .collect();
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
            Message::MoveQueueItemUp(idx) => {
                if idx > 0 {
                    self.queue.move_item(idx, idx - 1);
                }
            }
            Message::MoveQueueItemDown(idx) => {
                if idx + 1 < self.queue.len() {
                    self.queue.move_item(idx, idx + 1);
                }
            }
            Message::ShuffleQueue => {
                let seed = self
                    .tick_counter
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    .wrapping_add(self.position_ms);
                self.queue.shuffle_upcoming(seed);
            }
            Message::ToggleSaveQueuePrompt => self.save_queue_open = !self.save_queue_open,
            Message::SaveQueueNameChanged(val) => self.save_queue_name = val,
            Message::SaveQueueAsPlaylist => {
                let name = self.save_queue_name.trim().to_owned();
                let track_ids: Vec<TrackId> = self
                    .queue
                    .items()
                    .iter()
                    .map(|i| i.track_id.clone())
                    .collect();
                if !name.is_empty() && !track_ids.is_empty() {
                    self.save_queue_name.clear();
                    self.save_queue_open = false;
                    effects.push(UiEffect::CreatePlaylistWithTracks { name, track_ids });
                }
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
                self.lyrics_editor = text_editor::Content::new();
                self.last_scrolled_lyric_idx = None;
                self.hovered_lyric_idx = None;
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
            Message::NextTrack => self.advance_next(&mut effects),
            Message::PreviousTrack => {
                if let Some(item) = self.queue.previous() {
                    let tid = item.track_id.clone();
                    self.play_cached_track(&tid, &mut effects);
                }
            }
            Message::SeekToMs(ms) => {
                self.position_ms = ms;
                self.last_scrolled_lyric_idx = None;
                self.maybe_scroll_lyrics(&mut effects);
                effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::SeekMs(ms)));
            }
            Message::VolumeChanged(vol) => {
                let clamped = clamp_volume_percent(vol);
                if clamped > 0 {
                    self.last_nonzero_volume = clamped;
                }
                self.volume_percent = clamped;
                effects.push(UiEffect::DispatchPlayerCommand(
                    PlayerCommand::SetVolumePercent(clamped),
                ));
            }
            Message::ToggleMute => {
                let next = if self.volume_percent == 0 {
                    self.last_nonzero_volume.max(20)
                } else {
                    self.last_nonzero_volume = self.volume_percent;
                    0
                };
                self.volume_percent = next;
                effects.push(UiEffect::DispatchPlayerCommand(
                    PlayerCommand::SetVolumePercent(next),
                ));
            }
            Message::SetSleepTimerMinutes(mins) => {
                self.sleep_timer_remaining_secs = mins.map(|m| m.saturating_mul(60));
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
                self.active_server_id = Some(profile.id);
                self.server_form.name = profile.name;
                self.server_form.base_url = profile.base_url;
                self.server_form.username = profile.username;
            }
            Message::ConnectionUpdated(status) => self.connection = status,
            Message::SyncUpdated(progress) => self.sync_progress = progress,
            Message::ArtistsLoaded(artists) => self.artists = artists,
            Message::AllAlbumsLoaded(albums) => {
                let starred_ids = albums
                    .iter()
                    .filter(|a| a.starred)
                    .filter_map(|a| a.cover_art_id.as_ref());
                self.queue_cover_ids(starred_ids, 200, &mut effects);
                self.queue_cover_loads(&albums, 160, &mut effects);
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
                self.queue_cover_ids(
                    tracks.iter().filter_map(|t| t.cover_art_id.as_ref()),
                    120,
                    &mut effects,
                );
                self.cache_tracks(&tracks);
                self.all_tracks = tracks;
            }
            Message::AlbumsLoaded(albums) => {
                self.queue_cover_loads(&albums, 40, &mut effects);
                self.albums = albums;
            }
            Message::AlbumTracksLoaded(tracks) => {
                self.queue_cover_ids(
                    tracks.iter().filter_map(|t| t.cover_art_id.as_ref()),
                    24,
                    &mut effects,
                );
                self.cache_tracks(&tracks);
                self.album_tracks = tracks;
            }
            Message::PlaylistsLoaded(playlists) => {
                self.queue_cover_ids(
                    playlists.iter().filter_map(|pl| pl.cover_art_id.as_ref()),
                    playlists.len(),
                    &mut effects,
                );
                self.playlists = playlists;
            }
            Message::PlaylistTracksLoaded(tracks) => {
                self.queue_cover_ids(
                    tracks.iter().filter_map(|t| t.cover_art_id.as_ref()),
                    120,
                    &mut effects,
                );
                self.cache_tracks(&tracks);
                self.playlist_tracks = tracks;
            }
            Message::SearchCompleted(results) => {
                self.queue_cover_loads(&results.albums, 24, &mut effects);
                self.queue_cover_ids(
                    results
                        .tracks
                        .iter()
                        .filter_map(|t| t.cover_art_id.as_ref()),
                    40,
                    &mut effects,
                );
                self.cache_tracks(&results.tracks);
                self.search_results = results;
            }
            Message::CoverArtLoaded { id, bytes } => {
                self.insert_cover_art(id, ImageHandle::from_bytes(bytes));
            }
            Message::LyricsLoaded { track_id, lyrics } => {
                if self.active_track_id.as_ref() == Some(&track_id) {
                    self.active_lyrics = lyrics;
                    let text = self.full_lyrics_text();
                    self.lyrics_editor = text_editor::Content::with_text(&text);
                    self.last_scrolled_lyric_idx = None;
                    self.hovered_lyric_idx = None;
                    self.maybe_scroll_lyrics(&mut effects);
                }
            }
            Message::PlayerEventReceived(event) => self.apply_player_event(event, &mut effects),
            Message::Tick => {
                self.tick_counter = self.tick_counter.wrapping_add(1);
                // 250ms tick -> every 4 ticks = 1 second.
                if self.tick_counter.is_multiple_of(4)
                    && let Some(rem) = self.sleep_timer_remaining_secs
                {
                    if rem <= 1 {
                        self.sleep_timer_remaining_secs = None;
                        self.user_stopped = true;
                        effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::Stop));
                    } else {
                        self.sleep_timer_remaining_secs = Some(rem - 1);
                    }
                }
            }
            Message::BannerError(err) => self.error_banner = err,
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
                "ui.playlist_list_sort" => {
                    if let Some(s) = PlaylistListSort::from_id(&v) {
                        self.playlist_list_sort = s;
                    }
                }
                "ui.album_sort" => {
                    if let Some(s) = AlbumSort::from_id(&v) {
                        self.album_sort = s;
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
            | NavSection::GenreDetail(_)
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
        match section {
            NavSection::Favorites => {
                self.queue_cover_ids(
                    self.all_albums
                        .iter()
                        .filter(|a| a.starred)
                        .filter_map(|a| a.cover_art_id.as_ref()),
                    200,
                    effects,
                );
                self.queue_cover_ids(
                    self.all_tracks
                        .iter()
                        .filter(|t| t.starred)
                        .filter_map(|t| t.cover_art_id.as_ref()),
                    120,
                    effects,
                );
            }
            NavSection::Playlists => {
                self.queue_cover_ids(
                    self.playlists
                        .iter()
                        .filter_map(|pl| pl.cover_art_id.as_ref()),
                    self.playlists.len(),
                    effects,
                );
                self.queue_cover_ids(
                    self.playlist_tracks
                        .iter()
                        .filter_map(|t| t.cover_art_id.as_ref()),
                    120,
                    effects,
                );
            }
            NavSection::Tracks => self.queue_visible_track_covers(effects),
            NavSection::AllAlbums
            | NavSection::NewReleases
            | NavSection::MostPlayed
            | NavSection::GenreDetail(_) => self.queue_visible_album_covers(effects),
            _ => {}
        }
    }

    fn full_lyrics_text(&self) -> String {
        let Some(ref lyrics) = self.active_lyrics else {
            return String::new();
        };
        if lyrics.synced && !lyrics.lines.is_empty() {
            lyrics
                .lines
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            lyrics.plain_text.clone().unwrap_or_default()
        }
    }

    fn maybe_scroll_lyrics(&mut self, effects: &mut Vec<UiEffect>) {
        if !self.lyrics_auto_scroll || self.lyrics_select_mode {
            return;
        }
        let Some(ref lyrics) = self.active_lyrics else {
            return;
        };
        if !lyrics.synced || lyrics.lines.is_empty() {
            return;
        }
        let active_idx = lyrics.active_line_index(self.lyrics_position_ms());
        if active_idx == self.last_scrolled_lyric_idx {
            return;
        }
        self.last_scrolled_lyric_idx = active_idx;
        if let Some(idx) = active_idx {
            let len = lyrics.lines.len();
            #[allow(clippy::cast_precision_loss)]
            let num = idx.saturating_sub(2) as f32;
            #[allow(clippy::cast_precision_loss)]
            let denom = len.saturating_sub(4).max(1) as f32;
            let y = (num / denom).clamp(0.0, 1.0);
            effects.push(UiEffect::ScrollLyricsTo(y));
        }
    }

    fn start_queue_with(&mut self, tracks: &[Track], effects: &mut Vec<UiEffect>) {
        self.cache_tracks(tracks);
        let first = tracks[0].clone();
        let items: Vec<QueueItem> = tracks.iter().map(QueueItem::from_track).collect();
        self.queue.replace(items, Some(0));
        self.active_track_id = Some(first.id.clone());
        self.active_lyrics = None;
        self.lyrics_editor = text_editor::Content::new();
        self.last_scrolled_lyric_idx = None;
        self.hovered_lyric_idx = None;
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
            self.hovered_lyric_idx = None;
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
            PlayerEvent::TrackChanged(None) => self.position_ms = 0,
            PlayerEvent::TrackChanged(Some(id)) => self.active_track_id = Some(id),
            PlayerEvent::QueueChanged => {}
            PlayerEvent::PositionMs(ms) => {
                self.position_ms = ms;
                self.maybe_scroll_lyrics(effects);
            }
            PlayerEvent::DurationMs(ms) => self.duration_ms = ms,
            PlayerEvent::VolumeChanged(vol) => {
                let clamped = clamp_volume_percent(vol);
                if clamped > 0 {
                    self.last_nonzero_volume = clamped;
                }
                self.volume_percent = clamped;
            }
            PlayerEvent::Error(msg) => self.error_banner = Some(msg),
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
        self.queue_cover_ids(
            albums.iter().filter_map(|a| a.cover_art_id.as_ref()),
            max_count,
            effects,
        );
    }

    fn queue_visible_album_covers(&self, effects: &mut Vec<UiEffect>) {
        let filtered = self.filtered_sorted_albums(&self.all_albums);
        self.queue_cover_ids(
            filtered.into_iter().filter_map(|a| a.cover_art_id.as_ref()),
            160,
            effects,
        );
    }

    fn queue_visible_track_covers(&self, effects: &mut Vec<UiEffect>) {
        let visible = self.filtered_sorted_tracks();
        self.queue_cover_ids(
            visible.into_iter().filter_map(|t| t.cover_art_id.as_ref()),
            120,
            effects,
        );
    }

    fn queue_cover_ids<'a>(
        &self,
        ids: impl Iterator<Item = &'a CoverArtId>,
        max_count: usize,
        effects: &mut Vec<UiEffect>,
    ) {
        let mut seen = HashSet::new();
        let mut queued = 0_usize;
        for cid in ids {
            if queued >= max_count {
                break;
            }
            if !self.cover_art_handles.contains_key(cid) && seen.insert(cid) {
                effects.push(UiEffect::LoadCoverArt(cid.clone()));
                queued += 1;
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

    fn sample_playlist(
        id: &str,
        name: &str,
        created: &str,
        track_count: u32,
        public: bool,
    ) -> Playlist {
        Playlist {
            id: PlaylistId::new(id),
            name: name.to_owned(),
            comment: None,
            owner: Some(String::from("chris")),
            public,
            track_count,
            duration_ms: u64::from(track_count) * 180_000,
            cover_art_id: None,
            created: Some(created.to_owned()),
            changed: None,
        }
    }

    #[test]
    fn playlist_sorting_and_filtering_work() {
        let mut state = AppState::new();
        state.server_form.username = String::from("chris");
        state.playlists = vec![
            sample_playlist("p1", "Zeta", "2024-01-01T00:00:00Z", 10, false),
            sample_playlist("p2", "Alpha", "2026-06-01T00:00:00Z", 5, true),
            sample_playlist("p3", "Mid", "2025-03-01T00:00:00Z", 30, false),
        ];

        state.reduce(Message::SetPlaylistListSort(
            PlaylistListSort::CreatedNewest,
        ));
        let ids: Vec<&str> = state
            .filtered_sorted_playlists()
            .into_iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ids, vec!["p2", "p3", "p1"]);

        state.reduce(Message::SetPlaylistListSort(
            PlaylistListSort::CreatedOldest,
        ));
        let ids: Vec<&str> = state
            .filtered_sorted_playlists()
            .into_iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ids, vec!["p1", "p3", "p2"]);

        state.reduce(Message::SetPlaylistListSort(PlaylistListSort::MostTracks));
        assert_eq!(state.filtered_sorted_playlists()[0].id.as_str(), "p3");

        state.reduce(Message::SetPlaylistOwnershipFilter(
            PlaylistOwnershipFilter::Public,
        ));
        assert_eq!(state.filtered_sorted_playlists().len(), 1);
        assert_eq!(state.filtered_sorted_playlists()[0].id.as_str(), "p2");

        // Song position Desc = Newest -> Oldest
        state.playlist_tracks = vec![sample_track("t1", "Old"), sample_track("t2", "New")];
        state.playlist_track_sort = PlaylistTrackSort::Position;
        state.playlist_track_sort_dir = SortDir::Desc;
        let ordered = state.filtered_sorted_playlist_tracks();
        assert_eq!(ordered[0].1.id.as_str(), "t2");
        assert_eq!(ordered[1].1.id.as_str(), "t1");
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
    fn mute_sleep_timer_and_branding_work() {
        let mut state = AppState::new();
        state.reduce(Message::VolumeChanged(65));
        state.reduce(Message::ToggleMute);
        assert_eq!(state.volume_percent, 0);
        state.reduce(Message::ToggleMute);
        assert_eq!(state.volume_percent, 65);

        state.reduce(Message::SetSleepTimerMinutes(Some(1)));
        assert_eq!(state.sleep_timer_remaining_secs, Some(60));
        for _ in 0..4 {
            state.reduce(Message::Tick);
        }
        assert_eq!(state.sleep_timer_remaining_secs, Some(59));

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
    fn lyric_hover_state_tracks_only_active_line_and_ignores_stale_unhover() {
        let mut state = AppState::new();
        assert_eq!(state.hovered_lyric_idx, None);

        state.reduce(Message::HoverLyricLine(3));
        assert_eq!(state.hovered_lyric_idx, Some(3));

        // Moving directly to line 4 may emit UnhoverLyricLine(3) after HoverLyricLine(4).
        state.reduce(Message::HoverLyricLine(4));
        state.reduce(Message::UnhoverLyricLine(3));
        assert_eq!(state.hovered_lyric_idx, Some(4));

        state.reduce(Message::UnhoverLyricLine(4));
        assert_eq!(state.hovered_lyric_idx, None);

        state.reduce(Message::HoverLyricLine(2));
        state.reduce(Message::ToggleLyricsSelectMode);
        assert_eq!(state.hovered_lyric_idx, None);
    }

    #[test]
    fn default_branding_is_kiite_without_logo() {
        let state = AppState::new();
        assert_eq!(state.brand.app_title, "Kiite");
        assert_eq!(state.brand.logo_mode, BrandLogoMode::TextOnly);
        assert_eq!(state.window_title(), "Kiite");
        assert_eq!(
            BrandLogoMode::from_id("wordmark"),
            Some(BrandLogoMode::TextOnly)
        );
    }
}
