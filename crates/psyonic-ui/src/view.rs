//! Faithful pure-Rust rewrite of Psysonic's desktop layout using `iced 0.14` custom styles.
#![allow(clippy::large_types_passed_by_value)]

use iced::widget::{
    Column, Row, button, column, container, image, row, scrollable, slider, space, text, text_input,
};
use iced::{Alignment, Element, Length, Padding};
use psyonic_core::{
    Album, Artist, ConnectionStatus, CoverArtId, PlaybackState, RepeatMode, SyncPhase, Track,
};

use crate::state::{AppState, Message, NavSection};
use crate::theme::{self, Palette, PsyonicTheme};

/// Maximum number of rows/cards rendered per scrollable pane to keep frame times bounded on
/// 50,000+ track libraries.
pub const MAX_VISIBLE_ROWS: usize = 250;

/// Formats a duration in milliseconds as `m:ss` (or `h:mm:ss` for tracks >= 1 hour).
#[must_use]
pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1_000;
    let secs = total_secs % 60;
    let mins = (total_secs / 60) % 60;
    let hours = total_secs / 3_600;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

/// Renders either the centered Psysonic login screen or the full 3-zone desktop shell.
#[must_use]
pub fn view(state: &AppState) -> Element<'_, Message> {
    let p = state.theme.palette();
    if state.should_show_login() {
        return login_view(state, p);
    }

    let left = sidebar(state, p);
    let center = column![topbar(state, p), h_divider(p), main_area(state, p)]
        .width(Length::Fill)
        .height(Length::Fill);

    let mut upper = row![left, v_divider(p), center].height(Length::Fill);
    if state.queue_panel_open {
        upper = upper.push(v_divider(p)).push(queue_panel(state, p));
    }

    let player = player_bar(state, p);
    let shell = column![upper, h_divider(p), player]
        .width(Length::Fill)
        .height(Length::Fill);

    container(shell)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| theme::app_bg(p))
        .into()
}

fn h_divider(p: Palette) -> Element<'static, Message> {
    container(space())
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(move |_| theme::divider_style(p))
        .into()
}

fn v_divider(p: Palette) -> Element<'static, Message> {
    container(space())
        .width(Length::Fixed(1.0))
        .height(Length::Fill)
        .style(move |_| theme::divider_style(p))
        .into()
}

fn cover_thumb<'a>(
    state: &'a AppState,
    p: Palette,
    cover_id: Option<&CoverArtId>,
    size: f32,
    radius: f32,
) -> Element<'a, Message> {
    if let Some(cid) = cover_id
        && let Some(handle) = state.cover_art_handles.get(cid)
    {
        return container(
            image(handle.clone())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size)),
        )
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .clip(true)
        .style(move |_| container::Style {
            border: iced::Border {
                radius: radius.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .into();
    }

    container(text("♪").size((size * 0.34).max(14.0)).color(p.text_muted))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| theme::cover_placeholder(p, radius))
        .into()
}

fn login_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let mut theme_row = Row::new().spacing(6).align_y(Alignment::Center);
    for t in PsyonicTheme::all() {
        let active = state.theme == t;
        theme_row = theme_row.push(
            button(text(t.label()).size(11))
                .padding([5, 10])
                .style(theme::ghost_button(p, active))
                .on_press(Message::SelectTheme(t)),
        );
    }

    let form = &state.server_form;
    let connect_label = if matches!(state.connection, ConnectionStatus::Connecting) {
        "Connecting..."
    } else {
        "Connect & Sync"
    };

    let mut card_col = column![
        column![
            text("PSYONIC").size(34).color(p.accent),
            text("Native desktop client for Navidrome & OpenSubsonic")
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4)
        .align_x(Alignment::Center)
        .width(Length::Fill),
        space().height(8),
        text_input("Display Name (e.g. Home Navidrome)", &form.name)
            .on_input(Message::ServerNameChanged)
            .padding(11)
            .size(14)
            .style(theme::input_style(p)),
        text_input("Server URL (https://music.example.com)", &form.base_url)
            .on_input(Message::ServerUrlChanged)
            .padding(11)
            .size(14)
            .style(theme::input_style(p)),
        text_input("Username", &form.username)
            .on_input(Message::ServerUsernameChanged)
            .padding(11)
            .size(14)
            .style(theme::input_style(p)),
        text_input("Password", &form.password)
            .secure(true)
            .on_input(Message::ServerPasswordChanged)
            .padding(11)
            .size(14)
            .style(theme::input_style(p)),
        button(
            container(text(connect_label).size(14))
                .width(Length::Fill)
                .align_x(Alignment::Center),
        )
        .padding([12, 18])
        .width(Length::Fill)
        .style(theme::primary_pill_button(p))
        .on_press(Message::SubmitServerConnect),
        text("Passwords are stored exclusively in your OS keyring.")
            .size(11)
            .color(p.text_muted),
    ]
    .spacing(12);

    if let Some(ref err) = state.error_banner {
        card_col = card_col.push(
            container(text(err).size(12).color(p.danger))
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_| theme::error_banner_surface(p)),
        );
    }

    let card = container(card_col)
        .width(Length::Fixed(460.0))
        .padding(32)
        .style(move |_| theme::login_card_surface(p));

    let page = column![
        row![space::horizontal(), theme_row].padding([16, 20]),
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    ];

    container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| theme::app_bg(p))
        .into()
}

#[allow(clippy::too_many_lines)]
fn sidebar(state: &AppState, p: Palette) -> Element<'_, Message> {
    let brand = container(
        row![
            text("PSYONIC").size(19).color(p.accent),
            space::horizontal(),
            container(text("RUST").size(10).color(p.accent))
                .padding([2, 6])
                .style(move |_| theme::pill_badge(p)),
        ]
        .align_y(Alignment::Center),
    )
    .height(Length::Fixed(64.0))
    .padding([0, 18])
    .align_y(Alignment::Center);

    let nav_btn = |label: String, section: NavSection, active: bool| {
        button(text(label).size(14))
            .width(Length::Fill)
            .padding([9, 12])
            .style(theme::nav_item_button(p, active))
            .on_press(Message::SelectSection(section))
    };

    let album_active = matches!(
        state.section,
        NavSection::Albums | NavSection::AlbumDetail(_)
    );
    let artist_active = matches!(
        state.section,
        NavSection::Artists | NavSection::ArtistDetail(_)
    );

    let nav = column![
        container(text("DISCOVER").size(10).color(p.text_muted)).padding([10, 12]),
        nav_btn(
            String::from("Home"),
            NavSection::Home,
            state.section == NavSection::Home
        ),
        nav_btn(
            format!("Albums  ({})", state.all_albums.len()),
            NavSection::Albums,
            album_active
        ),
        nav_btn(
            format!("Artists  ({})", state.artists.len()),
            NavSection::Artists,
            artist_active
        ),
        nav_btn(
            format!("Playlists  ({})", state.playlists.len()),
            NavSection::Playlists,
            state.section == NavSection::Playlists
        ),
        space().height(12),
        container(text("SYSTEM").size(10).color(p.text_muted)).padding([6, 12]),
        nav_btn(
            String::from("Settings"),
            NavSection::Settings,
            state.section == NavSection::Settings
        ),
    ]
    .spacing(3)
    .padding([8, 10]);

    let (dot_color, status_text) = match &state.connection {
        ConnectionStatus::Connected => (p.positive, "Connected"),
        ConnectionStatus::Connecting => (p.warning, "Connecting..."),
        ConnectionStatus::AuthFailed => (p.danger, "Auth failed"),
        ConnectionStatus::Unreachable(_) => (p.warning, "Offline mode"),
        ConnectionStatus::Disconnected => (p.text_muted, "Disconnected"),
    };

    let server_name = if state.server_form.name.is_empty() {
        "No server"
    } else {
        state.server_form.name.as_str()
    };

    let footer = container(
        column![
            row![
                container(space())
                    .width(8)
                    .height(8)
                    .style(move |_| theme::status_dot_style(dot_color)),
                text(status_text).size(12).color(p.text_secondary),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(server_name).size(12).color(p.text_muted),
            button(
                container(text("Sync Library").size(12))
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .padding([7, 12])
            .width(Length::Fill)
            .style(theme::secondary_pill_button(p))
            .on_press(Message::RefreshLibrary),
        ]
        .spacing(8),
    )
    .padding(14);

    container(column![
        brand,
        h_divider(p),
        scrollable(nav).height(Length::Fill),
        h_divider(p),
        footer,
    ])
    .width(Length::Fixed(220.0))
    .height(Length::Fill)
    .style(move |_| theme::sidebar_surface(p))
    .into()
}

fn topbar(state: &AppState, p: Palette) -> Element<'_, Message> {
    let back_btn = button(text("←").size(16))
        .padding([6, 10])
        .style(theme::ghost_button(p, false))
        .on_press(Message::NavigateBack);
    let fwd_btn = button(text("→").size(16))
        .padding([6, 10])
        .style(theme::ghost_button(p, false))
        .on_press(Message::NavigateForward);

    let search = text_input("Search artists, albums, tracks...", &state.search_query)
        .on_input(Message::SearchQueryChanged)
        .padding([8, 14])
        .size(13)
        .width(Length::Fixed(380.0))
        .style(theme::input_style(p));

    let sync_text = match &state.sync_progress.phase {
        SyncPhase::Idle => String::new(),
        SyncPhase::FetchingArtists => String::from("Syncing artists..."),
        SyncPhase::FetchingAlbums => String::from("Syncing albums..."),
        SyncPhase::FetchingTracks => String::from("Syncing tracks..."),
        SyncPhase::Indexing => String::from("Indexing..."),
        SyncPhase::Completed => format!("{} tracks indexed", state.sync_progress.processed),
        SyncPhase::Failed(_) => String::from("Sync failed"),
    };

    let queue_btn = button(text(format!("Queue ({})", state.queue.len())).size(12))
        .padding([7, 14])
        .style(theme::ghost_button(p, state.queue_panel_open))
        .on_press(Message::ToggleQueuePanel);

    container(
        row![
            back_btn,
            fwd_btn,
            space().width(10),
            search,
            space::horizontal(),
            text(sync_text).size(12).color(p.text_muted),
            queue_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .height(Length::Fixed(64.0))
    .padding([0, 20])
    .align_y(Alignment::Center)
    .style(move |_| theme::topbar_surface(p))
    .into()
}

fn main_area(state: &AppState, p: Palette) -> Element<'_, Message> {
    let mut content = Column::new().spacing(18).padding(24);

    if let Some(ref err) = state.error_banner {
        content = content.push(
            container(
                row![
                    text(err).size(13).color(p.danger),
                    space::horizontal(),
                    button(text("Dismiss").size(12))
                        .padding([4, 10])
                        .style(theme::ghost_button(p, false))
                        .on_press(Message::BannerError(None)),
                ]
                .align_y(Alignment::Center),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(move |_| theme::error_banner_surface(p)),
        );
    }

    let page: Element<'_, Message> = match &state.section {
        NavSection::Home => home_view(state, p),
        NavSection::Albums => albums_view(state, p),
        NavSection::AlbumDetail(id) => album_detail_view(state, p, id.as_str()),
        NavSection::Artists => artists_view(state, p),
        NavSection::ArtistDetail(id) => artist_detail_view(state, p, id.as_str()),
        NavSection::Playlists => playlists_view(state, p),
        NavSection::Search => search_view(state, p),
        NavSection::Settings => settings_view(state, p),
    };

    content = content.push(page);
    scrollable(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn home_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let mut col = Column::new().spacing(24);

    if let Some(featured) = state.all_albums.first() {
        let mut meta_pills = Row::new().spacing(8);
        if let Some(year) = featured.year {
            meta_pills = meta_pills.push(
                container(text(year.to_string()).size(11).color(p.accent))
                    .padding([3, 8])
                    .style(move |_| theme::pill_badge(p)),
            );
        }
        if let Some(ref genre) = featured.genre {
            meta_pills = meta_pills.push(
                container(text(genre).size(11).color(p.accent))
                    .padding([3, 8])
                    .style(move |_| theme::pill_badge(p)),
            );
        }

        let hero = container(
            row![
                cover_thumb(state, p, featured.cover_art_id.as_ref(), 148.0, 12.0),
                column![
                    text("FEATURED ALBUM").size(11).color(p.accent),
                    text(&featured.title).size(26).color(p.text_primary),
                    text(&featured.artist_name).size(15).color(p.text_secondary),
                    meta_pills,
                    space().height(6),
                    row![
                        button(text("Open Album").size(13))
                            .padding([9, 20])
                            .style(theme::primary_pill_button(p))
                            .on_press(Message::OpenAlbumDetail(featured.id.clone())),
                        button(text("View Artist").size(13))
                            .padding([9, 18])
                            .style(theme::secondary_pill_button(p))
                            .on_press(Message::SelectSection(NavSection::Artists)),
                    ]
                    .spacing(10),
                ]
                .spacing(6),
            ]
            .spacing(22)
            .align_y(Alignment::Center),
        )
        .padding(22)
        .width(Length::Fill)
        .style(move |_| theme::hero_surface(p));

        col = col.push(hero);
    } else {
        col = col.push(
            container(
                column![
                    text("Welcome to Psyonic").size(24).color(p.text_primary),
                    text("Click Sync Library in the sidebar to index your Navidrome collection.")
                        .size(14)
                        .color(p.text_muted),
                    button(text("Sync Now").size(13))
                        .padding([9, 20])
                        .style(theme::primary_pill_button(p))
                        .on_press(Message::RefreshLibrary),
                ]
                .spacing(10),
            )
            .padding(28)
            .width(Length::Fill)
            .style(move |_| theme::hero_surface(p)),
        );
    }

    if !state.all_albums.is_empty() {
        col = col.push(section_header("Albums", NavSection::Albums, p));
        col = col.push(album_grid(state, p, &state.all_albums, 16));
    }

    if !state.artists.is_empty() {
        col = col.push(section_header("Artists", NavSection::Artists, p));
        col = col.push(artist_grid(p, &state.artists, 12));
    }

    col.into()
}

fn section_header(title: &str, target: NavSection, p: Palette) -> Element<'_, Message> {
    row![
        text(title).size(19).color(p.text_primary),
        space::horizontal(),
        button(text("See all →").size(12))
            .padding([4, 10])
            .style(theme::ghost_button(p, false))
            .on_press(Message::SelectSection(target)),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn albums_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let source = if state.all_albums.is_empty() {
        &state.albums
    } else {
        &state.all_albums
    };
    column![
        text(format!("Albums ({})", source.len()))
            .size(24)
            .color(p.text_primary),
        album_grid(state, p, source, MAX_VISIBLE_ROWS),
    ]
    .spacing(18)
    .into()
}

fn album_grid<'a>(
    state: &'a AppState,
    p: Palette,
    albums: &'a [Album],
    limit: usize,
) -> Element<'a, Message> {
    let mut grid = Column::new().spacing(14);
    let visible: Vec<&Album> = albums.iter().take(limit).collect();

    for chunk in visible.chunks(4) {
        let mut r = Row::new().spacing(14);
        for album in chunk {
            let sub = album.year.map_or_else(
                || album.artist_name.clone(),
                |y| format!("{} · {y}", album.artist_name),
            );
            let card = button(
                column![
                    cover_thumb(state, p, album.cover_art_id.as_ref(), 156.0, 10.0),
                    column![
                        text(&album.title).size(14).color(p.text_primary),
                        text(sub).size(12).color(p.text_muted),
                    ]
                    .spacing(2)
                    .padding([8, 2]),
                ]
                .spacing(2)
                .width(Length::Fill),
            )
            .padding(10)
            .width(Length::FillPortion(1))
            .style(theme::album_card_button(p))
            .on_press(Message::OpenAlbumDetail(album.id.clone()));
            r = r.push(card);
        }
        for _ in chunk.len()..4 {
            r = r.push(space().width(Length::FillPortion(1)));
        }
        grid = grid.push(r);
    }

    grid.into()
}

fn artists_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    column![
        text(format!("Artists ({})", state.artists.len()))
            .size(24)
            .color(p.text_primary),
        artist_grid(p, &state.artists, MAX_VISIBLE_ROWS),
    ]
    .spacing(18)
    .into()
}

fn artist_grid(p: Palette, artists: &[Artist], limit: usize) -> Element<'_, Message> {
    let mut grid = Column::new().spacing(12);
    let visible: Vec<&Artist> = artists.iter().take(limit).collect();

    for chunk in visible.chunks(4) {
        let mut r = Row::new().spacing(12);
        for artist in chunk {
            let count_label = artist
                .album_count
                .map_or_else(String::new, |c| format!("{c} albums"));
            let card = button(
                column![
                    text(&artist.name).size(14).color(p.text_primary),
                    text(count_label).size(12).color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
            )
            .padding([14, 16])
            .width(Length::FillPortion(1))
            .style(theme::album_card_button(p))
            .on_press(Message::OpenArtistDetail(artist.id.clone()));
            r = r.push(card);
        }
        for _ in chunk.len()..4 {
            r = r.push(space().width(Length::FillPortion(1)));
        }
        grid = grid.push(r);
    }

    grid.into()
}

fn album_detail_view<'a>(state: &'a AppState, p: Palette, album_id: &str) -> Element<'a, Message> {
    let album = state
        .all_albums
        .iter()
        .chain(state.albums.iter())
        .chain(state.search_results.albums.iter())
        .find(|a| a.id.as_str() == album_id);

    let (title, artist_name, artist_id, cover_id, year, genre) =
        album.map_or(("Album", "", None, None, None, None), |a| {
            (
                a.title.as_str(),
                a.artist_name.as_str(),
                a.artist_id.clone(),
                a.cover_art_id.as_ref(),
                a.year,
                a.genre.as_deref(),
            )
        });

    let mut pills = Row::new().spacing(8);
    if let Some(y) = year {
        pills = pills.push(
            container(text(y.to_string()).size(11).color(p.accent))
                .padding([3, 8])
                .style(move |_| theme::pill_badge(p)),
        );
    }
    if let Some(g) = genre {
        pills = pills.push(
            container(text(g).size(11).color(p.accent))
                .padding([3, 8])
                .style(move |_| theme::pill_badge(p)),
        );
    }
    pills = pills.push(
        container(
            text(format!("{} tracks", state.album_tracks.len()))
                .size(11)
                .color(p.accent),
        )
        .padding([3, 8])
        .style(move |_| theme::pill_badge(p)),
    );

    let artist_elem: Element<'a, Message> = if let Some(aid) = artist_id {
        button(text(artist_name).size(15).color(p.text_secondary))
            .padding([2, 0])
            .style(theme::ghost_button(p, false))
            .on_press(Message::OpenArtistDetail(aid))
            .into()
    } else {
        text(artist_name).size(15).color(p.text_secondary).into()
    };

    let header = container(
        row![
            cover_thumb(state, p, cover_id, 172.0, 12.0),
            column![
                text("ALBUM").size(11).color(p.accent),
                text(title).size(26).color(p.text_primary),
                artist_elem,
                pills,
                space().height(6),
                button(text("▶  Play Album").size(13))
                    .padding([10, 22])
                    .style(theme::primary_pill_button(p))
                    .on_press(Message::PlayAlbumTracks),
            ]
            .spacing(6),
        ]
        .spacing(22)
        .align_y(Alignment::Center),
    )
    .padding(20)
    .width(Length::Fill)
    .style(move |_| theme::hero_surface(p));

    column![header, tracklist_table(state, p, &state.album_tracks)]
        .spacing(18)
        .into()
}

fn artist_detail_view<'a>(
    state: &'a AppState,
    p: Palette,
    artist_id: &str,
) -> Element<'a, Message> {
    let artist_name = state
        .artists
        .iter()
        .find(|a| a.id.as_str() == artist_id)
        .map_or("Artist", |a| a.name.as_str());

    let header = container(
        column![
            text("ARTIST").size(11).color(p.accent),
            text(artist_name).size(28).color(p.text_primary),
            text(format!("{} albums", state.albums.len()))
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4),
    )
    .padding(22)
    .width(Length::Fill)
    .style(move |_| theme::hero_surface(p));

    column![
        header,
        album_grid(state, p, &state.albums, MAX_VISIBLE_ROWS)
    ]
    .spacing(18)
    .into()
}

fn playlists_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let mut left = Column::new().spacing(6).width(Length::Fixed(240.0));
    left = left.push(text("Playlists").size(20).color(p.text_primary));
    if state.playlists.is_empty() {
        left = left.push(
            text("No playlists synced yet.")
                .size(13)
                .color(p.text_muted),
        );
    }
    for pl in &state.playlists {
        let active = state.selected_playlist.as_ref() == Some(&pl.id);
        left = left.push(
            button(
                column![
                    text(&pl.name).size(14),
                    text(format!("{} tracks", pl.track_count))
                        .size(11)
                        .color(p.text_muted),
                ]
                .spacing(2),
            )
            .padding([9, 12])
            .width(Length::Fill)
            .style(theme::nav_item_button(p, active))
            .on_press(Message::PlaylistSelected(pl.id.clone())),
        );
    }

    let right = column![
        row![
            text("Tracks").size(18).color(p.text_primary),
            space::horizontal(),
            button(text("▶  Play Playlist").size(12))
                .padding([8, 18])
                .style(theme::primary_pill_button(p))
                .on_press(Message::PlayPlaylistTracks),
        ]
        .align_y(Alignment::Center),
        tracklist_table(state, p, &state.playlist_tracks),
    ]
    .spacing(14)
    .width(Length::Fill);

    row![left, right].spacing(20).into()
}

fn search_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let mut col = Column::new().spacing(20);
    col = col.push(
        text(if state.search_query.is_empty() {
            String::from("Search your library")
        } else {
            format!("Results for \"{}\"", state.search_query)
        })
        .size(22)
        .color(p.text_primary),
    );

    if !state.search_results.artists.is_empty() {
        col = col.push(text("Artists").size(16).color(p.text_secondary));
        col = col.push(artist_grid(p, &state.search_results.artists, 12));
    }
    if !state.search_results.albums.is_empty() {
        col = col.push(text("Albums").size(16).color(p.text_secondary));
        col = col.push(album_grid(state, p, &state.search_results.albums, 12));
    }
    if !state.search_results.tracks.is_empty() {
        col = col.push(text("Tracks").size(16).color(p.text_secondary));
        col = col.push(tracklist_table(state, p, &state.search_results.tracks));
    }
    if !state.search_query.is_empty() && state.search_results.is_empty() {
        col = col.push(
            text("No matching items found.")
                .size(14)
                .color(p.text_muted),
        );
    }
    col.into()
}

fn tracklist_table<'a>(
    state: &'a AppState,
    p: Palette,
    tracks: &'a [Track],
) -> Element<'a, Message> {
    let mut col = Column::new().spacing(2);
    let header = row![
        container(text("#").size(11).color(p.text_muted)).width(Length::Fixed(34.0)),
        text("TITLE")
            .size(11)
            .color(p.text_muted)
            .width(Length::Fill),
        container(text("FORMAT").size(11).color(p.text_muted)).width(Length::Fixed(72.0)),
        container(text("TIME").size(11).color(p.text_muted))
            .width(Length::Fixed(58.0))
            .align_x(Alignment::End),
        space().width(Length::Fixed(92.0)),
    ]
    .padding(Padding {
        top: 0.0,
        right: 12.0,
        bottom: 6.0,
        left: 12.0,
    })
    .align_y(Alignment::Center);

    col = col.push(header);
    col = col.push(h_divider(p));

    for (idx, track) in tracks.iter().take(MAX_VISIBLE_ROWS).enumerate() {
        let is_playing = state.active_track_id.as_ref() == Some(&track.id);
        let num = track
            .track_number
            .map_or_else(|| (idx + 1).to_string(), |n| n.to_string());
        let fmt_label = track
            .suffix
            .as_deref()
            .map_or_else(String::new, str::to_ascii_uppercase);

        let index_label = if is_playing { String::from("▶") } else { num };

        let row_btn = button(
            row![
                container(text(index_label).size(12).color(if is_playing {
                    p.accent
                } else {
                    p.text_muted
                }))
                .width(Length::Fixed(34.0)),
                column![
                    text(&track.title).size(13).color(if is_playing {
                        p.accent
                    } else {
                        p.text_primary
                    }),
                    text(&track.artist_name).size(11).color(p.text_muted),
                ]
                .width(Length::Fill),
                container(if fmt_label.is_empty() {
                    Element::from(space())
                } else {
                    container(text(fmt_label).size(10).color(p.accent))
                        .padding([2, 6])
                        .style(move |_| theme::pill_badge(p))
                        .into()
                })
                .width(Length::Fixed(72.0)),
                container(
                    text(format_duration_ms(track.duration_ms))
                        .size(12)
                        .color(p.text_muted)
                )
                .width(Length::Fixed(58.0))
                .align_x(Alignment::End),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(theme::track_row_button(p, is_playing))
        .on_press(Message::PlayTrack(track.id.clone()));

        col = col.push(
            row![
                row_btn,
                button(text("Next").size(11))
                    .padding([5, 8])
                    .style(theme::ghost_button(p, false))
                    .on_press(Message::PlayNextTrack(track.id.clone())),
                button(text("+Q").size(11))
                    .padding([5, 8])
                    .style(theme::ghost_button(p, false))
                    .on_press(Message::EnqueueTrack(track.id.clone())),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }

    col.into()
}

fn settings_view(state: &AppState, p: Palette) -> Element<'_, Message> {
    let mut theme_cards = Row::new().spacing(12);
    for t in PsyonicTheme::all() {
        let tp = t.palette();
        let active = state.theme == t;
        theme_cards = theme_cards.push(
            button(
                column![
                    row![
                        container(space())
                            .width(18)
                            .height(18)
                            .style(move |_| theme::swatch_style(tp.bg_app)),
                        container(space())
                            .width(18)
                            .height(18)
                            .style(move |_| theme::swatch_style(tp.accent)),
                        container(space())
                            .width(18)
                            .height(18)
                            .style(move |_| theme::swatch_style(tp.accent_2)),
                    ]
                    .spacing(6),
                    text(t.label())
                        .size(13)
                        .color(if active { p.accent } else { p.text_primary }),
                ]
                .spacing(10),
            )
            .padding(14)
            .style(theme::nav_item_button(p, active))
            .on_press(Message::SelectTheme(t)),
        );
    }

    let appearance = container(
        column![
            text("Appearance").size(18).color(p.text_primary),
            text("Official Psysonic color themes.")
                .size(12)
                .color(p.text_muted),
            theme_cards,
        ]
        .spacing(12),
    )
    .padding(22)
    .width(Length::Fill)
    .max_width(640)
    .style(move |_| theme::card_surface(p));

    let form = &state.server_form;
    let server = container(
        column![
            text("Server Connection").size(18).color(p.text_primary),
            text("Credentials are stored exclusively in your operating system keyring.")
                .size(12)
                .color(p.text_muted),
            text_input("Display Name (e.g. Home Navidrome)", &form.name)
                .on_input(Message::ServerNameChanged)
                .padding(10)
                .style(theme::input_style(p)),
            text_input("Server URL (https://music.example.com)", &form.base_url)
                .on_input(Message::ServerUrlChanged)
                .padding(10)
                .style(theme::input_style(p)),
            text_input("Username", &form.username)
                .on_input(Message::ServerUsernameChanged)
                .padding(10)
                .style(theme::input_style(p)),
            text_input("Password", &form.password)
                .secure(true)
                .on_input(Message::ServerPasswordChanged)
                .padding(10)
                .style(theme::input_style(p)),
            button(text("Connect & Save").size(13))
                .padding([10, 22])
                .style(theme::primary_pill_button(p))
                .on_press(Message::SubmitServerConnect),
        ]
        .spacing(10),
    )
    .padding(22)
    .width(Length::Fill)
    .max_width(640)
    .style(move |_| theme::card_surface(p));

    column![
        text("Settings").size(24).color(p.text_primary),
        appearance,
        server,
    ]
    .spacing(18)
    .into()
}

fn queue_panel(state: &AppState, p: Palette) -> Element<'_, Message> {
    let header = container(
        row![
            text(format!("Queue ({})", state.queue.len()))
                .size(14)
                .color(p.text_primary),
            space::horizontal(),
            button(text("Clear").size(11))
                .padding([4, 10])
                .style(theme::ghost_button(p, false))
                .on_press(Message::ClearQueue),
        ]
        .align_y(Alignment::Center),
    )
    .height(Length::Fixed(64.0))
    .padding([0, 16])
    .align_y(Alignment::Center);

    let mut list = Column::new().spacing(4).padding([10, 10]);

    if let Some(current) = state.queue.current() {
        list = list.push(text("NOW PLAYING").size(10).color(p.text_muted));
        list = list.push(
            container(
                row![
                    cover_thumb(state, p, current.cover_art_id.as_ref(), 42.0, 6.0),
                    column![
                        text(&current.title).size(13).color(p.accent),
                        text(&current.artist_name).size(11).color(p.text_muted),
                    ]
                    .spacing(2),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding(8)
            .width(Length::Fill)
            .style(move |_| theme::card_surface(p)),
        );
        list = list.push(space().height(8));
    }

    list = list.push(text("UP NEXT").size(10).color(p.text_muted));
    if state.queue.is_empty() {
        list = list.push(text("Queue is empty").size(12).color(p.text_muted));
    } else {
        for (idx, item) in state.queue.items().iter().enumerate() {
            let active = state.queue.current_index() == Some(idx);
            list = list.push(
                row![
                    button(
                        column![
                            text(&item.title).size(12).color(if active {
                                p.accent
                            } else {
                                p.text_primary
                            }),
                            text(&item.artist_name).size(11).color(p.text_muted),
                        ]
                        .spacing(1),
                    )
                    .padding([6, 8])
                    .width(Length::Fill)
                    .style(theme::track_row_button(p, active))
                    .on_press(Message::SelectQueueItem(idx)),
                    button(text("×").size(13))
                        .padding([4, 7])
                        .style(theme::ghost_button(p, false))
                        .on_press(Message::RemoveQueueItem(idx)),
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            );
        }
    }

    container(column![
        header,
        h_divider(p),
        scrollable(list).height(Length::Fill)
    ])
    .width(Length::Fixed(290.0))
    .height(Length::Fill)
    .style(move |_| theme::queue_panel_surface(p))
    .into()
}

#[allow(clippy::too_many_lines)]
fn player_bar(state: &AppState, p: Palette) -> Element<'_, Message> {
    let (title, artist, cover_id) =
        state
            .queue
            .current()
            .map_or(("Nothing playing", "", None), |item| {
                (
                    item.title.as_str(),
                    item.artist_name.as_str(),
                    item.cover_art_id.as_ref(),
                )
            });

    let left = row![
        cover_thumb(state, p, cover_id, 56.0, 8.0),
        column![
            text(title).size(14).color(p.text_primary),
            text(artist).size(12).color(p.text_muted),
        ]
        .spacing(2),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .width(Length::Fixed(260.0));

    let play_icon = match state.playback_state {
        PlaybackState::Playing => "⏸",
        PlaybackState::Loading => "…",
        PlaybackState::Paused | PlaybackState::Stopped => "▶",
    };

    let repeat_label = match state.queue.repeat_mode() {
        RepeatMode::Off => "⇄",
        RepeatMode::All => "↻",
        RepeatMode::One => "↻1",
    };
    let repeat_active = state.queue.repeat_mode() != RepeatMode::Off;

    let max_ms = u32::try_from(state.duration_ms.max(1)).unwrap_or(u32::MAX);
    let clamped_pos = u32::try_from(state.position_ms)
        .unwrap_or(u32::MAX)
        .min(max_ms);
    let seek_slider = slider(0..=max_ms, clamped_pos, |pos| {
        Message::SeekToMs(u64::from(pos))
    })
    .style(theme::scrubber_slider_style(p))
    .width(Length::Fill);

    let center = column![
        row![
            button(text("⤮").size(14))
                .padding([6, 9])
                .style(theme::ghost_button(p, state.queue.is_shuffle()))
                .on_press(Message::ToggleShuffle),
            button(text("⏮").size(15))
                .padding([6, 9])
                .style(theme::ghost_button(p, false))
                .on_press(Message::PreviousTrack),
            button(
                container(text(play_icon).size(16))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(40.0))
            .style(theme::play_circle_button(p))
            .on_press(Message::TogglePlayPause),
            button(text("⏭").size(15))
                .padding([6, 9])
                .style(theme::ghost_button(p, false))
                .on_press(Message::NextTrack),
            button(text(repeat_label).size(14))
                .padding([6, 9])
                .style(theme::ghost_button(p, repeat_active))
                .on_press(Message::CycleRepeatMode),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![
            text(format_duration_ms(state.position_ms))
                .size(11)
                .color(p.text_muted),
            seek_slider,
            text(format_duration_ms(state.duration_ms))
                .size(11)
                .color(p.text_muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    ]
    .spacing(6)
    .align_x(Alignment::Center)
    .width(Length::Fill);

    let vol_slider = slider(0..=100, state.volume_percent, Message::VolumeChanged)
        .style(theme::scrubber_slider_style(p))
        .width(Length::Fixed(104.0));

    let right = row![
        space::horizontal(),
        text(format!("{}%", state.volume_percent))
            .size(12)
            .color(p.text_muted),
        vol_slider,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fixed(210.0));

    container(
        row![left, center, right]
            .spacing(20)
            .align_y(Alignment::Center),
    )
    .height(Length::Fixed(88.0))
    .padding([0, 20])
    .align_y(Alignment::Center)
    .style(move |_| theme::player_bar_surface(p))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations_cleanly() {
        assert_eq!(format_duration_ms(0), "0:00");
        assert_eq!(format_duration_ms(59_000), "0:59");
        assert_eq!(format_duration_ms(65_000), "1:05");
        assert_eq!(format_duration_ms(3_661_000), "1:01:01");
    }
}
