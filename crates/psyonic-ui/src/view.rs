#![allow(
    clippy::large_types_passed_by_value,
    clippy::too_many_lines,
    clippy::elidable_lifetime_names
)]
//! Pure-Rust `iced` view functions matching `Psysonic/psysonic`'s desktop layout and features:
//! customizable branding/logo/header, real-time clickable synced lyrics, full playlist sorting,
//! filtering & CRUD, album/track/artist sorting & lossless/favorites filters, Genre Detail,
//! Random Mix builder, rich Statistics, Queue toolbar (shuffle/reorder/save-as-playlist),
//! Offline downloads, Multi-Server management, Sleep Timer, Mute, 5-band EQ, Fullscreen Player,
//! and 6 built-in themes.

use std::collections::HashMap;

use iced::widget::{
    Column, Id, Row, Space, button, container, image, mouse_area, scrollable, slider, text,
    text_editor, text_input,
};
use iced::{Alignment, ContentFit, Element, Length};
use psyonic_core::{
    Album, ConnectionStatus, CoverArtId, PlaybackState, RepeatMode, SyncPhase, Track,
};

use crate::icons;
use crate::state::{
    AlbumSort, AppState, ArtistSort, BrandLogoMode, Message, NavSection, PlaylistListSort,
    PlaylistOwnershipFilter, PlaylistTrackSort, QueueTab, SortDir, TrackSort,
};
use crate::theme::{
    Palette, PsyonicTheme, album_card_button, album_rail_card_button, app_bg, card_surface,
    cover_placeholder, divider_style, error_banner_surface, ghost_button, hero_surface,
    input_style, login_card_surface, nav_item_button, pill_badge, pill_search_input_style,
    play_circle_button, player_bar_surface, primary_pill_button, queue_panel_surface,
    scrubber_slider_style, secondary_pill_button, sidebar_surface, status_dot_style, swatch_style,
    topbar_surface, track_row_button,
};

/// Upper bound of rendered items per scrollable list to keep layout bounded.
pub const MAX_VISIBLE_ROWS: usize = 500;

/// Scrollable ID used for auto-scrolling lyrics inside the right-hand Queue panel.
pub const QUEUE_LYRICS_SCROLL_ID: &str = "psyonic-queue-lyrics-scroll";

/// Scrollable ID used for auto-scrolling lyrics inside the Fullscreen Player.
pub const FULLSCREEN_LYRICS_SCROLL_ID: &str = "psyonic-fullscreen-lyrics-scroll";

const EQ_LABELS: [&str; 5] = ["60 Hz", "230 Hz", "910 Hz", "3.6 kHz", "14 kHz"];

const EQ_PRESETS: [(&str, [i8; 5]); 6] = [
    ("Flat", [0, 0, 0, 0, 0]),
    ("Bass Boost", [7, 4, 0, 0, 1]),
    ("Vocal", [-2, 1, 5, 4, 1]),
    ("Electronic", [6, 3, -1, 3, 6]),
    ("Acoustic", [3, 1, 0, 2, 4]),
    ("Rock", [5, 2, -1, 3, 5]),
];

/// Formats milliseconds as `m:ss`.
#[must_use]
pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1_000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

fn format_hours_mins(ms: u64) -> String {
    let total_mins = ms / 60_000;
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

const fn is_syncing(phase: &SyncPhase) -> bool {
    matches!(
        phase,
        SyncPhase::FetchingArtists
            | SyncPhase::FetchingAlbums
            | SyncPhase::FetchingTracks
            | SyncPhase::Indexing
    )
}

/// Top-level `iced` view dispatching between Login, Fullscreen Player, and the 4-region shell.
#[must_use]
pub fn view(state: &AppState) -> Element<'_, Message> {
    let p = state.theme.palette();
    if state.should_show_login() {
        return container(login_view(state, p))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| app_bg(p))
            .into();
    }

    if state.fullscreen_open {
        return fullscreen_player_view(state, p);
    }

    let center_content = Column::new()
        .push(topbar(state, p))
        .push(horizontal_divider(p))
        .push(optional_add_to_playlist_bar(state, p))
        .push(optional_error_banner(state, p))
        .push(
            scrollable(
                container(main_content(state, p))
                    .width(Length::Fill)
                    .padding([20, 24]),
            )
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill);

    let mut body = Row::new()
        .push(sidebar(state, p))
        .push(vertical_divider(p))
        .push(center_content)
        .height(Length::Fill)
        .width(Length::Fill);

    if state.queue_panel_open {
        body = body
            .push(vertical_divider(p))
            .push(right_queue_panel(state, p));
    }

    let shell = Column::new()
        .push(body)
        .push(horizontal_divider(p))
        .push(player_bar(state, p))
        .width(Length::Fill)
        .height(Length::Fill);

    container(shell)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| app_bg(p))
        .into()
}

fn horizontal_divider<'a>(p: Palette) -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(move |_| divider_style(p))
        .into()
}

fn vertical_divider<'a>(p: Palette) -> Element<'a, Message> {
    container(Space::new().width(Length::Fixed(1.0)).height(Length::Fill))
        .width(Length::Fixed(1.0))
        .height(Length::Fill)
        .style(move |_| divider_style(p))
        .into()
}

fn cover_art_box<'a>(
    state: &'a AppState,
    cover_id: Option<&CoverArtId>,
    size: f32,
    radius: f32,
    p: Palette,
) -> Element<'a, Message> {
    if let Some(cid) = cover_id
        && let Some(handle) = state.cover_art_handles.get(cid)
    {
        return container(
            image(handle.clone())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .content_fit(ContentFit::Cover),
        )
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| cover_placeholder(p, radius))
        .clip(true)
        .into();
    }
    container(icons::icon(icons::DISC, size * 0.42, p.text_muted))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size))
        .style(move |_| cover_placeholder(p, radius))
        .into()
}

fn format_pill<'a>(label: String, p: Palette) -> Element<'a, Message> {
    container(text(label).size(11).color(p.accent))
        .padding([3, 8])
        .style(move |_| pill_badge(p))
        .into()
}

fn toggle_chip<'a>(
    label: &'static str,
    active: bool,
    on_press: Message,
    p: Palette,
) -> Element<'a, Message> {
    let btn = button(text(label).size(12))
        .on_press(on_press)
        .padding([6, 12]);
    if active {
        btn.style(primary_pill_button(p)).into()
    } else {
        btn.style(secondary_pill_button(p)).into()
    }
}

fn brand_header<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let title = if state.brand.app_title.trim().is_empty() {
        "Psyonic"
    } else {
        state.brand.app_title.trim()
    };

    match state.brand.logo_mode {
        BrandLogoMode::Wordmark => container(icons::logo(128.0, p.accent))
            .padding([4, 10])
            .width(Length::Fill)
            .into(),
        BrandLogoMode::Monogram => {
            let initial = title
                .chars()
                .next()
                .map_or_else(|| String::from("P"), |c| c.to_uppercase().to_string());
            Row::new()
                .spacing(10)
                .padding([4, 10])
                .align_y(Alignment::Center)
                .push(
                    container(text(initial).size(16).color(p.text_on_accent))
                        .width(Length::Fixed(30.0))
                        .height(Length::Fixed(30.0))
                        .center_x(Length::Fixed(30.0))
                        .center_y(Length::Fixed(30.0))
                        .style(move |_| status_dot_style(p.accent)),
                )
                .push(text(title).size(17).color(p.text_primary))
                .into()
        }
        BrandLogoMode::IconOnly => container(icons::icon(icons::DISC, 28.0, p.accent))
            .padding([4, 10])
            .width(Length::Fill)
            .into(),
        BrandLogoMode::TextOnly => container(text(title).size(20).color(p.accent))
            .padding([4, 10])
            .width(Length::Fill)
            .into(),
        BrandLogoMode::CustomImage => {
            if let Some(ref svg_bytes) = state.custom_logo_svg {
                container(icons::custom_svg(svg_bytes.clone(), 132.0, 32.0, None))
                    .padding([4, 10])
                    .width(Length::Fill)
                    .into()
            } else if let Some(ref img) = state.custom_logo_image {
                container(
                    image(img.clone())
                        .height(Length::Fixed(32.0))
                        .content_fit(ContentFit::Contain),
                )
                .padding([4, 10])
                .width(Length::Fill)
                .into()
            } else {
                container(icons::logo(128.0, p.accent))
                    .padding([4, 10])
                    .width(Length::Fill)
                    .into()
            }
        }
        BrandLogoMode::Hidden => Space::new().height(Length::Fixed(4.0)).into(),
    }
}

fn login_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut card = Column::new()
        .spacing(14)
        .padding(34)
        .width(Length::Fixed(420.0))
        .push(
            container(brand_header(state, p))
                .width(Length::Fill)
                .center_x(Length::Fill),
        )
        .push(
            container(
                text("Connect to your Navidrome or OpenSubsonic server")
                    .size(13)
                    .color(p.text_muted),
            )
            .width(Length::Fill)
            .center_x(Length::Fill),
        )
        .push(Space::new().height(Length::Fixed(4.0)));

    if let Some(ref err) = state.error_banner {
        card = card.push(
            container(text(err).size(12).color(p.danger))
                .padding([10, 12])
                .width(Length::Fill)
                .style(move |_| error_banner_surface(p)),
        );
    }

    card = card
        .push(labeled_input(
            "Server Name",
            "My Navidrome",
            &state.server_form.name,
            false,
            Message::ServerNameChanged,
            p,
        ))
        .push(labeled_input(
            "Server URL",
            "https://music.example.com",
            &state.server_form.base_url,
            false,
            Message::ServerUrlChanged,
            p,
        ))
        .push(labeled_input(
            "Username",
            "chris",
            &state.server_form.username,
            false,
            Message::ServerUsernameChanged,
            p,
        ))
        .push(labeled_input(
            "Password",
            "••••••••••••",
            &state.server_form.password,
            true,
            Message::ServerPasswordChanged,
            p,
        ))
        .push(Space::new().height(Length::Fixed(4.0)))
        .push(
            button(
                container(
                    text(if state.connection == ConnectionStatus::Connecting {
                        "Connecting…"
                    } else {
                        "Connect & Sync"
                    })
                    .size(14),
                )
                .width(Length::Fill)
                .center_x(Length::Fill),
            )
            .on_press(Message::SubmitServerConnect)
            .padding([11, 20])
            .width(Length::Fill)
            .style(primary_pill_button(p)),
        )
        .push(
            text("Credentials are stored only in your OS keyring.")
                .size(11)
                .color(p.text_muted),
        );

    container(card).style(move |_| login_card_surface(p)).into()
}

fn labeled_input<'a>(
    label: &'static str,
    placeholder: &'static str,
    value: &'a str,
    secure: bool,
    on_change: fn(String) -> Message,
    p: Palette,
) -> Element<'a, Message> {
    Column::new()
        .spacing(6)
        .push(text(label).size(12).color(p.text_secondary))
        .push(
            text_input(placeholder, value)
                .on_input(on_change)
                .secure(secure)
                .padding([10, 12])
                .size(14)
                .style(input_style(p)),
        )
        .into()
}

/// Left sidebar (`216px` or compact `184px`) with customizable logo header.
fn sidebar(state: &AppState, p: Palette) -> Element<'_, Message> {
    let sidebar_w = if state.brand.compact_sidebar {
        184.0
    } else {
        216.0
    };

    let nav_items = Column::new()
        .spacing(2)
        .push(section_caption("LIBRARY", p))
        .push(nav_button(
            icons::HOME,
            "Mainstage",
            state.section == NavSection::Mainstage,
            Message::SelectSection(NavSection::Mainstage),
            p,
        ))
        .push(nav_button(
            icons::SPARKLES,
            "New Releases",
            state.section == NavSection::NewReleases,
            Message::SelectSection(NavSection::NewReleases),
            p,
        ))
        .push(nav_button(
            icons::DISC,
            "All Albums",
            matches!(
                state.section,
                NavSection::AllAlbums | NavSection::AlbumDetail(_)
            ),
            Message::SelectSection(NavSection::AllAlbums),
            p,
        ))
        .push(nav_button(
            icons::MUSIC,
            "Tracks",
            state.section == NavSection::Tracks,
            Message::SelectSection(NavSection::Tracks),
            p,
        ))
        .push(nav_button(
            icons::SHUFFLE,
            "Random Mix",
            state.section == NavSection::RandomMix,
            Message::SelectSection(NavSection::RandomMix),
            p,
        ))
        .push(nav_button(
            icons::USERS,
            "Artists",
            matches!(
                state.section,
                NavSection::Artists | NavSection::ArtistDetail(_)
            ),
            Message::SelectSection(NavSection::Artists),
            p,
        ))
        .push(nav_button(
            icons::TAG,
            "Genres",
            matches!(
                state.section,
                NavSection::Genres | NavSection::GenreDetail(_)
            ),
            Message::SelectSection(NavSection::Genres),
            p,
        ))
        .push(nav_button(
            icons::HEART,
            "Favorites",
            state.section == NavSection::Favorites,
            Message::SelectSection(NavSection::Favorites),
            p,
        ))
        .push(nav_button(
            icons::LIST_MUSIC,
            "Playlists",
            state.section == NavSection::Playlists,
            Message::SelectSection(NavSection::Playlists),
            p,
        ))
        .push(nav_button(
            icons::TRENDING_UP,
            "Most Played",
            state.section == NavSection::MostPlayed,
            Message::SelectSection(NavSection::MostPlayed),
            p,
        ));

    let col = Column::new()
        .padding([16, 12])
        .spacing(4)
        .width(Length::Fixed(sidebar_w))
        .height(Length::Fill)
        .push(brand_header(state, p))
        .push(Space::new().height(Length::Fixed(8.0)))
        .push(nav_items)
        .push(Space::new().height(Length::Fill))
        .push(nav_button(
            icons::RADIO,
            "Now Playing",
            state.section == NavSection::NowPlaying,
            Message::SelectSection(NavSection::NowPlaying),
            p,
        ))
        .push(horizontal_divider(p))
        .push(section_caption("SYSTEM", p))
        .push(nav_button(
            icons::SLIDERS,
            "Equalizer",
            state.section == NavSection::Equalizer,
            Message::SelectSection(NavSection::Equalizer),
            p,
        ))
        .push(nav_button(
            icons::BAR_CHART,
            "Statistics",
            state.section == NavSection::Statistics,
            Message::SelectSection(NavSection::Statistics),
            p,
        ))
        .push(nav_button(
            icons::SETTINGS,
            "Settings",
            state.section == NavSection::Settings,
            Message::SelectSection(NavSection::Settings),
            p,
        ));

    container(col)
        .width(Length::Fixed(sidebar_w))
        .height(Length::Fill)
        .style(move |_| sidebar_surface(p))
        .into()
}

fn section_caption<'a>(label: &'static str, p: Palette) -> Element<'a, Message> {
    container(text(label).size(10).color(p.text_muted))
        .padding([8, 12])
        .into()
}

fn nav_button<'a>(
    svg_data: &'static [u8],
    label: &'static str,
    active: bool,
    on_press: Message,
    p: Palette,
) -> Element<'a, Message> {
    let fg = if active { p.accent } else { p.text_secondary };
    button(
        Row::new()
            .spacing(11)
            .align_y(Alignment::Center)
            .push(icons::icon(svg_data, 15.0, fg))
            .push(text(label).size(13).color(fg)),
    )
    .on_press(on_press)
    .padding([7, 12])
    .width(Length::Fill)
    .style(nav_item_button(p, active))
    .into()
}

/// Top navigation bar (`56px`) with customizable header badge, sleep timer, search, and status.
fn topbar(state: &AppState, p: Palette) -> Element<'_, Message> {
    let (dot_color, server_label) = match &state.connection {
        ConnectionStatus::Connected => {
            let name = if state.server_form.name.is_empty() {
                "Connected"
            } else {
                state.server_form.name.as_str()
            };
            (p.positive, name.to_owned())
        }
        ConnectionStatus::Connecting => (p.warning, String::from("Connecting…")),
        ConnectionStatus::AuthFailed => (p.danger, String::from("Auth failed")),
        ConnectionStatus::Unreachable(_) => (p.danger, String::from("Offline")),
        ConnectionStatus::Disconnected => (p.text_muted, String::from("Disconnected")),
    };

    let mut bar = Row::new()
        .padding([0, 20])
        .spacing(10)
        .align_y(Alignment::Center)
        .height(Length::Fixed(56.0))
        .push(
            button(icons::icon(icons::CHEVRON_LEFT, 16.0, p.text_secondary))
                .on_press(Message::NavigateBack)
                .padding([6, 8])
                .style(ghost_button(p, false)),
        )
        .push(
            button(icons::icon(icons::CHEVRON_RIGHT, 16.0, p.text_secondary))
                .on_press(Message::NavigateForward)
                .padding([6, 8])
                .style(ghost_button(p, false)),
        );

    if state.brand.show_search_bar {
        bar = bar.push(Space::new().width(Length::Fixed(6.0))).push(
            text_input("Search artists, albums, tracks…", &state.search_query)
                .on_input(Message::SearchQueryChanged)
                .padding([8, 16])
                .size(13)
                .width(Length::FillPortion(3))
                .style(pill_search_input_style(p)),
        );
    }

    bar = bar.push(Space::new().width(Length::FillPortion(2)));

    if let Some(secs) = state.sleep_timer_remaining_secs {
        let mins = secs / 60;
        let rem_s = secs % 60;
        bar = bar.push(
            button(
                Row::new()
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::MOON, 12.0, p.accent))
                    .push(text(format!("{mins}:{rem_s:02}")).size(11).color(p.accent)),
            )
            .on_press(Message::SetSleepTimerMinutes(None))
            .padding([4, 9])
            .style(secondary_pill_button(p)),
        );
    }

    if !state.brand.header_badge_text.trim().is_empty() {
        bar = bar.push(format_pill(
            state.brand.header_badge_text.trim().to_owned(),
            p,
        ));
    }

    if state.brand.show_server_status {
        bar = bar
            .push(
                container(
                    Space::new()
                        .width(Length::Fixed(8.0))
                        .height(Length::Fixed(8.0)),
                )
                .style(move |_| status_dot_style(dot_color)),
            )
            .push(text(server_label).size(12).color(p.text_secondary));
    }

    if is_syncing(&state.sync_progress.phase) {
        bar = bar.push(format_pill(String::from("Syncing…"), p));
    }

    if state.brand.show_sync_button {
        bar = bar.push(
            button(icons::icon(icons::REFRESH, 15.0, p.text_secondary))
                .on_press(Message::RefreshLibrary)
                .padding([7, 8])
                .style(ghost_button(p, false)),
        );
    }

    bar = bar.push(
        button(icons::icon(
            icons::PANEL_RIGHT,
            16.0,
            if state.queue_panel_open {
                p.accent
            } else {
                p.text_secondary
            },
        ))
        .on_press(Message::ToggleQueuePanel)
        .padding([7, 8])
        .style(ghost_button(p, state.queue_panel_open)),
    );

    container(bar)
        .width(Length::Fill)
        .style(move |_| topbar_surface(p))
        .into()
}

fn optional_add_to_playlist_bar<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let Some(ref track_id) = state.add_to_playlist_track else {
        return Space::new().height(Length::Fixed(0.0)).into();
    };
    let mut row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text("Add to playlist:").size(12).color(p.text_secondary));

    if state.playlists.is_empty() {
        row = row.push(
            text("No playlists yet — create one in Playlists.")
                .size(12)
                .color(p.text_muted),
        );
    } else {
        for pl in state.playlists.iter().take(8) {
            row = row.push(
                button(text(&pl.name).size(12))
                    .on_press(Message::AddTrackToPlaylist {
                        playlist_id: pl.id.clone(),
                        track_id: track_id.clone(),
                    })
                    .padding([5, 12])
                    .style(secondary_pill_button(p)),
            );
        }
    }

    row = row.push(Space::new().width(Length::Fill)).push(
        button(icons::icon(icons::CLOSE, 14.0, p.text_muted))
            .on_press(Message::CloseAddToPlaylist)
            .padding([4, 6])
            .style(ghost_button(p, false)),
    );

    container(
        container(row)
            .padding([9, 14])
            .width(Length::Fill)
            .style(move |_| card_surface(p)),
    )
    .padding([8, 24])
    .into()
}

fn optional_error_banner<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let Some(ref err) = state.error_banner else {
        return Space::new().height(Length::Fixed(0.0)).into();
    };
    container(
        container(
            Row::new()
                .spacing(12)
                .align_y(Alignment::Center)
                .push(text(err).size(13).color(p.danger).width(Length::Fill))
                .push(
                    button(icons::icon(icons::CLOSE, 14.0, p.danger))
                        .on_press(Message::BannerError(None))
                        .padding([2, 6])
                        .style(ghost_button(p, false)),
                ),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(move |_| error_banner_surface(p)),
    )
    .padding([10, 24])
    .into()
}

fn main_content(state: &AppState, p: Palette) -> Element<'_, Message> {
    match &state.section {
        NavSection::Mainstage => mainstage_view(state, p),
        NavSection::NewReleases => {
            let list = if state.recent_albums.is_empty() {
                &state.all_albums
            } else {
                &state.recent_albums
            };
            albums_grid_view(state, "New Releases", list, p)
        }
        NavSection::AllAlbums => albums_grid_view(state, "All Albums", &state.all_albums, p),
        NavSection::AlbumDetail(id) => album_detail_view(state, id, p),
        NavSection::Tracks => tracks_view(state, p),
        NavSection::RandomMix => random_mix_view(state, p),
        NavSection::Artists => artists_grid_view(state, p),
        NavSection::ArtistDetail(id) => artist_detail_view(state, id, p),
        NavSection::Genres => genres_view(state, p),
        NavSection::GenreDetail(genre) => genre_detail_view(state, genre, p),
        NavSection::Favorites => favorites_view(state, p),
        NavSection::Playlists => playlists_view(state, p),
        NavSection::MostPlayed => {
            let list = if state.discover_albums.is_empty() {
                &state.all_albums
            } else {
                &state.discover_albums
            };
            albums_grid_view(state, "Most Played", list, p)
        }
        NavSection::NowPlaying => now_playing_view(state, p),
        NavSection::Statistics => statistics_view(state, p),
        NavSection::Equalizer => equalizer_view(state, p),
        NavSection::Search => search_view(state, p),
        NavSection::Settings => settings_view(state, p),
    }
}

/// Real-time synchronized lyrics renderer shared across Queue drawer, Now Playing, and Fullscreen.
///
/// Supports auto-scrolling, click-to-seek, read-only selectable copy mode (`Ctrl+C`), 1-click
/// copy per line, and Copy All.
fn synced_lyrics_view(state: &AppState, p: Palette, centered: bool) -> Element<'_, Message> {
    #[allow(clippy::cast_precision_loss)]
    let offset_secs = format!("{:+.2}s", state.lyrics_offset_ms as f64 / 1_000.0);
    let controls = Row::new()
        .spacing(5)
        .align_y(Alignment::Center)
        .push(
            button(text("-0.25s").size(10))
                .on_press(Message::NudgeLyricsOffset(-250))
                .padding([3, 7])
                .style(secondary_pill_button(p)),
        )
        .push(
            button(text(offset_secs).size(10))
                .on_press(Message::ResetLyricsOffset)
                .padding([3, 6])
                .style(ghost_button(p, state.lyrics_offset_ms != 0)),
        )
        .push(
            button(text("+0.25s").size(10))
                .on_press(Message::NudgeLyricsOffset(250))
                .padding([3, 7])
                .style(secondary_pill_button(p)),
        )
        .push(toggle_chip(
            "Auto",
            state.lyrics_auto_scroll,
            Message::ToggleLyricsAutoScroll,
            p,
        ))
        .push(toggle_chip(
            "Select",
            state.lyrics_select_mode,
            Message::ToggleLyricsSelectMode,
            p,
        ))
        .push(
            button(
                Row::new()
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::COPY, 11.0, p.text_primary))
                    .push(text("Copy").size(10)),
            )
            .on_press(Message::CopyAllLyrics)
            .padding([3, 7])
            .style(secondary_pill_button(p)),
        );

    let Some(ref lyrics) = state.active_lyrics else {
        return Column::new()
            .spacing(12)
            .align_x(if centered {
                Alignment::Center
            } else {
                Alignment::Start
            })
            .push(
                text("No lyrics available for the current track.")
                    .size(13)
                    .color(p.text_muted),
            )
            .into();
    };

    if state.lyrics_select_mode {
        let editor_height = if centered {
            Length::Fill
        } else {
            Length::Fixed(420.0)
        };
        return Column::new()
            .spacing(10)
            .width(Length::Fill)
            .push(controls)
            .push(
                text_editor(&state.lyrics_editor)
                    .on_action(Message::LyricsEditorAction)
                    .padding(10)
                    .height(editor_height),
            )
            .into();
    }

    if lyrics.synced && !lyrics.lines.is_empty() {
        let eff_pos = state.lyrics_position_ms();
        let active_idx = lyrics.active_line_index(eff_pos);
        let mut col = Column::new()
            .spacing(6)
            .width(Length::Fill)
            .align_x(if centered {
                Alignment::Center
            } else {
                Alignment::Start
            })
            .push(controls);

        for (idx, line) in lyrics.lines.iter().enumerate() {
            let is_active = active_idx == Some(idx);
            let is_past = active_idx.is_some_and(|a| idx < a);
            let color = if is_active {
                p.accent
            } else if is_past {
                p.text_muted
            } else {
                p.text_secondary
            };
            let size = if is_active {
                if centered { 22.0 } else { 15.0 }
            } else if centered {
                16.0
            } else {
                13.0
            };
            let label = if line.text.is_empty() {
                "♪"
            } else {
                line.text.as_str()
            };
            let line_btn = button(text(label).size(size).color(color))
                .on_press(Message::SeekToMs(line.start_ms))
                .padding([4, 8])
                .style(ghost_button(p, is_active));
            if line.text.is_empty() {
                col = col.push(line_btn);
            } else {
                let is_hovered = state.hovered_lyric_idx == Some(idx);
                let mut line_row = Row::new()
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .push(line_btn);
                if is_hovered {
                    line_row = line_row.push(
                        button(icons::icon(icons::COPY, 11.0, p.text_muted))
                            .on_press(Message::CopyLyricText(line.text.clone()))
                            .padding([3, 4])
                            .style(ghost_button(p, false)),
                    );
                } else {
                    line_row = line_row.push(Space::new().width(Length::Fixed(19.0)));
                }
                col = col.push(
                    mouse_area(line_row)
                        .on_enter(Message::HoverLyricLine(idx))
                        .on_exit(Message::UnhoverLyricLine(idx)),
                );
            }
        }
        return col.into();
    }

    if let Some(ref plain) = lyrics.plain_text {
        return Column::new()
            .spacing(10)
            .width(Length::Fill)
            .push(controls)
            .push(text(plain).size(13).color(p.text_secondary))
            .into();
    }

    text("No lyrics available.")
        .size(12)
        .color(p.text_muted)
        .into()
}

/// Fullscreen focus stage with large cover art, transport, and live synced lyrics side-by-side.
fn fullscreen_player_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let active_track = state.active_track();
    let (title, artist, album_name, cover_id) = active_track.map_or_else(
        || ("Nothing playing", "Select a track", "", None),
        |t| {
            (
                t.title.as_str(),
                t.artist_name.as_str(),
                t.album_title.as_deref().unwrap_or(""),
                t.cover_art_id.as_ref(),
            )
        },
    );

    let mut pills = Row::new().spacing(8);
    if let Some(t) = active_track {
        if let Some(ref suffix) = t.suffix {
            pills = pills.push(format_pill(suffix.to_uppercase(), p));
        }
        if let Some(br) = t.bit_rate_kbps {
            pills = pills.push(format_pill(format!("{br} kbps"), p));
        }
        if let Some(sr) = t.sample_rate_hz {
            pills = pills.push(format_pill(format!("{:.1} kHz", f64::from(sr) / 1000.0), p));
        }
    }

    let left = Column::new()
        .spacing(16)
        .align_x(Alignment::Center)
        .width(Length::FillPortion(1))
        .push(cover_art_box(state, cover_id, 280.0, 18.0, p))
        .push(text(title).size(28).color(p.text_primary))
        .push(
            text(if album_name.is_empty() {
                artist.to_owned()
            } else {
                format!("{artist} · {album_name}")
            })
            .size(15)
            .color(p.text_secondary),
        )
        .push(pills);

    let right = container(
        scrollable(
            container(synced_lyrics_view(state, p, true))
                .padding([24, 24])
                .width(Length::Fill),
        )
        .id(Id::new(FULLSCREEN_LYRICS_SCROLL_ID))
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::FillPortion(1))
    .height(Length::Fill);

    let header = Row::new()
        .padding([16, 24])
        .align_y(Alignment::Center)
        .push(
            text("NOW PLAYING")
                .size(11)
                .color(p.accent)
                .width(Length::Fill),
        )
        .push(
            button(
                Row::new()
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::MINIMIZE, 15.0, p.text_primary))
                    .push(text("Exit Fullscreen").size(12)),
            )
            .on_press(Message::ToggleFullscreen)
            .padding([7, 14])
            .style(secondary_pill_button(p)),
        );

    let center_stage = Row::new()
        .spacing(36)
        .padding([12, 48])
        .align_y(Alignment::Center)
        .height(Length::Fill)
        .push(left)
        .push(right);

    container(
        Column::new()
            .push(header)
            .push(center_stage)
            .push(horizontal_divider(p))
            .push(player_bar(state, p))
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| app_bg(p))
    .into()
}

fn mainstage_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    if state.all_albums.is_empty() && state.recent_albums.is_empty() {
        return empty_library_state(state, p);
    }

    let mut page = Column::new().spacing(26);

    if let Some(hero) = state.active_hero_album() {
        let hero_count = state.hero_albums().len();
        page = page.push(hero_banner(state, hero, hero_count, p));
    }

    let recent_source = if state.recent_albums.is_empty() {
        &state.all_albums
    } else {
        &state.recent_albums
    };
    page = page.push(section_header_link(
        "Recently Added",
        Message::SelectSection(NavSection::NewReleases),
        p,
    ));
    page = page.push(album_rail(state, recent_source, 6, p));

    let discover_source = if state.discover_albums.is_empty() {
        &state.all_albums
    } else {
        &state.discover_albums
    };
    page = page.push(section_header_link(
        "Discover",
        Message::SelectSection(NavSection::AllAlbums),
        p,
    ));
    page = page.push(album_rail(state, discover_source, 6, p));

    if !state.all_tracks.is_empty() {
        page = page.push(section_header_link(
            "Discover Songs",
            Message::SelectSection(NavSection::Tracks),
            p,
        ));
        let mut songs_col = Column::new().spacing(2);
        for track in state.all_tracks.iter().take(10) {
            songs_col = songs_col.push(track_row(state, track, p));
        }
        page = page.push(songs_col);
    }

    page.into()
}

fn empty_library_state<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let syncing = is_syncing(&state.sync_progress.phase);
    let mut actions = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(
            button(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::REFRESH, 14.0, p.text_on_accent))
                    .push(
                        text(if syncing {
                            "Syncing…"
                        } else {
                            "Sync Library"
                        })
                        .size(13),
                    ),
            )
            .on_press(Message::RefreshLibrary)
            .padding([10, 22])
            .style(primary_pill_button(p)),
        )
        .push(
            button(text("Scan Server").size(13))
                .on_press(Message::TriggerServerScan)
                .padding([10, 18])
                .style(secondary_pill_button(p)),
        );

    if !state.playlists.is_empty() {
        actions = actions.push(
            button(text(format!("View Playlists ({})", state.playlists.len())).size(13))
                .on_press(Message::SelectSection(NavSection::Playlists))
                .padding([10, 18])
                .style(secondary_pill_button(p)),
        );
    }

    let mut content = Column::new()
        .spacing(12)
        .align_x(Alignment::Center)
        .push(icons::icon(icons::DISC, 48.0, p.text_muted))
        .push(
            text("Your music library is empty")
                .size(20)
                .color(p.text_primary),
        )
        .push(
            text("Add music to your Navidrome server and press Sync to populate your Mainstage.")
                .size(13)
                .color(p.text_muted),
        )
        .push(Space::new().height(Length::Fixed(6.0)))
        .push(actions);

    if let Some(ref status_msg) = state.sync_status_message {
        content = content.push(Space::new().height(Length::Fixed(8.0))).push(
            container(text(status_msg).size(12).color(p.text_secondary))
                .padding([12, 16])
                .max_width(620.0)
                .style(move |_| card_surface(p)),
        );
    }

    container(content)
        .width(Length::Fill)
        .padding([90, 24])
        .center_x(Length::Fill)
        .into()
}

fn hero_banner<'a>(
    state: &'a AppState,
    hero: &'a Album,
    hero_count: usize,
    p: Palette,
) -> Element<'a, Message> {
    let mut pills = Row::new().spacing(8);
    if let Some(year) = hero.year {
        pills = pills.push(format_pill(year.to_string(), p));
    }
    if let Some(ref genre) = hero.genre
        && !genre.is_empty()
    {
        pills = pills.push(format_pill(genre.clone(), p));
    }
    if let Some(count) = hero.track_count {
        pills = pills.push(format_pill(format!("{count} tracks"), p));
    }

    let info = Column::new()
        .spacing(10)
        .width(Length::Fill)
        .push(text("FEATURED ALBUM").size(11).color(p.accent))
        .push(
            text(truncate_chars(&hero.title, 42))
                .size(28)
                .color(p.text_primary),
        )
        .push(text(&hero.artist_name).size(15).color(p.text_secondary))
        .push(pills)
        .push(Space::new().height(Length::Fixed(4.0)))
        .push(
            Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(
                    button(
                        Row::new()
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .push(icons::icon(icons::PLAY, 13.0, p.text_on_accent))
                            .push(text("Play Album").size(13)),
                    )
                    .on_press(Message::PlayHeroAlbum)
                    .padding([10, 20])
                    .style(primary_pill_button(p)),
                )
                .push(
                    button(
                        Row::new()
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .push(icons::icon(icons::PLUS, 14.0, p.text_primary))
                            .push(text("Enqueue").size(13)),
                    )
                    .on_press(Message::EnqueueHeroAlbum)
                    .padding([10, 18])
                    .style(secondary_pill_button(p)),
                ),
        );

    let mut dots = Row::new().spacing(6).align_y(Alignment::Center);
    for idx in 0..hero_count {
        let is_active = idx == (state.hero_index % hero_count.max(1));
        dots = dots.push(
            button(
                container(
                    Space::new()
                        .width(Length::Fixed(if is_active { 18.0 } else { 6.0 }))
                        .height(Length::Fixed(6.0)),
                )
                .style(move |_| status_dot_style(if is_active { p.accent } else { p.border })),
            )
            .on_press(Message::HeroSelect(idx))
            .padding(2)
            .style(ghost_button(p, false)),
        );
    }

    let carousel_controls = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(dots)
        .push(Space::new().width(Length::Fill))
        .push(
            button(icons::icon(icons::CHEVRON_LEFT, 16.0, p.text_secondary))
                .on_press(Message::HeroPrev)
                .padding([5, 7])
                .style(ghost_button(p, false)),
        )
        .push(
            button(icons::icon(icons::CHEVRON_RIGHT, 16.0, p.text_secondary))
                .on_press(Message::HeroNext)
                .padding([5, 7])
                .style(ghost_button(p, false)),
        );

    let card = Column::new()
        .spacing(14)
        .padding([24, 26])
        .push(
            Row::new()
                .spacing(24)
                .align_y(Alignment::Center)
                .push(cover_art_box(
                    state,
                    hero.cover_art_id.as_ref(),
                    168.0,
                    12.0,
                    p,
                ))
                .push(info),
        )
        .push(carousel_controls);

    container(card)
        .width(Length::Fill)
        .style(move |_| hero_surface(p))
        .into()
}

fn section_header_link<'a>(
    title: &'static str,
    on_press: Message,
    p: Palette,
) -> Element<'a, Message> {
    button(
        Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(text(title).size(18).color(p.text_primary))
            .push(icons::icon(icons::CHEVRON_RIGHT, 16.0, p.text_muted)),
    )
    .on_press(on_press)
    .padding([2, 4])
    .style(ghost_button(p, false))
    .into()
}

fn album_rail<'a>(
    state: &'a AppState,
    albums: &'a [Album],
    limit: usize,
    p: Palette,
) -> Element<'a, Message> {
    let mut rail = Row::new().spacing(14);
    for album in albums.iter().take(limit) {
        rail = rail.push(album_rail_card(state, album, p));
    }
    scrollable(rail)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(0).scroller_width(0),
        ))
        .width(Length::Fill)
        .into()
}

fn album_rail_card<'a>(state: &'a AppState, album: &'a Album, p: Palette) -> Element<'a, Message> {
    let content = Column::new()
        .spacing(7)
        .width(Length::Fixed(148.0))
        .push(cover_art_box(
            state,
            album.cover_art_id.as_ref(),
            148.0,
            10.0,
            p,
        ))
        .push(
            text(truncate_chars(&album.title, 20))
                .size(13)
                .color(p.text_primary),
        )
        .push(
            text(truncate_chars(&album.artist_name, 22))
                .size(11)
                .color(p.text_muted),
        );

    button(content)
        .on_press(Message::OpenAlbumDetail(album.id.clone()))
        .padding(8)
        .style(album_rail_card_button(p))
        .into()
}

fn album_grid_card<'a>(state: &'a AppState, album: &'a Album, p: Palette) -> Element<'a, Message> {
    let content = Column::new()
        .spacing(8)
        .width(Length::Fixed(156.0))
        .push(cover_art_box(
            state,
            album.cover_art_id.as_ref(),
            156.0,
            10.0,
            p,
        ))
        .push(
            text(truncate_chars(&album.title, 22))
                .size(13)
                .color(p.text_primary),
        )
        .push(
            text(truncate_chars(&album.artist_name, 24))
                .size(11)
                .color(p.text_muted),
        );

    button(content)
        .on_press(Message::OpenAlbumDetail(album.id.clone()))
        .padding(10)
        .style(album_card_button(p))
        .into()
}

fn albums_grid_view<'a>(
    state: &'a AppState,
    heading: &'static str,
    source: &'a [Album],
    p: Palette,
) -> Element<'a, Message> {
    let filtered = state.filtered_sorted_albums(source);

    let mut sort_row = Row::new().spacing(6).align_y(Alignment::Center);
    for s in AlbumSort::all() {
        sort_row = sort_row.push(toggle_chip(
            s.label(),
            state.album_sort == s,
            Message::SetAlbumSort(s),
            p,
        ));
    }

    let filter_bar = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(
            text_input("Filter albums…", &state.album_query)
                .on_input(Message::AlbumQueryChanged)
                .padding([8, 12])
                .size(13)
                .width(Length::Fixed(220.0))
                .style(input_style(p)),
        )
        .push(toggle_chip(
            "Favorites",
            state.album_favorites_only,
            Message::ToggleAlbumFavoritesOnly,
            p,
        ))
        .push(toggle_chip(
            "Lossless",
            state.album_lossless_only,
            Message::ToggleAlbumLosslessOnly,
            p,
        ));

    let mut col = Column::new()
        .spacing(14)
        .push(
            Row::new()
                .align_y(Alignment::Center)
                .push(
                    Column::new()
                        .spacing(2)
                        .width(Length::Fill)
                        .push(text(heading).size(24).color(p.text_primary))
                        .push(
                            text(format!("{} of {} albums", filtered.len(), source.len()))
                                .size(13)
                                .color(p.text_muted),
                        ),
                )
                .push(filter_bar),
        )
        .push(sort_row);

    if filtered.is_empty() {
        return col
            .push(text("No matching albums.").size(13).color(p.text_muted))
            .into();
    }

    let total = filtered.len().min(MAX_VISIBLE_ROWS);
    let mut grid = Row::new().spacing(14);
    for (idx, album) in filtered.into_iter().take(MAX_VISIBLE_ROWS).enumerate() {
        grid = grid.push(album_grid_card(state, album, p));
        if idx % 5 == 4 {
            col = col.push(grid);
            grid = Row::new().spacing(14);
        }
    }
    if !total.is_multiple_of(5) {
        col = col.push(grid);
    }
    col.into()
}

fn tracks_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let visible = state.filtered_sorted_tracks();

    let mut sort_row = Row::new().spacing(6).align_y(Alignment::Center);
    for s in TrackSort::all() {
        sort_row = sort_row.push(toggle_chip(
            s.label(),
            state.track_sort == s,
            Message::SetTrackSort(s),
            p,
        ));
    }
    sort_row = sort_row.push(
        button(
            Row::new()
                .spacing(4)
                .align_y(Alignment::Center)
                .push(icons::icon(icons::ARROW_UP_DOWN, 12.0, p.text_primary))
                .push(text(state.track_sort_dir.label()).size(12)),
        )
        .on_press(Message::ToggleTrackSortDir)
        .padding([6, 10])
        .style(secondary_pill_button(p)),
    );

    let filter_bar = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(
            text_input("Filter tracks…", &state.track_query)
                .on_input(Message::TrackQueryChanged)
                .padding([8, 12])
                .size(13)
                .width(Length::Fixed(220.0))
                .style(input_style(p)),
        )
        .push(toggle_chip(
            "Favorites",
            state.track_favorites_only,
            Message::ToggleTrackFavoritesOnly,
            p,
        ))
        .push(toggle_chip(
            "Lossless",
            state.track_lossless_only,
            Message::ToggleTrackLosslessOnly,
            p,
        ))
        .push(
            button(
                Row::new()
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::PLAY, 12.0, p.text_on_accent))
                    .push(text("Play All").size(12)),
            )
            .on_press(Message::PlayVisibleTracks)
            .padding([7, 14])
            .style(primary_pill_button(p)),
        )
        .push(
            button(
                Row::new()
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::SHUFFLE, 12.0, p.text_primary))
                    .push(text("Shuffle").size(12)),
            )
            .on_press(Message::ShuffleVisibleTracks)
            .padding([7, 14])
            .style(secondary_pill_button(p)),
        );

    let mut col = Column::new()
        .spacing(12)
        .push(
            Row::new()
                .align_y(Alignment::Center)
                .push(
                    Column::new()
                        .spacing(2)
                        .width(Length::Fill)
                        .push(text("Tracks").size(24).color(p.text_primary))
                        .push(
                            text(format!(
                                "{} of {} tracks",
                                visible.len(),
                                state.all_tracks.len()
                            ))
                            .size(13)
                            .color(p.text_muted),
                        ),
                )
                .push(filter_bar),
        )
        .push(sort_row);

    for track in visible.into_iter().take(MAX_VISIBLE_ROWS) {
        col = col.push(track_row(state, track, p));
    }
    col.into()
}

/// Configurable Random Mix builder + Lucky Mix (server random).
fn random_mix_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let preview = state.build_configured_mix();
    let mut count_row = Row::new().spacing(8);
    for count in [15_usize, 30, 50, 100] {
        let label = match count {
            15 => "15",
            30 => "30",
            50 => "50",
            _ => "100",
        };
        count_row = count_row.push(toggle_chip(
            label,
            state.mix_count == count,
            Message::SetMixCount(count),
            p,
        ));
    }

    let genres = state.available_genres();
    let mut genre_row = Row::new().spacing(6);
    genre_row = genre_row.push(toggle_chip(
        "Any Genre",
        state.mix_genre.is_none(),
        Message::SetMixGenre(None),
        p,
    ));
    for g in genres.into_iter().take(8) {
        let active = state
            .mix_genre
            .as_deref()
            .is_some_and(|sel| sel.eq_ignore_ascii_case(&g));
        let btn = button(text(g.clone()).size(12))
            .on_press(Message::SetMixGenre(Some(g)))
            .padding([6, 12]);
        genre_row = genre_row.push(if active {
            btn.style(primary_pill_button(p))
        } else {
            btn.style(secondary_pill_button(p))
        });
    }

    let card = container(
        Column::new()
            .spacing(14)
            .push(text("Mix Size").size(12).color(p.text_secondary))
            .push(count_row)
            .push(text("Genre Filter").size(12).color(p.text_secondary))
            .push(
                scrollable(genre_row).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                )),
            )
            .push(
                Row::new()
                    .spacing(12)
                    .align_y(Alignment::End)
                    .push(
                        Column::new()
                            .spacing(6)
                            .width(Length::Fixed(130.0))
                            .push(text("Year From").size(12).color(p.text_secondary))
                            .push(
                                text_input("e.g. 1990", &state.mix_year_from)
                                    .on_input(Message::MixYearFromChanged)
                                    .padding([8, 12])
                                    .size(13)
                                    .style(input_style(p)),
                            ),
                    )
                    .push(
                        Column::new()
                            .spacing(6)
                            .width(Length::Fixed(130.0))
                            .push(text("Year To").size(12).color(p.text_secondary))
                            .push(
                                text_input("e.g. 2026", &state.mix_year_to)
                                    .on_input(Message::MixYearToChanged)
                                    .padding([8, 12])
                                    .size(13)
                                    .style(input_style(p)),
                            ),
                    )
                    .push(toggle_chip(
                        "Favorites Only",
                        state.mix_favorites_only,
                        Message::ToggleMixFavorites,
                        p,
                    ))
                    .push(toggle_chip(
                        "Lossless Only",
                        state.mix_lossless_only,
                        Message::ToggleMixLossless,
                        p,
                    )),
            )
            .push(
                Row::new()
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .push(
                        button(
                            Row::new()
                                .spacing(8)
                                .align_y(Alignment::Center)
                                .push(icons::icon(icons::SHUFFLE, 14.0, p.text_on_accent))
                                .push(text(format!("Play Mix ({})", preview.len())).size(13)),
                        )
                        .on_press(Message::StartConfiguredMix)
                        .padding([10, 20])
                        .style(primary_pill_button(p)),
                    )
                    .push(
                        button(text("Enqueue Mix").size(13))
                            .on_press(Message::EnqueueConfiguredMix)
                            .padding([10, 18])
                            .style(secondary_pill_button(p)),
                    )
                    .push(
                        button(
                            Row::new()
                                .spacing(6)
                                .align_y(Alignment::Center)
                                .push(icons::icon(icons::SPARKLES, 14.0, p.accent))
                                .push(text("Lucky Mix (Server)").size(13)),
                        )
                        .on_press(Message::StartLuckyMix)
                        .padding([10, 18])
                        .style(secondary_pill_button(p)),
                    ),
            ),
    )
    .padding(22)
    .width(Length::Fill)
    .style(move |_| card_surface(p));

    Column::new()
        .spacing(16)
        .push(text("Random Mix").size(24).color(p.text_primary))
        .push(
            text("Build a tailored mix by genre, year range, favorites, and lossless format.")
                .size(13)
                .color(p.text_muted),
        )
        .push(card)
        .into()
}

fn artists_grid_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let visible = state.filtered_sorted_artists();

    let mut sort_row = Row::new().spacing(6).align_y(Alignment::Center);
    for s in ArtistSort::all() {
        sort_row = sort_row.push(toggle_chip(
            s.label(),
            state.artist_sort == s,
            Message::SetArtistSort(s),
            p,
        ));
    }

    let filter_bar = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(
            text_input("Filter artists…", &state.artist_query)
                .on_input(Message::ArtistQueryChanged)
                .padding([8, 12])
                .size(13)
                .width(Length::Fixed(220.0))
                .style(input_style(p)),
        )
        .push(toggle_chip(
            "Favorites",
            state.artist_favorites_only,
            Message::ToggleArtistFavoritesOnly,
            p,
        ));

    let mut col = Column::new()
        .spacing(12)
        .push(
            Row::new()
                .align_y(Alignment::Center)
                .push(
                    Column::new()
                        .spacing(2)
                        .width(Length::Fill)
                        .push(text("Artists").size(24).color(p.text_primary))
                        .push(
                            text(format!(
                                "{} of {} artists",
                                visible.len(),
                                state.artists.len()
                            ))
                            .size(13)
                            .color(p.text_muted),
                        ),
                )
                .push(filter_bar),
        )
        .push(sort_row);

    for artist in visible.into_iter().take(MAX_VISIBLE_ROWS) {
        let subtitle = artist
            .album_count
            .map_or_else(String::new, |c| format!("{c} albums"));
        col = col.push(
            button(
                Row::new()
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::USERS, 16.0, p.accent))
                    .push(text(&artist.name).size(14).width(Length::Fill))
                    .push(text(subtitle).size(12).color(p.text_muted)),
            )
            .on_press(Message::OpenArtistDetail(artist.id.clone()))
            .padding([10, 14])
            .width(Length::Fill)
            .style(track_row_button(p, false)),
        );
    }
    col.into()
}

fn artist_detail_view<'a>(
    state: &'a AppState,
    artist_id: &psyonic_core::ArtistId,
    p: Palette,
) -> Element<'a, Message> {
    let name = state
        .artists
        .iter()
        .find(|a| &a.id == artist_id)
        .map_or("Artist", |a| a.name.as_str());

    let mut col = Column::new()
        .spacing(16)
        .push(text(name).size(26).color(p.text_primary))
        .push(
            text(format!("{} albums", state.albums.len()))
                .size(13)
                .color(p.text_muted),
        );

    let mut grid = Row::new().spacing(14);
    for (idx, album) in state.albums.iter().take(MAX_VISIBLE_ROWS).enumerate() {
        grid = grid.push(album_grid_card(state, album, p));
        if idx % 5 == 4 {
            col = col.push(grid);
            grid = Row::new().spacing(14);
        }
    }
    if !state.albums.is_empty() && !state.albums.len().is_multiple_of(5) {
        col = col.push(grid);
    }
    col.into()
}

fn album_detail_view<'a>(
    state: &'a AppState,
    album_id: &psyonic_core::AlbumId,
    p: Palette,
) -> Element<'a, Message> {
    let album = state
        .all_albums
        .iter()
        .chain(state.recent_albums.iter())
        .chain(state.discover_albums.iter())
        .chain(state.albums.iter())
        .find(|a| &a.id == album_id);

    let title = album.map_or("Album", |a| a.title.as_str());
    let artist = album.map_or("", |a| a.artist_name.as_str());
    let cover_id = album.and_then(|a| a.cover_art_id.as_ref());
    let starred = album.is_some_and(|a| a.starred);

    let mut meta = Row::new().spacing(8);
    if let Some(year) = album.and_then(|a| a.year) {
        meta = meta.push(format_pill(year.to_string(), p));
    }
    if let Some(genre) = album.and_then(|a| a.genre.as_ref()) {
        meta = meta.push(
            button(text(genre).size(11).color(p.accent))
                .on_press(Message::OpenGenreDetail(genre.clone()))
                .padding([3, 8])
                .style(secondary_pill_button(p)),
        );
    }

    let header = Row::new()
        .spacing(22)
        .align_y(Alignment::Center)
        .push(cover_art_box(state, cover_id, 172.0, 12.0, p))
        .push(
            Column::new()
                .spacing(10)
                .push(text("ALBUM").size(11).color(p.accent))
                .push(text(title).size(28).color(p.text_primary))
                .push(text(artist).size(15).color(p.text_secondary))
                .push(meta)
                .push(
                    Row::new()
                        .spacing(10)
                        .align_y(Alignment::Center)
                        .push(
                            button(
                                Row::new()
                                    .spacing(8)
                                    .align_y(Alignment::Center)
                                    .push(icons::icon(icons::PLAY, 13.0, p.text_on_accent))
                                    .push(text("Play Album").size(13)),
                            )
                            .on_press(Message::PlayAlbumTracks)
                            .padding([10, 20])
                            .style(primary_pill_button(p)),
                        )
                        .push(
                            button(icons::icon(
                                if starred {
                                    icons::HEART_FILLED
                                } else {
                                    icons::HEART
                                },
                                16.0,
                                if starred { p.accent } else { p.text_secondary },
                            ))
                            .on_press(Message::ToggleAlbumStar(album_id.clone()))
                            .padding([9, 12])
                            .style(secondary_pill_button(p)),
                        ),
                ),
        );

    let mut col = Column::new().spacing(18).push(header);
    for track in state.album_tracks.iter().take(MAX_VISIBLE_ROWS) {
        col = col.push(track_row(state, track, p));
    }
    col.into()
}

fn genres_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let genres = state.available_genres();

    let mut col = Column::new()
        .spacing(14)
        .push(text("Genres").size(24).color(p.text_primary))
        .push(
            text(format!("{} genres — click one to explore", genres.len()))
                .size(13)
                .color(p.text_muted),
        );

    let mut chips = Row::new().spacing(8);
    for (idx, genre) in genres.into_iter().take(60).enumerate() {
        chips = chips.push(
            button(text(genre.clone()).size(12).color(p.accent))
                .on_press(Message::OpenGenreDetail(genre))
                .padding([7, 14])
                .style(secondary_pill_button(p)),
        );
        if idx % 6 == 5 {
            col = col.push(chips);
            chips = Row::new().spacing(8);
        }
    }
    col = col.push(chips);
    col.into()
}

fn genre_detail_view<'a>(state: &'a AppState, genre: &'a str, p: Palette) -> Element<'a, Message> {
    let albums: Vec<&Album> = state
        .all_albums
        .iter()
        .filter(|a| {
            a.genre
                .as_deref()
                .is_some_and(|g| g.eq_ignore_ascii_case(genre))
        })
        .collect();
    let album_ids: std::collections::HashSet<&psyonic_core::AlbumId> =
        albums.iter().map(|a| &a.id).collect();
    let tracks: Vec<&Track> = state
        .all_tracks
        .iter()
        .filter(|t| t.album_id.as_ref().is_some_and(|id| album_ids.contains(id)))
        .collect();

    let mut col = Column::new().spacing(16).push(
        Row::new()
            .align_y(Alignment::Center)
            .push(
                Column::new()
                    .spacing(2)
                    .width(Length::Fill)
                    .push(text(genre).size(26).color(p.text_primary))
                    .push(
                        text(format!("{} albums · {} tracks", albums.len(), tracks.len()))
                            .size(13)
                            .color(p.text_muted),
                    ),
            )
            .push(
                button(
                    Row::new()
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .push(icons::icon(icons::PLAY, 12.0, p.text_on_accent))
                        .push(text("Play Genre").size(13)),
                )
                .on_press(Message::PlayGenre(genre.to_owned()))
                .padding([9, 18])
                .style(primary_pill_button(p)),
            ),
    );

    if !albums.is_empty() {
        col = col.push(section_caption("ALBUMS", p));
        let mut grid = Row::new().spacing(14);
        let total = albums.len().min(20);
        for (idx, album) in albums.into_iter().take(20).enumerate() {
            grid = grid.push(album_grid_card(state, album, p));
            if idx % 5 == 4 {
                col = col.push(grid);
                grid = Row::new().spacing(14);
            }
        }
        if !total.is_multiple_of(5) {
            col = col.push(grid);
        }
    }

    if !tracks.is_empty() {
        col = col.push(section_caption("TRACKS", p));
        for track in tracks.into_iter().take(100) {
            col = col.push(track_row(state, track, p));
        }
    }

    col.into()
}

fn favorites_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let fav_albums: Vec<&Album> = state.all_albums.iter().filter(|a| a.starred).collect();
    let fav_tracks: Vec<&Track> = state.all_tracks.iter().filter(|t| t.starred).collect();

    let mut col = Column::new()
        .spacing(16)
        .push(text("Favorites").size(24).color(p.text_primary));

    if fav_albums.is_empty() && fav_tracks.is_empty() {
        return col
            .push(
                text("No favorites yet. Click the heart icon on any track or album.")
                    .size(13)
                    .color(p.text_muted),
            )
            .into();
    }

    if !fav_albums.is_empty() {
        col = col.push(section_caption("FAVORITE ALBUMS", p));
        let total = fav_albums.len().min(20);
        let mut grid = Row::new().spacing(14);
        for (idx, album) in fav_albums.into_iter().take(20).enumerate() {
            grid = grid.push(album_grid_card(state, album, p));
            if idx % 5 == 4 {
                col = col.push(grid);
                grid = Row::new().spacing(14);
            }
        }
        if !total.is_multiple_of(5) {
            col = col.push(grid);
        }
    }

    if !fav_tracks.is_empty() {
        col = col.push(section_caption("FAVORITE TRACKS", p));
        for track in fav_tracks.into_iter().take(MAX_VISIBLE_ROWS) {
            col = col.push(track_row(state, track, p));
        }
    }

    col.into()
}

/// Playlists grid with full sorting (`Name`, `Newest`, `Oldest`, `Most Tracks`, `Duration`),
/// ownership filter (`All`, `Mine`, `Public`, `Private`), search, CRUD, and song sorting/reordering.
fn playlists_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let visible_playlists = state.filtered_sorted_playlists();

    let create_bar = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(
            text_input("New playlist name…", &state.new_playlist_name)
                .on_input(Message::NewPlaylistNameChanged)
                .on_submit(Message::CreatePlaylist)
                .padding([8, 12])
                .size(13)
                .width(Length::Fixed(220.0))
                .style(input_style(p)),
        )
        .push(
            button(
                Row::new()
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::PLUS, 14.0, p.text_on_accent))
                    .push(text("Create").size(13)),
            )
            .on_press(Message::CreatePlaylist)
            .padding([8, 16])
            .style(primary_pill_button(p)),
        );

    let mut ownership_row = Row::new().spacing(6).align_y(Alignment::Center);
    for f in PlaylistOwnershipFilter::all() {
        ownership_row = ownership_row.push(toggle_chip(
            f.label(),
            state.playlist_ownership_filter == f,
            Message::SetPlaylistOwnershipFilter(f),
            p,
        ));
    }

    let mut sort_row = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(text("Sort:").size(11).color(p.text_muted));
    for s in PlaylistListSort::all() {
        sort_row = sort_row.push(toggle_chip(
            s.label(),
            state.playlist_list_sort == s,
            Message::SetPlaylistListSort(s),
            p,
        ));
    }

    let list_toolbar = Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(
            text_input("Filter playlists…", &state.playlist_list_query)
                .on_input(Message::PlaylistListQueryChanged)
                .padding([7, 12])
                .size(12)
                .width(Length::Fixed(200.0))
                .style(input_style(p)),
        )
        .push(ownership_row)
        .push(Space::new().width(Length::Fill))
        .push(sort_row);

    let mut col = Column::new()
        .spacing(14)
        .push(
            Row::new()
                .align_y(Alignment::Center)
                .push(
                    Column::new()
                        .spacing(2)
                        .width(Length::Fill)
                        .push(text("Playlists").size(24).color(p.text_primary))
                        .push(
                            text(format!(
                                "{} of {} playlists",
                                visible_playlists.len(),
                                state.playlists.len()
                            ))
                            .size(13)
                            .color(p.text_muted),
                        ),
                )
                .push(create_bar),
        )
        .push(list_toolbar);

    if visible_playlists.is_empty() {
        col = col.push(
            text("No playlists match your filter. Create one above or adjust filters.")
                .size(13)
                .color(p.text_muted),
        );
    } else {
        let total = visible_playlists.len().min(MAX_VISIBLE_ROWS);
        let mut grid = Row::new().spacing(14);
        for (idx, pl) in visible_playlists
            .into_iter()
            .take(MAX_VISIBLE_ROWS)
            .enumerate()
        {
            let created_short = pl
                .created
                .as_deref()
                .and_then(|c| c.get(..10))
                .unwrap_or("");
            let sub = if created_short.is_empty() {
                format!(
                    "{} tracks · {}",
                    pl.track_count,
                    format_hours_mins(pl.duration_ms)
                )
            } else {
                format!("{} tracks · {created_short}", pl.track_count)
            };
            let card_content = Column::new()
                .spacing(8)
                .width(Length::Fixed(156.0))
                .push(cover_art_box(
                    state,
                    pl.cover_art_id.as_ref(),
                    156.0,
                    10.0,
                    p,
                ))
                .push(
                    text(truncate_chars(&pl.name, 22))
                        .size(13)
                        .color(p.text_primary),
                )
                .push(
                    Row::new()
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .push(icons::icon(
                            if pl.public { icons::GLOBE } else { icons::LOCK },
                            11.0,
                            p.text_muted,
                        ))
                        .push(text(sub).size(11).color(p.text_muted)),
                );
            grid = grid.push(
                button(card_content)
                    .on_press(Message::PlaylistSelected(pl.id.clone()))
                    .padding(10)
                    .style(album_card_button(p)),
            );
            if idx % 4 == 3 {
                col = col.push(grid);
                grid = Row::new().spacing(14);
            }
        }
        if !total.is_multiple_of(4) {
            col = col.push(grid);
        }
    }

    if let Some(ref selected_id) = state.selected_playlist
        && let Some(pl) = state.playlists.iter().find(|item| &item.id == selected_id)
    {
        let confirming = state.confirm_delete_playlist.as_ref() == Some(selected_id);
        let delete_control: Element<'_, Message> = if confirming {
            Row::new()
                .spacing(6)
                .push(
                    button(text("Confirm Delete").size(12))
                        .on_press(Message::ConfirmDeletePlaylist(selected_id.clone()))
                        .padding([7, 14])
                        .style(primary_pill_button(p)),
                )
                .push(
                    button(text("Cancel").size(12))
                        .on_press(Message::RequestDeletePlaylist(None))
                        .padding([7, 12])
                        .style(secondary_pill_button(p)),
                )
                .into()
        } else {
            button(icons::icon(icons::TRASH, 14.0, p.danger))
                .on_press(Message::RequestDeletePlaylist(Some(selected_id.clone())))
                .padding([7, 10])
                .style(secondary_pill_button(p))
                .into()
        };

        let mut song_sort_row = Row::new().spacing(6).align_y(Alignment::Center);
        for s in PlaylistTrackSort::all() {
            song_sort_row = song_sort_row.push(toggle_chip(
                s.label(),
                state.playlist_track_sort == s,
                Message::SetPlaylistTrackSort(s),
                p,
            ));
        }
        let dir_label = if state.playlist_track_sort == PlaylistTrackSort::Position {
            if state.playlist_track_sort_dir == SortDir::Desc {
                "Newest → Oldest"
            } else {
                "Oldest → Newest"
            }
        } else {
            state.playlist_track_sort_dir.label()
        };
        song_sort_row = song_sort_row.push(
            button(
                Row::new()
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::ARROW_UP_DOWN, 12.0, p.text_primary))
                    .push(text(dir_label).size(12)),
            )
            .on_press(Message::TogglePlaylistTrackSortDir)
            .padding([6, 10])
            .style(secondary_pill_button(p)),
        );

        let controls = container(
            Column::new()
                .spacing(12)
                .push(
                    Row::new()
                        .spacing(10)
                        .align_y(Alignment::Center)
                        .push(
                            text_input("Playlist name", &state.rename_playlist_draft)
                                .on_input(Message::RenamePlaylistDraftChanged)
                                .on_submit(Message::RenameSelectedPlaylist)
                                .padding([8, 12])
                                .size(13)
                                .width(Length::Fill)
                                .style(input_style(p)),
                        )
                        .push(
                            button(
                                Row::new()
                                    .spacing(6)
                                    .align_y(Alignment::Center)
                                    .push(icons::icon(icons::EDIT, 13.0, p.text_primary))
                                    .push(text("Rename").size(12)),
                            )
                            .on_press(Message::RenameSelectedPlaylist)
                            .padding([7, 14])
                            .style(secondary_pill_button(p)),
                        )
                        .push(
                            button(
                                Row::new()
                                    .spacing(6)
                                    .align_y(Alignment::Center)
                                    .push(icons::icon(
                                        if pl.public { icons::GLOBE } else { icons::LOCK },
                                        13.0,
                                        p.text_primary,
                                    ))
                                    .push(
                                        text(if pl.public { "Public" } else { "Private" }).size(12),
                                    ),
                            )
                            .on_press(Message::ToggleSelectedPlaylistPublic)
                            .padding([7, 14])
                            .style(secondary_pill_button(p)),
                        )
                        .push(delete_control),
                )
                .push(
                    Row::new()
                        .spacing(10)
                        .align_y(Alignment::Center)
                        .push(
                            button(
                                Row::new()
                                    .spacing(6)
                                    .align_y(Alignment::Center)
                                    .push(icons::icon(icons::PLAY, 12.0, p.text_on_accent))
                                    .push(text("Play Sorted").size(12)),
                            )
                            .on_press(Message::PlaySortedPlaylistTracks)
                            .padding([8, 16])
                            .style(primary_pill_button(p)),
                        )
                        .push(
                            button(text("Enqueue All").size(12))
                                .on_press(Message::EnqueuePlaylistTracks)
                                .padding([8, 16])
                                .style(secondary_pill_button(p)),
                        )
                        .push(Space::new().width(Length::Fill))
                        .push(
                            text_input("Filter songs…", &state.playlist_track_query)
                                .on_input(Message::PlaylistTrackQueryChanged)
                                .padding([7, 12])
                                .size(12)
                                .width(Length::Fixed(200.0))
                                .style(input_style(p)),
                        ),
                )
                .push(song_sort_row),
        )
        .padding(16)
        .width(Length::Fill)
        .style(move |_| card_surface(p));

        col = col.push(horizontal_divider(p)).push(controls);

        let displayed = state.filtered_sorted_playlist_tracks();
        let can_reorder = state.playlist_track_sort == PlaylistTrackSort::Position
            && state.playlist_track_sort_dir == SortDir::Asc
            && state.playlist_track_query.trim().is_empty();
        let pl_len = state.playlist_tracks.len();

        for (orig_idx, track) in displayed.into_iter().take(MAX_VISIBLE_ROWS) {
            let mut row = Row::new()
                .spacing(4)
                .align_y(Alignment::Center)
                .push(container(track_row(state, track, p)).width(Length::Fill));

            if can_reorder {
                let up_btn = button(icons::icon(icons::ARROW_UP, 12.0, p.text_muted))
                    .padding([5, 5])
                    .style(ghost_button(p, false));
                let up_btn = if orig_idx > 0 {
                    up_btn.on_press(Message::MovePlaylistTrack {
                        from: orig_idx,
                        to: orig_idx - 1,
                    })
                } else {
                    up_btn
                };
                let down_btn = button(icons::icon(icons::ARROW_DOWN, 12.0, p.text_muted))
                    .padding([5, 5])
                    .style(ghost_button(p, false));
                let down_btn = if orig_idx + 1 < pl_len {
                    down_btn.on_press(Message::MovePlaylistTrack {
                        from: orig_idx,
                        to: orig_idx + 1,
                    })
                } else {
                    down_btn
                };
                row = row.push(up_btn).push(down_btn);
            }

            row = row.push(
                button(icons::icon(icons::CLOSE, 13.0, p.text_muted))
                    .on_press(Message::RemovePlaylistTrack(orig_idx))
                    .padding([5, 6])
                    .style(ghost_button(p, false)),
            );
            col = col.push(row);
        }
    }
    col.into()
}

/// Centered Now Playing showcase with real-time synced lyrics.
fn now_playing_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let Some(track) = state.active_track() else {
        return container(
            Column::new()
                .spacing(12)
                .align_x(Alignment::Center)
                .push(icons::icon(icons::RADIO, 44.0, p.text_muted))
                .push(
                    text("Nothing playing right now")
                        .size(18)
                        .color(p.text_primary),
                )
                .push(
                    text("Choose an album or track from Mainstage to start listening.")
                        .size(13)
                        .color(p.text_muted),
                ),
        )
        .width(Length::Fill)
        .padding([80, 24])
        .center_x(Length::Fill)
        .into();
    };

    let mut pills = Row::new().spacing(8);
    if let Some(ref suffix) = track.suffix {
        pills = pills.push(format_pill(suffix.to_uppercase(), p));
    }
    if let Some(br) = track.bit_rate_kbps {
        pills = pills.push(format_pill(format!("{br} kbps"), p));
    }
    if let Some(sr) = track.sample_rate_hz {
        pills = pills.push(format_pill(format!("{:.1} kHz", f64::from(sr) / 1000.0), p));
    }

    let subtitle = match track.album_title.as_deref() {
        Some(album) if !album.is_empty() => format!("{} · {album}", track.artist_name),
        _ => track.artist_name.clone(),
    };

    let mut col = Column::new()
        .spacing(16)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .push(cover_art_box(
            state,
            track.cover_art_id.as_ref(),
            200.0,
            14.0,
            p,
        ))
        .push(text(&track.title).size(30).color(p.accent))
        .push(text(subtitle).size(15).color(p.text_secondary))
        .push(pills);

    if state.active_lyrics.is_some() {
        col = col.push(
            container(synced_lyrics_view(state, p, true))
                .padding(18)
                .width(Length::Fill)
                .style(move |_| card_surface(p)),
        );
    }

    if let Some(ref album_id) = track.album_id {
        let same_album: Vec<&Track> = state
            .all_tracks
            .iter()
            .filter(|t| t.album_id.as_ref() == Some(album_id))
            .take(30)
            .collect();
        if !same_album.is_empty() {
            let mut list = Column::new()
                .spacing(4)
                .width(Length::Fill)
                .push(section_caption("FROM THIS ALBUM", p));
            for item in same_album {
                list = list.push(track_row(state, item, p));
            }
            col = col
                .push(Space::new().height(Length::Fixed(10.0)))
                .push(list);
        }
    }

    col.into()
}

/// 5-band real-time safe peaking biquad equalizer page.
fn equalizer_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut presets_row = Row::new().spacing(8);
    for (name, bands) in EQ_PRESETS {
        let is_match = state.eq.enabled && state.eq.bands_db == bands;
        let btn = button(text(name).size(12))
            .on_press(Message::ApplyEqPreset(bands))
            .padding([7, 14]);
        presets_row = presets_row.push(if is_match {
            btn.style(primary_pill_button(p))
        } else {
            btn.style(secondary_pill_button(p))
        });
    }

    let mut bands_col = Column::new().spacing(14);
    for (band_idx, label) in EQ_LABELS.iter().enumerate() {
        let current_db = state.eq.bands_db[band_idx];
        bands_col = bands_col.push(
            Row::new()
                .spacing(16)
                .align_y(Alignment::Center)
                .push(
                    text(*label)
                        .size(13)
                        .color(p.text_secondary)
                        .width(Length::Fixed(72.0)),
                )
                .push(
                    slider(-12_i16..=12_i16, i16::from(current_db), move |db| {
                        Message::SetEqBand {
                            band: band_idx,
                            db: i8::try_from(db).unwrap_or(0),
                        }
                    })
                    .width(Length::Fill)
                    .style(scrubber_slider_style(p)),
                )
                .push(
                    text(format!("{current_db:+} dB"))
                        .size(12)
                        .color(p.accent)
                        .width(Length::Fixed(56.0)),
                ),
        );
    }

    let toggle_btn = button(text(if state.eq.enabled { "EQ On" } else { "EQ Off" }).size(13))
        .on_press(Message::ToggleEq)
        .padding([8, 18]);
    let toggle_btn = if state.eq.enabled {
        toggle_btn.style(primary_pill_button(p))
    } else {
        toggle_btn.style(secondary_pill_button(p))
    };

    Column::new()
        .spacing(18)
        .push(
            Row::new()
                .align_y(Alignment::Center)
                .push(
                    text("Equalizer")
                        .size(24)
                        .color(p.text_primary)
                        .width(Length::Fill),
                )
                .push(toggle_btn),
        )
        .push(
            text("5-band real-time peaking biquad EQ applied directly in the lock-free audio engine.")
                .size(13)
                .color(p.text_muted),
        )
        .push(presets_row)
        .push(
            container(bands_col)
                .padding(22)
                .width(Length::Fill)
                .style(move |_| card_surface(p)),
        )
        .into()
}

/// Rich Statistics dashboard with codec breakdown, top genres, and top artists.
fn statistics_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let total_duration_ms: u64 = state
        .all_tracks
        .iter()
        .fold(0_u64, |acc, t| acc.saturating_add(t.duration_ms));
    let total_bytes: u64 = state.all_tracks.iter().fold(0_u64, |acc, t| {
        acc.saturating_add(t.size_bytes.unwrap_or(0))
    });
    #[allow(clippy::cast_precision_loss)]
    let total_gb = total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let fav_count = state.all_tracks.iter().filter(|t| t.starred).count();
    let lossless_count = state.all_tracks.iter().filter(|t| t.is_lossless()).count();
    let lossless_pct = if state.all_tracks.is_empty() {
        0
    } else {
        (lossless_count * 100) / state.all_tracks.len()
    };

    let mut codec_counts: HashMap<String, usize> = HashMap::new();
    for track in &state.all_tracks {
        let key = track
            .suffix
            .as_deref()
            .unwrap_or("unknown")
            .to_ascii_uppercase();
        *codec_counts.entry(key).or_insert(0) += 1;
    }
    let mut codecs: Vec<(String, usize)> = codec_counts.into_iter().collect();
    codecs.sort_by_key(|b| std::cmp::Reverse(b.1));

    let mut codec_col = Column::new()
        .spacing(8)
        .push(text("Codec Breakdown").size(15).color(p.text_primary));
    for (name, count) in codecs.into_iter().take(8) {
        codec_col = codec_col.push(
            Row::new()
                .align_y(Alignment::Center)
                .push(text(name).size(13).color(p.accent).width(Length::Fill))
                .push(text(format!("{count} tracks")).size(12).color(p.text_muted)),
        );
    }

    let mut genre_counts: HashMap<String, usize> = HashMap::new();
    for album in &state.all_albums {
        if let Some(ref g) = album.genre
            && !g.trim().is_empty()
        {
            *genre_counts.entry(g.clone()).or_insert(0) += 1;
        }
    }
    let mut top_genres: Vec<(String, usize)> = genre_counts.into_iter().collect();
    top_genres.sort_by_key(|b| std::cmp::Reverse(b.1));

    let mut genre_col = Column::new()
        .spacing(6)
        .push(text("Top Genres").size(15).color(p.text_primary));
    for (g, count) in top_genres.into_iter().take(8) {
        genre_col = genre_col.push(
            button(
                Row::new()
                    .align_y(Alignment::Center)
                    .push(text(g.clone()).size(13).width(Length::Fill))
                    .push(text(format!("{count} albums")).size(12).color(p.text_muted)),
            )
            .on_press(Message::OpenGenreDetail(g))
            .padding([5, 8])
            .width(Length::Fill)
            .style(track_row_button(p, false)),
        );
    }

    Column::new()
        .spacing(16)
        .push(text("Statistics").size(24).color(p.text_primary))
        .push(
            Row::new()
                .spacing(14)
                .push(stat_card_str("Artists", state.artists.len().to_string(), p))
                .push(stat_card_str(
                    "Albums",
                    state.all_albums.len().to_string(),
                    p,
                ))
                .push(stat_card_str(
                    "Tracks",
                    state.all_tracks.len().to_string(),
                    p,
                ))
                .push(stat_card_str(
                    "Playlists",
                    state.playlists.len().to_string(),
                    p,
                )),
        )
        .push(
            Row::new()
                .spacing(14)
                .push(stat_card_str(
                    "Total Duration",
                    format_hours_mins(total_duration_ms),
                    p,
                ))
                .push(stat_card_str(
                    "Library Size",
                    format!("{total_gb:.2} GB"),
                    p,
                ))
                .push(stat_card_str("Favorites", fav_count.to_string(), p))
                .push(stat_card_str("Lossless", format!("{lossless_pct}%"), p)),
        )
        .push(
            Row::new()
                .spacing(14)
                .push(
                    container(codec_col)
                        .padding(18)
                        .width(Length::Fill)
                        .style(move |_| card_surface(p)),
                )
                .push(
                    container(genre_col)
                        .padding(18)
                        .width(Length::Fill)
                        .style(move |_| card_surface(p)),
                ),
        )
        .into()
}

fn stat_card_str<'a>(label: &'static str, value: String, p: Palette) -> Element<'a, Message> {
    container(
        Column::new()
            .spacing(6)
            .push(text(value).size(26).color(p.accent))
            .push(text(label).size(12).color(p.text_muted)),
    )
    .padding([16, 20])
    .width(Length::Fill)
    .style(move |_| card_surface(p))
    .into()
}

fn search_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut col = Column::new()
        .spacing(14)
        .push(text("Search").size(24).color(p.text_primary));

    if !state.search_results.artists.is_empty() {
        col = col.push(section_caption("ARTISTS", p));
        for artist in state.search_results.artists.iter().take(12) {
            col = col.push(
                button(text(&artist.name).size(14))
                    .on_press(Message::OpenArtistDetail(artist.id.clone()))
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(track_row_button(p, false)),
            );
        }
    }

    if !state.search_results.albums.is_empty() {
        col = col.push(section_caption("ALBUMS", p));
        col = col.push(album_rail(state, &state.search_results.albums, 10, p));
    }

    if !state.search_results.tracks.is_empty() {
        col = col.push(section_caption("TRACKS", p));
        for track in state.search_results.tracks.iter().take(MAX_VISIBLE_ROWS) {
            col = col.push(track_row(state, track, p));
        }
    }
    col.into()
}

fn settings_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut theme_row1 = Row::new().spacing(10);
    let mut theme_row2 = Row::new().spacing(10);
    for (idx, t) in PsyonicTheme::all().into_iter().enumerate() {
        let tp = t.palette();
        let active = state.theme == t;
        let btn = button(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(
                    container(
                        Space::new()
                            .width(Length::Fixed(14.0))
                            .height(Length::Fixed(14.0)),
                    )
                    .style(move |_| swatch_style(tp.accent)),
                )
                .push(text(t.label()).size(13)),
        )
        .on_press(Message::SelectTheme(t))
        .padding([9, 16]);
        let styled = if active {
            btn.style(primary_pill_button(p))
        } else {
            btn.style(secondary_pill_button(p))
        };
        if idx < 3 {
            theme_row1 = theme_row1.push(styled);
        } else {
            theme_row2 = theme_row2.push(styled);
        }
    }

    let mut logo_modes = Row::new().spacing(8);
    for mode in BrandLogoMode::all() {
        logo_modes = logo_modes.push(toggle_chip(
            mode.label(),
            state.brand.logo_mode == mode,
            Message::SelectLogoMode(mode),
            p,
        ));
    }

    let branding_card = container(
        Column::new()
            .spacing(12)
            .push(
                text("Branding, Logo & Topbar Header")
                    .size(16)
                    .color(p.text_primary),
            )
            .push(text("Logo Mode").size(12).color(p.text_secondary))
            .push(logo_modes)
            .push(
                Row::new()
                    .spacing(10)
                    .align_y(Alignment::End)
                    .push(
                        Column::new()
                            .spacing(6)
                            .width(Length::Fill)
                            .push(
                                text("Custom Logo Path (PNG/JPG/SVG)")
                                    .size(12)
                                    .color(p.text_secondary),
                            )
                            .push(
                                text_input(
                                    "/path/to/logo.svg or logo.png",
                                    &state.brand.custom_logo_path,
                                )
                                .on_input(Message::CustomLogoPathChanged)
                                .on_submit(Message::ApplyCustomLogoPath)
                                .padding([9, 12])
                                .size(13)
                                .style(input_style(p)),
                            ),
                    )
                    .push(
                        button(
                            Row::new()
                                .spacing(6)
                                .align_y(Alignment::Center)
                                .push(icons::icon(icons::IMAGE, 14.0, p.text_on_accent))
                                .push(text("Load Logo").size(13)),
                        )
                        .on_press(Message::ApplyCustomLogoPath)
                        .padding([9, 16])
                        .style(primary_pill_button(p)),
                    ),
            )
            .push(
                Row::new()
                    .spacing(12)
                    .push(
                        Column::new()
                            .spacing(6)
                            .width(Length::Fill)
                            .push(
                                text("App Title (Window & Monogram)")
                                    .size(12)
                                    .color(p.text_secondary),
                            )
                            .push(
                                text_input("Psyonic", &state.brand.app_title)
                                    .on_input(Message::AppTitleChanged)
                                    .padding([9, 12])
                                    .size(13)
                                    .style(input_style(p)),
                            ),
                    )
                    .push(
                        Column::new()
                            .spacing(6)
                            .width(Length::Fill)
                            .push(text("Topbar Header Badge").size(12).color(p.text_secondary))
                            .push(
                                text_input("e.g. FLAC · HOME", &state.brand.header_badge_text)
                                    .on_input(Message::HeaderBadgeChanged)
                                    .padding([9, 12])
                                    .size(13)
                                    .style(input_style(p)),
                            ),
                    ),
            )
            .push(
                text("Header & Chrome Visibility")
                    .size(12)
                    .color(p.text_secondary),
            )
            .push(
                Row::new()
                    .spacing(8)
                    .push(toggle_chip(
                        "Search Bar",
                        state.brand.show_search_bar,
                        Message::ToggleShowSearchBar,
                        p,
                    ))
                    .push(toggle_chip(
                        "Server Status",
                        state.brand.show_server_status,
                        Message::ToggleShowServerStatus,
                        p,
                    ))
                    .push(toggle_chip(
                        "Sync Button",
                        state.brand.show_sync_button,
                        Message::ToggleShowSyncButton,
                        p,
                    ))
                    .push(toggle_chip(
                        "Codec Strip",
                        state.brand.show_codec_strip,
                        Message::ToggleShowCodecStrip,
                        p,
                    ))
                    .push(toggle_chip(
                        "Compact Sidebar",
                        state.brand.compact_sidebar,
                        Message::ToggleCompactSidebar,
                        p,
                    )),
            ),
    )
    .padding(20)
    .width(Length::Fill)
    .style(move |_| card_surface(p));

    let sleep_row = Row::new()
        .spacing(8)
        .push(toggle_chip(
            "Off",
            state.sleep_timer_remaining_secs.is_none(),
            Message::SetSleepTimerMinutes(None),
            p,
        ))
        .push(toggle_chip(
            "15m",
            false,
            Message::SetSleepTimerMinutes(Some(15)),
            p,
        ))
        .push(toggle_chip(
            "30m",
            false,
            Message::SetSleepTimerMinutes(Some(30)),
            p,
        ))
        .push(toggle_chip(
            "45m",
            false,
            Message::SetSleepTimerMinutes(Some(45)),
            p,
        ))
        .push(toggle_chip(
            "60m",
            false,
            Message::SetSleepTimerMinutes(Some(60)),
            p,
        ));

    #[allow(clippy::cast_precision_loss)]
    let cache_mib = state.cover_cache_bytes as f64 / (1024.0 * 1024.0);
    let cache_card = container(
        Column::new()
            .spacing(12)
            .push(
                text("Local Cache & Sleep Timer")
                    .size(16)
                    .color(p.text_primary),
            )
            .push(
                Row::new()
                    .spacing(14)
                    .align_y(Alignment::Center)
                    .push(
                        text(format!(
                            "Cover Cache: {cache_mib:.1} MiB · Offline Tracks: {}",
                            state.offline_track_ids.len()
                        ))
                        .size(13)
                        .color(p.text_secondary)
                        .width(Length::Fill),
                    )
                    .push(
                        button(text("Clear Cover Cache").size(12))
                            .on_press(Message::ClearCoverCache)
                            .padding([7, 14])
                            .style(secondary_pill_button(p)),
                    ),
            )
            .push(text("Sleep Timer").size(12).color(p.text_secondary))
            .push(sleep_row),
    )
    .padding(20)
    .width(Length::Fill)
    .style(move |_| card_surface(p));

    let mut servers_col = Column::new()
        .spacing(10)
        .push(text("Saved Servers").size(16).color(p.text_primary));
    for srv in &state.servers {
        let is_active = state.active_server_id.as_ref() == Some(&srv.id);
        let mut srow = Row::new()
            .spacing(10)
            .align_y(Alignment::Center)
            .push(icons::icon(icons::SERVER, 15.0, p.accent))
            .push(
                Column::new()
                    .spacing(2)
                    .width(Length::Fill)
                    .push(text(&srv.name).size(13).color(p.text_primary))
                    .push(
                        text(format!("{} ({})", srv.base_url, srv.username))
                            .size(11)
                            .color(p.text_muted),
                    ),
            );
        if is_active {
            srow = srow.push(format_pill(String::from("Active"), p));
        } else {
            srow = srow.push(
                button(text("Switch").size(12))
                    .on_press(Message::SwitchServer(srv.id.clone()))
                    .padding([6, 12])
                    .style(secondary_pill_button(p)),
            );
        }
        srow = srow.push(
            button(icons::icon(icons::TRASH, 13.0, p.danger))
                .on_press(Message::DeleteServer(srv.id.clone()))
                .padding([6, 8])
                .style(ghost_button(p, false)),
        );
        servers_col = servers_col.push(srow);
    }

    Column::new()
        .spacing(20)
        .push(text("Settings").size(24).color(p.text_primary))
        .push(
            container(
                Column::new()
                    .spacing(12)
                    .push(
                        text("Appearance (6 Built-in Themes)")
                            .size(16)
                            .color(p.text_primary),
                    )
                    .push(theme_row1)
                    .push(theme_row2),
            )
            .padding(20)
            .width(Length::Fill)
            .style(move |_| card_surface(p)),
        )
        .push(branding_card)
        .push(cache_card)
        .push(
            container(servers_col)
                .padding(20)
                .width(Length::Fill)
                .style(move |_| card_surface(p)),
        )
        .push(
            container(
                Column::new()
                    .spacing(12)
                    .push(text("Add / Update Server").size(16).color(p.text_primary))
                    .push(labeled_input(
                        "Server Name",
                        "My Navidrome",
                        &state.server_form.name,
                        false,
                        Message::ServerNameChanged,
                        p,
                    ))
                    .push(labeled_input(
                        "Server URL",
                        "https://music.example.com",
                        &state.server_form.base_url,
                        false,
                        Message::ServerUrlChanged,
                        p,
                    ))
                    .push(labeled_input(
                        "Username",
                        "chris",
                        &state.server_form.username,
                        false,
                        Message::ServerUsernameChanged,
                        p,
                    ))
                    .push(labeled_input(
                        "Password",
                        "••••••••",
                        &state.server_form.password,
                        true,
                        Message::ServerPasswordChanged,
                        p,
                    ))
                    .push(
                        button(text("Connect & Sync").size(13))
                            .on_press(Message::SubmitServerConnect)
                            .padding([10, 20])
                            .style(primary_pill_button(p)),
                    ),
            )
            .padding(20)
            .width(Length::Fill)
            .style(move |_| card_surface(p)),
        )
        .into()
}

fn track_row<'a>(state: &'a AppState, track: &'a Track, p: Palette) -> Element<'a, Message> {
    let is_playing = state.active_track_id.as_ref() == Some(&track.id);
    let is_offline = state.offline_track_ids.contains(&track.id);
    let num = track
        .track_number
        .map_or_else(|| String::from("·"), |n| n.to_string());
    let title_color = if is_playing { p.accent } else { p.text_primary };

    Row::new()
        .spacing(2)
        .align_y(Alignment::Center)
        .push(
            button(
                Row::new()
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .push(
                        container(text(num).size(12).color(p.text_muted))
                            .width(Length::Fixed(24.0))
                            .center_x(Length::Fixed(24.0)),
                    )
                    .push(cover_art_box(
                        state,
                        track.cover_art_id.as_ref(),
                        36.0,
                        6.0,
                        p,
                    ))
                    .push(
                        Column::new()
                            .width(Length::Fill)
                            .spacing(2)
                            .push(text(&track.title).size(13).color(title_color))
                            .push(text(&track.artist_name).size(11).color(p.text_muted)),
                    )
                    .push(
                        text(format_duration_ms(track.duration_ms))
                            .size(12)
                            .color(p.text_muted),
                    ),
            )
            .on_press(Message::PlayTrack(track.id.clone()))
            .padding([7, 10])
            .width(Length::Fill)
            .style(track_row_button(p, is_playing)),
        )
        .push(
            button(icons::icon(
                if track.starred {
                    icons::HEART_FILLED
                } else {
                    icons::HEART
                },
                13.0,
                if track.starred {
                    p.accent
                } else {
                    p.text_muted
                },
            ))
            .on_press(Message::ToggleTrackStar(track.id.clone()))
            .padding([6, 5])
            .style(ghost_button(p, track.starred)),
        )
        .push(
            button(icons::icon(icons::LIST_START, 13.0, p.text_muted))
                .on_press(Message::PlayNextTrack(track.id.clone()))
                .padding([6, 5])
                .style(ghost_button(p, false)),
        )
        .push(
            button(icons::icon(icons::LIST_PLUS, 13.0, p.text_muted))
                .on_press(Message::OpenAddToPlaylist(track.id.clone()))
                .padding([6, 5])
                .style(ghost_button(p, false)),
        )
        .push(
            button(icons::icon(
                if is_offline {
                    icons::CHECK
                } else {
                    icons::DOWNLOAD
                },
                13.0,
                if is_offline { p.positive } else { p.text_muted },
            ))
            .on_press(Message::DownloadTrackOffline(track.id.clone()))
            .padding([6, 5])
            .style(ghost_button(p, false)),
        )
        .push(
            button(icons::icon(icons::PLUS, 13.0, p.text_muted))
                .on_press(Message::EnqueueTrack(track.id.clone()))
                .padding([6, 5])
                .style(ghost_button(p, false)),
        )
        .into()
}

/// Right-hand Queue drawer (`300px`): optional codec strip, toolbar, Queue/Lyrics/Info.
fn right_queue_panel(state: &AppState, p: Palette) -> Element<'_, Message> {
    let active_track = state.active_track();
    let codec_strip = active_track.map_or_else(
        || String::from("READY · LOSSLESS"),
        |t| {
            let fmt = t.suffix.as_deref().unwrap_or("AUDIO").to_uppercase();
            let br = t
                .bit_rate_kbps
                .map_or_else(String::new, |b| format!(" · {b} kbps"));
            let sr = t.sample_rate_hz.map_or_else(String::new, |s| {
                format!(" · {:.1} kHz", f64::from(s) / 1000.0)
            });
            format!("{fmt}{br}{sr}")
        },
    );

    let mut col = Column::new()
        .width(Length::Fixed(300.0))
        .height(Length::Fill);

    if state.brand.show_codec_strip {
        col = col
            .push(
                Row::new()
                    .padding([12, 16])
                    .align_y(Alignment::Center)
                    .push(
                        text(codec_strip)
                            .size(10)
                            .color(p.text_muted)
                            .width(Length::Fill),
                    )
                    .push(
                        button(icons::icon(icons::TRASH, 14.0, p.text_muted))
                            .on_press(Message::ClearQueue)
                            .padding([4, 6])
                            .style(ghost_button(p, false)),
                    ),
            )
            .push(horizontal_divider(p));
    }

    let body: Element<'_, Message> = match state.queue_tab {
        QueueTab::Queue => queue_tab_body(state, p),
        QueueTab::Lyrics => synced_lyrics_view(state, p, false),
        QueueTab::Info => info_tab_body(state, p),
    };

    let tabs = Row::new()
        .padding([8, 10])
        .spacing(4)
        .push(queue_tab_btn(
            icons::QUEUE_LIST,
            "Queue",
            state.queue_tab == QueueTab::Queue,
            Message::SelectQueueTab(QueueTab::Queue),
            p,
        ))
        .push(queue_tab_btn(
            icons::FILE_TEXT,
            "Lyrics",
            state.queue_tab == QueueTab::Lyrics,
            Message::SelectQueueTab(QueueTab::Lyrics),
            p,
        ))
        .push(queue_tab_btn(
            icons::INFO,
            "Info",
            state.queue_tab == QueueTab::Info,
            Message::SelectQueueTab(QueueTab::Info),
            p,
        ));

    let body_scroll = scrollable(container(body).padding([12, 12]).width(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill);
    let body_scroll = if state.queue_tab == QueueTab::Lyrics {
        body_scroll.id(Id::new(QUEUE_LYRICS_SCROLL_ID))
    } else {
        body_scroll
    };

    col = col.push(body_scroll).push(horizontal_divider(p)).push(tabs);

    container(col)
        .width(Length::Fixed(300.0))
        .height(Length::Fill)
        .style(move |_| queue_panel_surface(p))
        .into()
}

fn queue_tab_btn<'a>(
    svg_data: &'static [u8],
    label: &'static str,
    active: bool,
    on_press: Message,
    p: Palette,
) -> Element<'a, Message> {
    let fg = if active { p.accent } else { p.text_muted };
    button(
        Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(icons::icon(svg_data, 13.0, fg))
            .push(text(label).size(12).color(fg)),
    )
    .on_press(on_press)
    .padding([7, 10])
    .width(Length::Fill)
    .style(nav_item_button(p, active))
    .into()
}

fn queue_tab_body<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut col = Column::new().spacing(8);

    let toolbar = Row::new()
        .spacing(4)
        .align_y(Alignment::Center)
        .push(
            text(format!(
                "{} · {}",
                state.queue.len(),
                format_duration_ms(state.queue.total_duration_ms())
            ))
            .size(11)
            .color(p.text_muted)
            .width(Length::Fill),
        )
        .push(
            button(icons::icon(icons::SHUFFLE, 13.0, p.text_secondary))
                .on_press(Message::ShuffleQueue)
                .padding([5, 6])
                .style(ghost_button(p, false)),
        )
        .push(
            button(icons::icon(
                icons::SAVE,
                13.0,
                if state.save_queue_open {
                    p.accent
                } else {
                    p.text_secondary
                },
            ))
            .on_press(Message::ToggleSaveQueuePrompt)
            .padding([5, 6])
            .style(ghost_button(p, state.save_queue_open)),
        )
        .push(
            button(icons::icon(icons::TRASH, 13.0, p.text_muted))
                .on_press(Message::ClearQueue)
                .padding([5, 6])
                .style(ghost_button(p, false)),
        );
    col = col.push(toolbar);

    if state.save_queue_open {
        col = col.push(
            Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(
                    text_input("Playlist name…", &state.save_queue_name)
                        .on_input(Message::SaveQueueNameChanged)
                        .on_submit(Message::SaveQueueAsPlaylist)
                        .padding([6, 10])
                        .size(12)
                        .width(Length::Fill)
                        .style(input_style(p)),
                )
                .push(
                    button(text("Save").size(12))
                        .on_press(Message::SaveQueueAsPlaylist)
                        .padding([6, 12])
                        .style(primary_pill_button(p)),
                ),
        );
    }

    if let Some(current) = state.queue.current() {
        let cover_id = state.active_track().and_then(|t| t.cover_art_id.as_ref());
        col = col.push(section_caption("NOW PLAYING", p)).push(
            container(
                Row::new()
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .push(cover_art_box(state, cover_id, 46.0, 8.0, p))
                    .push(
                        Column::new()
                            .spacing(2)
                            .width(Length::Fill)
                            .push(
                                text(truncate_chars(&current.title, 22))
                                    .size(13)
                                    .color(p.accent),
                            )
                            .push(
                                text(truncate_chars(&current.artist_name, 24))
                                    .size(11)
                                    .color(p.text_muted),
                            ),
                    ),
            )
            .padding(10)
            .width(Length::Fill)
            .style(move |_| card_surface(p)),
        );
    }

    col = col.push(section_caption("NEXT TRACKS", p));

    if state.queue.items().is_empty() {
        return col
            .push(text("Queue is empty").size(12).color(p.text_muted))
            .into();
    }

    let current_idx = state.queue.current_index();
    let total = state.queue.len();
    for (idx, item) in state
        .queue
        .items()
        .iter()
        .take(MAX_VISIBLE_ROWS)
        .enumerate()
    {
        if current_idx == Some(idx) {
            continue;
        }
        let up_btn = button(icons::icon(icons::ARROW_UP, 11.0, p.text_muted))
            .padding([3, 3])
            .style(ghost_button(p, false));
        let up_btn = if idx > 0 {
            up_btn.on_press(Message::MoveQueueItemUp(idx))
        } else {
            up_btn
        };
        let down_btn = button(icons::icon(icons::ARROW_DOWN, 11.0, p.text_muted))
            .padding([3, 3])
            .style(ghost_button(p, false));
        let down_btn = if idx + 1 < total {
            down_btn.on_press(Message::MoveQueueItemDown(idx))
        } else {
            down_btn
        };
        col = col.push(
            Row::new()
                .spacing(2)
                .align_y(Alignment::Center)
                .push(
                    button(
                        Column::new()
                            .spacing(2)
                            .width(Length::Fill)
                            .push(
                                text(truncate_chars(&item.title, 20))
                                    .size(12)
                                    .color(p.text_primary),
                            )
                            .push(
                                text(truncate_chars(&item.artist_name, 22))
                                    .size(11)
                                    .color(p.text_muted),
                            ),
                    )
                    .on_press(Message::SelectQueueItem(idx))
                    .padding([5, 6])
                    .width(Length::Fill)
                    .style(track_row_button(p, false)),
                )
                .push(up_btn)
                .push(down_btn)
                .push(
                    button(icons::icon(icons::CLOSE, 12.0, p.text_muted))
                        .on_press(Message::RemoveQueueItem(idx))
                        .padding([3, 4])
                        .style(ghost_button(p, false)),
                ),
        );
    }
    col.into()
}

fn info_tab_body<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let Some(track) = state.active_track() else {
        return text("Play a track to inspect audio details.")
            .size(12)
            .color(p.text_muted)
            .into();
    };
    #[allow(clippy::cast_precision_loss)]
    let size_mb = track.size_bytes.map_or_else(
        || String::from("—"),
        |b| format!("{:.2} MB", b as f64 / (1024.0 * 1024.0)),
    );
    let offline = if state.offline_track_ids.contains(&track.id) {
        "Cached Offline"
    } else {
        "Streaming"
    };

    Column::new()
        .spacing(8)
        .push(info_row("Title", &track.title, p))
        .push(info_row("Artist", &track.artist_name, p))
        .push(info_row(
            "Album",
            track.album_title.as_deref().unwrap_or("—"),
            p,
        ))
        .push(info_row(
            "Format",
            track.suffix.as_deref().unwrap_or("—"),
            p,
        ))
        .push(info_row(
            "Bitrate",
            &track
                .bit_rate_kbps
                .map_or_else(|| String::from("—"), |b| format!("{b} kbps")),
            p,
        ))
        .push(info_row(
            "Sample Rate",
            &track
                .sample_rate_hz
                .map_or_else(|| String::from("—"), |s| format!("{s} Hz")),
            p,
        ))
        .push(info_row(
            "Bit Depth",
            &track
                .bit_depth
                .map_or_else(|| String::from("—"), |b| format!("{b}-bit")),
            p,
        ))
        .push(info_row(
            "Channels",
            &track
                .channels
                .map_or_else(|| String::from("—"), |c| c.to_string()),
            p,
        ))
        .push(info_row("File Size", &size_mb, p))
        .push(info_row(
            "RG Track",
            &track
                .replay_gain_track_db
                .map_or_else(|| String::from("—"), |g| format!("{g:+.2} dB")),
            p,
        ))
        .push(info_row(
            "RG Album",
            &track
                .replay_gain_album_db
                .map_or_else(|| String::from("—"), |g| format!("{g:+.2} dB")),
            p,
        ))
        .push(info_row("Source", offline, p))
        .into()
}

fn info_row<'a>(label: &'static str, value: &str, p: Palette) -> Element<'a, Message> {
    Row::new()
        .spacing(8)
        .push(
            text(label)
                .size(12)
                .color(p.text_muted)
                .width(Length::Fixed(86.0)),
        )
        .push(text(value.to_owned()).size(12).color(p.text_primary))
        .into()
}

/// Single-row `72px` bottom player bar with favorite heart, mute toggle, sleep timer & fullscreen.
fn player_bar(state: &AppState, p: Palette) -> Element<'_, Message> {
    let active_track = state.active_track();
    let (title, artist, cover_id, active_starred) = active_track.map_or_else(
        || ("Nothing playing", "Select a track", None, false),
        |t| {
            (
                t.title.as_str(),
                t.artist_name.as_str(),
                t.cover_art_id.as_ref(),
                t.starred,
            )
        },
    );

    let now_playing = button(
        Row::new()
            .spacing(12)
            .align_y(Alignment::Center)
            .push(cover_art_box(state, cover_id, 48.0, 8.0, p))
            .push(
                Column::new()
                    .spacing(2)
                    .push(
                        text(truncate_chars(title, 20))
                            .size(13)
                            .color(p.text_primary),
                    )
                    .push(
                        text(truncate_chars(artist, 22))
                            .size(11)
                            .color(p.text_muted),
                    ),
            ),
    )
    .on_press(Message::SelectSection(NavSection::NowPlaying))
    .padding(4)
    .width(Length::Fixed(222.0))
    .style(ghost_button(p, false));

    let play_icon = if state.playback_state == PlaybackState::Playing {
        icons::PAUSE
    } else {
        icons::PLAY
    };
    let repeat_icon = if state.queue.repeat_mode() == RepeatMode::One {
        icons::REPEAT_ONE
    } else {
        icons::REPEAT
    };
    let repeat_active = state.queue.repeat_mode() != RepeatMode::Off;
    let shuffle_active = state.queue.is_shuffle();

    let heart_btn = button(icons::icon(
        if active_starred {
            icons::HEART_FILLED
        } else {
            icons::HEART
        },
        14.0,
        if active_starred {
            p.accent
        } else {
            p.text_muted
        },
    ))
    .padding([7, 7])
    .style(ghost_button(p, active_starred));
    let heart_btn = if let Some(track) = active_track {
        heart_btn.on_press(Message::ToggleTrackStar(track.id.clone()))
    } else {
        heart_btn
    };

    let transport = Row::new()
        .spacing(5)
        .align_y(Alignment::Center)
        .push(heart_btn)
        .push(
            button(icons::icon(icons::STOP, 13.0, p.text_secondary))
                .on_press(Message::Stop)
                .padding([7, 7])
                .style(ghost_button(p, false)),
        )
        .push(
            button(icons::icon(icons::SKIP_BACK, 15.0, p.text_primary))
                .on_press(Message::PreviousTrack)
                .padding([7, 7])
                .style(ghost_button(p, false)),
        )
        .push(
            button(
                container(icons::icon(play_icon, 16.0, p.text_on_accent))
                    .width(Length::Fixed(38.0))
                    .height(Length::Fixed(38.0))
                    .center_x(Length::Fixed(38.0))
                    .center_y(Length::Fixed(38.0)),
            )
            .on_press(Message::TogglePlayPause)
            .padding(0)
            .style(play_circle_button(p)),
        )
        .push(
            button(icons::icon(icons::SKIP_FORWARD, 15.0, p.text_primary))
                .on_press(Message::NextTrack)
                .padding([7, 7])
                .style(ghost_button(p, false)),
        )
        .push(
            button(icons::icon(
                repeat_icon,
                14.0,
                if repeat_active {
                    p.accent
                } else {
                    p.text_muted
                },
            ))
            .on_press(Message::CycleRepeatMode)
            .padding([7, 7])
            .style(ghost_button(p, repeat_active)),
        )
        .push(
            button(icons::icon(
                icons::SHUFFLE,
                14.0,
                if shuffle_active {
                    p.accent
                } else {
                    p.text_muted
                },
            ))
            .on_press(Message::ToggleShuffle)
            .padding([7, 7])
            .style(ghost_button(p, shuffle_active)),
        );

    let max_ms = u32::try_from(state.duration_ms.max(1)).unwrap_or(u32::MAX);
    let pos_ms = u32::try_from(state.position_ms.min(state.duration_ms.max(1))).unwrap_or(max_ms);

    let scrubber = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(
            text(format_duration_ms(state.position_ms))
                .size(11)
                .color(p.text_muted),
        )
        .push(
            slider(0..=max_ms, pos_ms, |v| Message::SeekToMs(u64::from(v)))
                .width(Length::Fill)
                .style(scrubber_slider_style(p)),
        )
        .push(
            text(format_duration_ms(state.duration_ms))
                .size(11)
                .color(p.text_muted),
        );

    let vol_icon = if state.volume_percent == 0 {
        icons::VOLUME_MUTE
    } else {
        icons::VOLUME
    };
    let volume = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fixed(128.0))
        .push(
            button(icons::icon(
                vol_icon,
                16.0,
                if state.volume_percent == 0 {
                    p.danger
                } else {
                    p.text_secondary
                },
            ))
            .on_press(Message::ToggleMute)
            .padding([4, 4])
            .style(ghost_button(p, false)),
        )
        .push(
            slider(0..=100, state.volume_percent, Message::VolumeChanged)
                .width(Length::Fill)
                .style(scrubber_slider_style(p)),
        );

    let next_sleep = match state.sleep_timer_remaining_secs {
        None => Some(15),
        Some(s) if s > 30 * 60 => None,
        Some(s) if s > 15 * 60 => Some(60),
        Some(_) => Some(30),
    };
    let sleep_btn = button(icons::icon(
        icons::MOON,
        14.0,
        if state.sleep_timer_remaining_secs.is_some() {
            p.accent
        } else {
            p.text_muted
        },
    ))
    .on_press(Message::SetSleepTimerMinutes(next_sleep))
    .padding([7, 6])
    .style(ghost_button(p, state.sleep_timer_remaining_secs.is_some()));

    let fullscreen_btn = button(icons::icon(
        if state.fullscreen_open {
            icons::MINIMIZE
        } else {
            icons::MAXIMIZE
        },
        15.0,
        if state.fullscreen_open {
            p.accent
        } else {
            p.text_secondary
        },
    ))
    .on_press(Message::ToggleFullscreen)
    .padding([7, 6])
    .style(ghost_button(p, state.fullscreen_open));

    let bar = Row::new()
        .padding([0, 14])
        .spacing(14)
        .align_y(Alignment::Center)
        .height(Length::Fixed(72.0))
        .width(Length::Fill)
        .push(now_playing)
        .push(transport)
        .push(scrubber)
        .push(volume)
        .push(sleep_btn)
        .push(fullscreen_btn);

    container(bar)
        .width(Length::Fill)
        .style(move |_| player_bar_surface(p))
        .into()
}
