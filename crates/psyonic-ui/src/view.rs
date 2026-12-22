#![allow(
    clippy::large_types_passed_by_value,
    clippy::too_many_lines,
    clippy::elidable_lifetime_names
)]
//! Pure-Rust `iced` view functions matching `Psysonic/psysonic`'s desktop layout and visual
//! language (Catppuccin Mocha default palette, crisp Lucide SVG icons, official `PsySonic` logo).

use iced::widget::{
    Column, Row, Space, button, container, image, scrollable, slider, text, text_input,
};
use iced::{Alignment, ContentFit, Element, Length};
use psyonic_core::{
    Album, ConnectionStatus, CoverArtId, PlaybackState, RepeatMode, SyncPhase, Track,
};

use crate::icons;
use crate::state::{AppState, Message, NavSection, QueueTab};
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

/// Formats milliseconds as `m:ss`.
#[must_use]
pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1_000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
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

/// Top-level `iced` view dispatching between Login and the main 4-region Psysonic shell.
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

    let center_content = Column::new()
        .push(topbar(state, p))
        .push(horizontal_divider(p))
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

fn login_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut card = Column::new()
        .spacing(14)
        .padding(34)
        .width(Length::Fixed(420.0))
        .push(
            container(icons::logo(180.0, p.accent))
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

/// Left sidebar (`216px`) matching `screenshot1.png`.
fn sidebar(state: &AppState, p: Palette) -> Element<'_, Message> {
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
            state.section == NavSection::Genres,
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
        .padding([18, 12])
        .spacing(6)
        .width(Length::Fixed(216.0))
        .height(Length::Fill)
        .push(
            container(icons::logo(128.0, p.accent))
                .padding([4, 10])
                .width(Length::Fill),
        )
        .push(Space::new().height(Length::Fixed(10.0)))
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
        .width(Length::Fixed(216.0))
        .height(Length::Fill)
        .style(move |_| sidebar_surface(p))
        .into()
}

fn section_caption<'a>(label: &'static str, p: Palette) -> Element<'a, Message> {
    container(text(label).size(10).color(p.text_muted))
        .padding([10, 12])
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
            .spacing(12)
            .align_y(Alignment::Center)
            .push(icons::icon(svg_data, 16.0, fg))
            .push(text(label).size(13).color(fg)),
    )
    .on_press(on_press)
    .padding([8, 12])
    .width(Length::Fill)
    .style(nav_item_button(p, active))
    .into()
}

/// Top navigation bar (`56px`) with history arrows, pill search input, and status/sync/queue.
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

    let bar = Row::new()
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
        )
        .push(Space::new().width(Length::Fixed(8.0)))
        .push(
            text_input("Search artists, albums, tracks…", &state.search_query)
                .on_input(Message::SearchQueryChanged)
                .padding([8, 16])
                .size(13)
                .width(Length::FillPortion(3))
                .style(pill_search_input_style(p)),
        )
        .push(Space::new().width(Length::FillPortion(2)))
        .push(
            container(
                Space::new()
                    .width(Length::Fixed(8.0))
                    .height(Length::Fixed(8.0)),
            )
            .style(move |_| status_dot_style(dot_color)),
        )
        .push(text(server_label).size(12).color(p.text_secondary))
        .push(if is_syncing(&state.sync_progress.phase) {
            format_pill(String::from("Syncing…"), p)
        } else {
            Space::new().width(Length::Fixed(0.0)).into()
        })
        .push(
            button(icons::icon(icons::REFRESH, 15.0, p.text_secondary))
                .on_press(Message::RefreshLibrary)
                .padding([7, 8])
                .style(ghost_button(p, false)),
        )
        .push(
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
        NavSection::Favorites => {
            let favs: Vec<Album> = state
                .all_albums
                .iter()
                .filter(|a| a.starred)
                .cloned()
                .collect();
            favorites_view(state, favs, p)
        }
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
        NavSection::Search => search_view(state, p),
        NavSection::Settings => settings_view(state, p),
    }
}

/// Mainstage (`screenshot1.png`): Hero spotlight banner + horizontal album rails + Discover Songs.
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

const fn is_syncing(phase: &SyncPhase) -> bool {
    matches!(
        phase,
        SyncPhase::FetchingArtists
            | SyncPhase::FetchingAlbums
            | SyncPhase::FetchingTracks
            | SyncPhase::Indexing
    )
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
    albums: &'a [Album],
    p: Palette,
) -> Element<'a, Message> {
    let mut col = Column::new()
        .spacing(16)
        .push(text(heading).size(24).color(p.text_primary))
        .push(
            text(format!("{} albums", albums.len()))
                .size(13)
                .color(p.text_muted),
        );

    if albums.is_empty() {
        return col
            .push(text("No albums found.").size(13).color(p.text_muted))
            .into();
    }

    let mut grid = Row::new().spacing(14);
    for (idx, album) in albums.iter().take(MAX_VISIBLE_ROWS).enumerate() {
        grid = grid.push(album_grid_card(state, album, p));
        if idx % 5 == 4 {
            col = col.push(grid);
            grid = Row::new().spacing(14);
        }
    }
    if !albums.is_empty() && !albums.len().is_multiple_of(5) {
        col = col.push(grid);
    }
    col.into()
}

fn tracks_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut col = Column::new()
        .spacing(12)
        .push(text("Tracks").size(24).color(p.text_primary))
        .push(
            text(format!("{} cached tracks", state.all_tracks.len()))
                .size(13)
                .color(p.text_muted),
        );
    for track in state.all_tracks.iter().take(MAX_VISIBLE_ROWS) {
        col = col.push(track_row(state, track, p));
    }
    col.into()
}

fn random_mix_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    Column::new()
        .spacing(16)
        .push(text("Random Mix").size(24).color(p.text_primary))
        .push(
            text("Start an instant shuffled mix from your cached library.")
                .size(13)
                .color(p.text_muted),
        )
        .push(
            button(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icons::SHUFFLE, 15.0, p.text_on_accent))
                    .push(text("Start Random Mix").size(13)),
            )
            .on_press(Message::PlayRandomMix)
            .padding([10, 22])
            .style(primary_pill_button(p)),
        )
        .push(
            text(format!("{} tracks available", state.all_tracks.len()))
                .size(12)
                .color(p.text_muted),
        )
        .into()
}

fn artists_grid_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut col = Column::new()
        .spacing(14)
        .push(text("Artists").size(24).color(p.text_primary))
        .push(
            text(format!("{} artists", state.artists.len()))
                .size(13)
                .color(p.text_muted),
        );

    for artist in state.artists.iter().take(MAX_VISIBLE_ROWS) {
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

    let mut meta = Row::new().spacing(8);
    if let Some(year) = album.and_then(|a| a.year) {
        meta = meta.push(format_pill(year.to_string(), p));
    }
    if let Some(genre) = album.and_then(|a| a.genre.as_ref()) {
        meta = meta.push(format_pill(genre.clone(), p));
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
                ),
        );

    let mut col = Column::new().spacing(18).push(header);
    for track in state.album_tracks.iter().take(MAX_VISIBLE_ROWS) {
        col = col.push(track_row(state, track, p));
    }
    col.into()
}

fn genres_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut genres: Vec<String> = state
        .all_albums
        .iter()
        .filter_map(|a| a.genre.clone())
        .filter(|g| !g.is_empty())
        .collect();
    genres.sort();
    genres.dedup();

    let mut col = Column::new()
        .spacing(14)
        .push(text("Genres").size(24).color(p.text_primary))
        .push(
            text(format!("{} genres", genres.len()))
                .size(13)
                .color(p.text_muted),
        );

    let mut chips = Row::new().spacing(8);
    for (idx, genre) in genres.into_iter().take(60).enumerate() {
        chips = chips.push(format_pill(genre, p));
        if idx % 6 == 5 {
            col = col.push(chips);
            chips = Row::new().spacing(8);
        }
    }
    col = col.push(chips);
    col.into()
}

fn favorites_view<'a>(
    state: &'a AppState,
    fav_albums: Vec<Album>,
    p: Palette,
) -> Element<'a, Message> {
    let mut col = Column::new()
        .spacing(14)
        .push(text("Favorites").size(24).color(p.text_primary));
    if fav_albums.is_empty() {
        return col
            .push(text("No starred albums yet.").size(13).color(p.text_muted))
            .into();
    }
    let mut grid = Row::new().spacing(14);
    for album in fav_albums.into_iter().take(20) {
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
            );
        grid = grid.push(
            button(content)
                .on_press(Message::OpenAlbumDetail(album.id))
                .padding(10)
                .style(album_card_button(p)),
        );
    }
    col = col.push(grid);
    col.into()
}

/// Playlists grid view (`screenshot4.png`).
fn playlists_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let mut col = Column::new()
        .spacing(16)
        .push(text("Playlists").size(24).color(p.text_primary))
        .push(
            text(format!("{} playlists", state.playlists.len()))
                .size(13)
                .color(p.text_muted),
        );

    if state.playlists.is_empty() {
        return col
            .push(
                text("No playlists synced from server yet.")
                    .size(13)
                    .color(p.text_muted),
            )
            .into();
    }

    let mut grid = Row::new().spacing(14);
    for (idx, pl) in state.playlists.iter().take(MAX_VISIBLE_ROWS).enumerate() {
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
                text(format!("{} tracks", pl.track_count))
                    .size(11)
                    .color(p.text_muted),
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
    if !state.playlists.len().is_multiple_of(4) {
        col = col.push(grid);
    }

    if !state.playlist_tracks.is_empty() {
        col = col.push(horizontal_divider(p)).push(
            Row::new()
                .align_y(Alignment::Center)
                .push(
                    text("Selected Playlist Tracks")
                        .size(16)
                        .width(Length::Fill),
                )
                .push(
                    button(
                        Row::new()
                            .spacing(6)
                            .align_y(Alignment::Center)
                            .push(icons::icon(icons::PLAY, 12.0, p.text_on_accent))
                            .push(text("Play All").size(12)),
                    )
                    .on_press(Message::PlayPlaylistTracks)
                    .padding([7, 16])
                    .style(primary_pill_button(p)),
                ),
        );
        for track in state.playlist_tracks.iter().take(MAX_VISIBLE_ROWS) {
            col = col.push(track_row(state, track, p));
        }
    }
    col.into()
}

/// Centered Now Playing showcase (`screenshot3.png`).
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

fn statistics_view<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    Column::new()
        .spacing(16)
        .push(text("Statistics").size(24).color(p.text_primary))
        .push(
            Row::new()
                .spacing(14)
                .push(stat_card("Artists", state.artists.len(), p))
                .push(stat_card("Albums", state.all_albums.len(), p))
                .push(stat_card("Tracks", state.all_tracks.len(), p))
                .push(stat_card("Playlists", state.playlists.len(), p)),
        )
        .into()
}

fn stat_card<'a>(label: &'static str, count: usize, p: Palette) -> Element<'a, Message> {
    container(
        Column::new()
            .spacing(6)
            .push(text(count.to_string()).size(28).color(p.accent))
            .push(text(label).size(12).color(p.text_muted)),
    )
    .padding([18, 22])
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
    let mut theme_row = Row::new().spacing(10);
    for t in PsyonicTheme::all() {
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
        theme_row = theme_row.push(if active {
            btn.style(primary_pill_button(p))
        } else {
            btn.style(secondary_pill_button(p))
        });
    }

    Column::new()
        .spacing(20)
        .push(text("Settings").size(24).color(p.text_primary))
        .push(
            container(
                Column::new()
                    .spacing(12)
                    .push(text("Appearance").size(16).color(p.text_primary))
                    .push(theme_row),
            )
            .padding(20)
            .width(Length::Fill)
            .style(move |_| card_surface(p)),
        )
        .push(
            container(
                Column::new()
                    .spacing(12)
                    .push(text("Server Connection").size(16).color(p.text_primary))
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
    let num = track
        .track_number
        .map_or_else(|| String::from("·"), |n| n.to_string());
    let title_color = if is_playing { p.accent } else { p.text_primary };

    Row::new()
        .spacing(8)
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
            button(icons::icon(icons::PLUS, 14.0, p.text_muted))
                .on_press(Message::EnqueueTrack(track.id.clone()))
                .padding([6, 8])
                .style(ghost_button(p, false)),
        )
        .into()
}

/// Right-hand Queue drawer (`300px`) matching `screenshot1.png`:
/// codec strip, Now Playing card, icon toolbar, Next Tracks, bottom `Queue | Lyrics | Info` tabs.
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

    let header = Row::new()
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
        );

    let body: Element<'_, Message> = match state.queue_tab {
        QueueTab::Queue => queue_tab_body(state, p),
        QueueTab::Lyrics => lyrics_tab_body(state, p),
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

    let col = Column::new()
        .width(Length::Fixed(300.0))
        .height(Length::Fill)
        .push(header)
        .push(horizontal_divider(p))
        .push(
            scrollable(container(body).padding([12, 12]).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .push(horizontal_divider(p))
        .push(tabs);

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
    let mut col = Column::new().spacing(10);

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
    for (idx, item) in state
        .queue
        .items()
        .iter()
        .take(MAX_VISIBLE_ROWS)
        .enumerate()
    {
        let is_current = current_idx == Some(idx);
        if is_current {
            continue;
        }
        col = col.push(
            Row::new()
                .spacing(4)
                .align_y(Alignment::Center)
                .push(
                    button(
                        Column::new()
                            .spacing(2)
                            .width(Length::Fill)
                            .push(
                                text(truncate_chars(&item.title, 24))
                                    .size(12)
                                    .color(p.text_primary),
                            )
                            .push(
                                text(truncate_chars(&item.artist_name, 26))
                                    .size(11)
                                    .color(p.text_muted),
                            ),
                    )
                    .on_press(Message::SelectQueueItem(idx))
                    .padding([6, 8])
                    .width(Length::Fill)
                    .style(track_row_button(p, false)),
                )
                .push(
                    button(icons::icon(icons::CLOSE, 12.0, p.text_muted))
                        .on_press(Message::RemoveQueueItem(idx))
                        .padding([4, 6])
                        .style(ghost_button(p, false)),
                ),
        );
    }
    col.into()
}

fn lyrics_tab_body<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    if let Some(ref lyrics) = state.active_lyrics {
        text(lyrics).size(13).color(p.text_secondary).into()
    } else {
        text("No lyrics available for the current track.")
            .size(12)
            .color(p.text_muted)
            .into()
    }
}

fn info_tab_body<'a>(state: &'a AppState, p: Palette) -> Element<'a, Message> {
    let Some(track) = state.active_track() else {
        return text("Play a track to inspect audio details.")
            .size(12)
            .color(p.text_muted)
            .into();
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

/// Single-row `72px` bottom player bar matching `screenshot1.png`:
/// `[48x48 cover + title/artist] [heart stop prev ●play next repeat shuffle] [0:22 ━━━ 6:02] [vol]`
fn player_bar(state: &AppState, p: Palette) -> Element<'_, Message> {
    let active_track = state.active_track();
    let (title, artist, cover_id) = active_track.map_or_else(
        || ("Nothing playing", "Select a track", None),
        |t| {
            (
                t.title.as_str(),
                t.artist_name.as_str(),
                t.cover_art_id.as_ref(),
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
                        text(truncate_chars(title, 22))
                            .size(13)
                            .color(p.text_primary),
                    )
                    .push(
                        text(truncate_chars(artist, 24))
                            .size(11)
                            .color(p.text_muted),
                    ),
            ),
    )
    .on_press(Message::SelectSection(NavSection::NowPlaying))
    .padding(4)
    .width(Length::Fixed(248.0))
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

    let transport = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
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
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fixed(130.0))
        .push(icons::icon(vol_icon, 16.0, p.text_secondary))
        .push(
            slider(0..=100, state.volume_percent, Message::VolumeChanged)
                .width(Length::Fill)
                .style(scrubber_slider_style(p)),
        );

    let bar = Row::new()
        .padding([0, 18])
        .spacing(20)
        .align_y(Alignment::Center)
        .height(Length::Fixed(72.0))
        .width(Length::Fill)
        .push(now_playing)
        .push(transport)
        .push(scrubber)
        .push(volume);

    container(bar)
        .width(Length::Fill)
        .style(move |_| player_bar_surface(p))
        .into()
}
