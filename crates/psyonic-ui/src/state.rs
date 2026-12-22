//! Elm/MVU state, messages, pure reducer, and effect descriptions for `psyonic-ui`.

use std::collections::{HashMap, VecDeque};
use std::fmt;

use iced::widget::image::Handle as ImageHandle;
use psyonic_core::{
    Album, AlbumId, Artist, ArtistId, ConnectionStatus, CoverArtId, PlayQueue, PlaybackState,
    PlayerCommand, PlayerEvent, QueueItem, RepeatMode, SearchResults, ServerProfile, SyncProgress,
    Track, TrackId, clamp_volume_percent,
};

use crate::UiShell;

/// Maximum number of decoded cover art textures retained in UI memory.
pub const MAX_COVER_TEXTURES: usize = 128;

/// Top-level navigation sections in the Psyonic desktop shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavSection {
    #[default]
    Library,
    Search,
    Queue,
    Settings,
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
    SelectArtist(ArtistId),
    SelectAlbum(AlbumId),
    SearchLibrary(String),
    PlayTrackNow(Track),
    DispatchPlayerCommand(PlayerCommand),
    LoadCoverArt(CoverArtId),
}

/// Messages processed by [`AppState::reduce`].
#[derive(Debug, Clone)]
pub enum Message {
    // Navigation
    SelectSection(NavSection),

    // Server setup
    ServerNameChanged(String),
    ServerUrlChanged(String),
    ServerUsernameChanged(String),
    ServerPasswordChanged(String),
    SubmitServerConnect,

    // Library & search
    RefreshLibrary,
    ArtistSelected(ArtistId),
    AlbumSelected(AlbumId),
    SearchQueryChanged(String),

    // Playback & queue
    PlayTrack(TrackId),
    PlayAlbumTracks,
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
    AlbumsLoaded(Vec<Album>),
    AlbumTracksLoaded(Vec<Track>),
    SearchCompleted(SearchResults),
    CoverArtLoaded { id: CoverArtId, bytes: Vec<u8> },
    PlayerEventReceived(PlayerEvent),
    Tick,
    BannerError(Option<String>),
}

/// Root UI state model rendered by [`crate::view::view`].
pub struct AppState {
    pub section: NavSection,
    pub connection: ConnectionStatus,
    pub server_form: ServerForm,
    pub sync_progress: SyncProgress,
    pub artists: Vec<Artist>,
    pub selected_artist: Option<ArtistId>,
    pub albums: Vec<Album>,
    pub selected_album: Option<AlbumId>,
    pub album_tracks: Vec<Track>,
    pub search_query: String,
    pub search_results: SearchResults,
    pub queue: PlayQueue,
    pub playback_state: PlaybackState,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume_percent: u8,
    pub cover_art_handles: HashMap<CoverArtId, ImageHandle>,
    cover_art_order: VecDeque<CoverArtId>,
    pub error_banner: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Creates an initialized empty [`AppState`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            section: NavSection::Library,
            connection: ConnectionStatus::Disconnected,
            server_form: ServerForm::default(),
            sync_progress: SyncProgress::default(),
            artists: Vec::new(),
            selected_artist: None,
            albums: Vec::new(),
            selected_album: None,
            album_tracks: Vec::new(),
            search_query: String::new(),
            search_results: SearchResults::default(),
            queue: PlayQueue::new(),
            playback_state: PlaybackState::Stopped,
            position_ms: 0,
            duration_ms: 0,
            volume_percent: 100,
            cover_art_handles: HashMap::new(),
            cover_art_order: VecDeque::new(),
            error_banner: None,
        }
    }

    /// Pure deterministic reducer mapping a [`Message`] into state updates and [`UiEffect`]s.
    #[allow(clippy::too_many_lines)]
    pub fn reduce(&mut self, msg: Message) -> Vec<UiEffect> {
        let mut effects = Vec::new();
        match msg {
            Message::SelectSection(section) => {
                self.section = section;
            }
            Message::ServerNameChanged(val) => {
                self.server_form.name = val;
            }
            Message::ServerUrlChanged(val) => {
                self.server_form.base_url = val;
            }
            Message::ServerUsernameChanged(val) => {
                self.server_form.username = val;
            }
            Message::ServerPasswordChanged(val) => {
                self.server_form.password = val;
            }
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
                effects.push(UiEffect::TriggerSync);
            }
            Message::ArtistSelected(id) => {
                self.selected_artist = Some(id.clone());
                self.selected_album = None;
                self.album_tracks.clear();
                effects.push(UiEffect::SelectArtist(id));
            }
            Message::AlbumSelected(id) => {
                self.selected_album = Some(id.clone());
                effects.push(UiEffect::SelectAlbum(id));
            }
            Message::SearchQueryChanged(query) => {
                self.search_query.clone_from(&query);
                effects.push(UiEffect::SearchLibrary(query));
            }
            Message::PlayTrack(track_id) => {
                if let Some(track) = self.find_track(&track_id).cloned() {
                    let item = QueueItem::from_track(&track);
                    self.queue.replace(vec![item], Some(0));
                    self.duration_ms = track.duration_ms;
                    self.position_ms = 0;
                    effects.push(UiEffect::PlayTrackNow(track));
                }
            }
            Message::PlayAlbumTracks => {
                if !self.album_tracks.is_empty() {
                    let first = self.album_tracks[0].clone();
                    let items: Vec<QueueItem> = self
                        .album_tracks
                        .iter()
                        .map(QueueItem::from_track)
                        .collect();
                    self.queue.replace(items, Some(0));
                    self.duration_ms = first.duration_ms;
                    self.position_ms = 0;
                    effects.push(UiEffect::PlayTrackNow(first));
                }
            }
            Message::EnqueueTrack(track_id) => {
                if let Some(track) = self.find_track(&track_id) {
                    self.queue.enqueue(QueueItem::from_track(track));
                }
            }
            Message::PlayNextTrack(track_id) => {
                if let Some(track) = self.find_track(&track_id) {
                    self.queue.insert_next(QueueItem::from_track(track));
                }
            }
            Message::RemoveQueueItem(idx) => {
                self.queue.remove(idx);
            }
            Message::SelectQueueItem(idx) => {
                if let Some(item) = self.queue.select(idx) {
                    let tid = item.track_id.clone();
                    if let Some(track) = self.find_track(&tid).cloned() {
                        self.duration_ms = track.duration_ms;
                        self.position_ms = 0;
                        effects.push(UiEffect::PlayTrackNow(track));
                    }
                }
            }
            Message::ClearQueue => {
                self.queue.clear();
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
                self.position_ms = 0;
                effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::Stop));
            }
            Message::NextTrack => {
                if let Some(item) = self.queue.next() {
                    let tid = item.track_id.clone();
                    if let Some(track) = self.find_track(&tid).cloned() {
                        self.duration_ms = track.duration_ms;
                        self.position_ms = 0;
                        effects.push(UiEffect::PlayTrackNow(track));
                    }
                } else {
                    effects.push(UiEffect::DispatchPlayerCommand(PlayerCommand::Stop));
                }
            }
            Message::PreviousTrack => {
                if let Some(item) = self.queue.previous() {
                    let tid = item.track_id.clone();
                    if let Some(track) = self.find_track(&tid).cloned() {
                        self.duration_ms = track.duration_ms;
                        self.position_ms = 0;
                        effects.push(UiEffect::PlayTrackNow(track));
                    }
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
            Message::AlbumsLoaded(albums) => {
                for album in albums.iter().take(40) {
                    if let Some(ref cid) = album.cover_art_id
                        && !self.cover_art_handles.contains_key(cid)
                    {
                        effects.push(UiEffect::LoadCoverArt(cid.clone()));
                    }
                }
                self.albums = albums;
            }
            Message::AlbumTracksLoaded(tracks) => {
                self.album_tracks = tracks;
            }
            Message::SearchCompleted(results) => {
                self.search_results = results;
            }
            Message::CoverArtLoaded { id, bytes } => {
                self.insert_cover_art(id, ImageHandle::from_bytes(bytes));
            }
            Message::PlayerEventReceived(event) => self.apply_player_event(event),
            Message::Tick => {}
            Message::BannerError(err) => {
                self.error_banner = err;
            }
        }
        effects
    }

    fn apply_player_event(&mut self, event: PlayerEvent) {
        match event {
            PlayerEvent::StateChanged(state) => {
                self.playback_state = state;
            }
            PlayerEvent::TrackChanged(None) => {
                self.position_ms = 0;
            }
            PlayerEvent::TrackChanged(Some(_)) | PlayerEvent::QueueChanged => {}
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

    fn find_track(&self, id: &TrackId) -> Option<&Track> {
        self.album_tracks
            .iter()
            .find(|t| &t.id == id)
            .or_else(|| self.search_results.tracks.iter().find(|t| &t.id == id))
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
    fn volume_clamping_repeat_cycle_and_queue_operations() {
        let mut state = AppState::new();
        state.album_tracks = vec![sample_track("t1", "One"), sample_track("t2", "Two")];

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

        let play_fx = state.reduce(Message::PlayAlbumTracks);
        assert_eq!(state.queue.len(), 2);
        assert!(matches!(play_fx.first(), Some(UiEffect::PlayTrackNow(_))));

        state.reduce(Message::RemoveQueueItem(0));
        assert_eq!(state.queue.len(), 1);
        state.reduce(Message::ClearQueue);
        assert!(state.queue.is_empty());
    }

    #[test]
    fn cover_art_cache_is_bounded_to_max_textures() {
        let mut state = AppState::new();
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
        assert!(
            state
                .cover_art_handles
                .contains_key(&CoverArtId::new(format!("cov-{MAX_COVER_TEXTURES}")))
        );
    }
}
