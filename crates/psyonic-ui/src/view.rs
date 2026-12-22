//! Pure-`iced` view functions rendering [`AppState`].

use iced::widget::{
    Column, Row, button, column, container, image, row, rule, scrollable, slider, space, text,
    text_input,
};
use iced::{Alignment, Element, Length};
use psyonic_core::{ConnectionStatus, PlaybackState, RepeatMode, SyncPhase};

use crate::state::{AppState, Message, NavSection};

/// Maximum number of rows rendered in a single scrollable pane to keep frame times bounded on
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

/// Renders the root Psyonic desktop view.
#[must_use]
pub fn view(state: &AppState) -> Element<'_, Message> {
    let header = header_bar(state);
    let body = row![sidebar(state), main_content(state)]
        .spacing(12)
        .height(Length::Fill);
    let player = player_bar(state);

    let mut root = column![
        header,
        rule::horizontal(1),
        body,
        rule::horizontal(1),
        player
    ]
    .spacing(8)
    .padding(12);

    if let Some(ref err) = state.error_banner {
        let banner = row![
            text(err).size(13),
            space::horizontal(),
            button("Dismiss").on_press(Message::BannerError(None)),
        ]
        .align_y(Alignment::Center)
        .spacing(8);
        root = column![banner, root].spacing(6);
    }

    root.into()
}

fn header_bar(state: &AppState) -> Element<'_, Message> {
    let status_label = match &state.connection {
        ConnectionStatus::Disconnected => String::from("Disconnected"),
        ConnectionStatus::Connecting => String::from("Connecting..."),
        ConnectionStatus::Connected => String::from("Connected"),
        ConnectionStatus::AuthFailed => String::from("Auth failed"),
        ConnectionStatus::Unreachable(msg) => format!("Offline: {msg}"),
    };

    let sync_label = match &state.sync_progress.phase {
        SyncPhase::Idle => String::from("Sync"),
        SyncPhase::FetchingArtists => String::from("Syncing artists..."),
        SyncPhase::FetchingAlbums => String::from("Syncing albums..."),
        SyncPhase::FetchingTracks => String::from("Syncing tracks..."),
        SyncPhase::Indexing => String::from("Indexing..."),
        SyncPhase::Completed => format!("Sync ({} indexed)", state.sync_progress.processed),
        SyncPhase::Failed(_) => String::from("Sync failed (retry)"),
    };

    row![
        text("Psyonic").size(22),
        space::horizontal(),
        text(status_label).size(13),
        button(text(sync_label).size(13)).on_press(Message::RefreshLibrary),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn sidebar(state: &AppState) -> Element<'_, Message> {
    let nav_btn = |label: String, section: NavSection| {
        let prefix = if state.section == section { "> " } else { "  " };
        button(text(format!("{prefix}{label}")).size(14))
            .width(Length::Fill)
            .on_press(Message::SelectSection(section))
    };

    container(
        column![
            nav_btn(
                format!("Library ({})", state.artists.len()),
                NavSection::Library
            ),
            nav_btn(String::from("Search"), NavSection::Search),
            nav_btn(format!("Queue ({})", state.queue.len()), NavSection::Queue),
            nav_btn(String::from("Settings"), NavSection::Settings),
        ]
        .spacing(6),
    )
    .width(Length::Fixed(180.0))
    .into()
}

fn main_content(state: &AppState) -> Element<'_, Message> {
    let content = match state.section {
        NavSection::Library => library_view(state),
        NavSection::Search => search_view(state),
        NavSection::Queue => queue_view(state),
        NavSection::Settings => settings_view(state),
    };
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn library_view(state: &AppState) -> Element<'_, Message> {
    let mut artist_col = Column::new().spacing(4);
    artist_col = artist_col.push(text("Artists").size(16));
    for artist in state.artists.iter().take(MAX_VISIBLE_ROWS) {
        let prefix = if state.selected_artist.as_ref() == Some(&artist.id) {
            "> "
        } else {
            ""
        };
        artist_col = artist_col.push(
            button(text(format!("{prefix}{}", artist.name)).size(13))
                .width(Length::Fill)
                .on_press(Message::ArtistSelected(artist.id.clone())),
        );
    }

    let mut album_col = Column::new().spacing(6);
    album_col = album_col.push(text("Albums").size(16));
    for album in state.albums.iter().take(MAX_VISIBLE_ROWS) {
        let mut entry = Row::new().spacing(8).align_y(Alignment::Center);
        if let Some(ref cid) = album.cover_art_id
            && let Some(handle) = state.cover_art_handles.get(cid)
        {
            entry = entry.push(image(handle.clone()).width(40).height(40));
        }
        let prefix = if state.selected_album.as_ref() == Some(&album.id) {
            "> "
        } else {
            ""
        };
        entry = entry.push(text(format!("{prefix}{}", album.title)).size(13));
        album_col = album_col.push(
            button(entry)
                .width(Length::Fill)
                .on_press(Message::AlbumSelected(album.id.clone())),
        );
    }

    let mut track_col = Column::new().spacing(4);
    track_col = track_col.push(
        row![
            text("Tracks").size(16),
            space::horizontal(),
            button(text("Play All").size(12)).on_press(Message::PlayAlbumTracks),
        ]
        .align_y(Alignment::Center),
    );
    for track in state.album_tracks.iter().take(MAX_VISIBLE_ROWS) {
        let dur = format_duration_ms(track.duration_ms);
        let meta = track
            .suffix
            .as_deref()
            .map_or_else(|| dur.clone(), |ext| format!("{ext} · {dur}"));
        track_col = track_col.push(
            row![
                button(text(&track.title).size(13))
                    .width(Length::Fill)
                    .on_press(Message::PlayTrack(track.id.clone())),
                text(meta).size(12),
                button(text("Next").size(11)).on_press(Message::PlayNextTrack(track.id.clone())),
                button(text("+Q").size(11)).on_press(Message::EnqueueTrack(track.id.clone())),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    row![
        scrollable(artist_col)
            .width(Length::FillPortion(2))
            .height(Length::Fill),
        scrollable(album_col)
            .width(Length::FillPortion(2))
            .height(Length::Fill),
        scrollable(track_col)
            .width(Length::FillPortion(3))
            .height(Length::Fill),
    ]
    .spacing(12)
    .into()
}

fn search_view(state: &AppState) -> Element<'_, Message> {
    let input = text_input("Search artists, albums, tracks...", &state.search_query)
        .on_input(Message::SearchQueryChanged)
        .padding(8);

    let mut results = Column::new().spacing(6);
    if !state.search_results.artists.is_empty() {
        results = results.push(text("Artists").size(15));
        for artist in state.search_results.artists.iter().take(50) {
            results = results.push(
                button(text(&artist.name).size(13))
                    .on_press(Message::ArtistSelected(artist.id.clone())),
            );
        }
    }
    if !state.search_results.albums.is_empty() {
        results = results.push(text("Albums").size(15));
        for album in state.search_results.albums.iter().take(50) {
            results = results.push(
                button(text(format!("{} — {}", album.title, album.artist_name)).size(13))
                    .on_press(Message::AlbumSelected(album.id.clone())),
            );
        }
    }
    if !state.search_results.tracks.is_empty() {
        results = results.push(text("Tracks").size(15));
        for track in state.search_results.tracks.iter().take(MAX_VISIBLE_ROWS) {
            results = results.push(
                row![
                    button(text(format!("{} — {}", track.title, track.artist_name)).size(13))
                        .width(Length::Fill)
                        .on_press(Message::PlayTrack(track.id.clone())),
                    text(format_duration_ms(track.duration_ms)).size(12),
                    button(text("+Q").size(11)).on_press(Message::EnqueueTrack(track.id.clone())),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
    }

    column![input, scrollable(results).height(Length::Fill)]
        .spacing(10)
        .into()
}

fn queue_view(state: &AppState) -> Element<'_, Message> {
    let header = row![
        text(format!("Queue ({} tracks)", state.queue.len())).size(16),
        space::horizontal(),
        button(text("Clear").size(12)).on_press(Message::ClearQueue),
    ]
    .align_y(Alignment::Center);

    let mut list = Column::new().spacing(4);
    for (idx, item) in state.queue.items().iter().enumerate() {
        let marker = if state.queue.current_index() == Some(idx) {
            "> "
        } else {
            ""
        };
        list = list.push(
            row![
                button(text(format!("{marker}{} — {}", item.title, item.artist_name)).size(13))
                    .width(Length::Fill)
                    .on_press(Message::SelectQueueItem(idx)),
                text(format_duration_ms(item.duration_ms)).size(12),
                button(text("Remove").size(11)).on_press(Message::RemoveQueueItem(idx)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    column![header, scrollable(list).height(Length::Fill)]
        .spacing(10)
        .into()
}

fn settings_view(state: &AppState) -> Element<'_, Message> {
    let form = &state.server_form;
    column![
        text("Server Connection").size(18),
        text("Credentials are stored exclusively in your operating system keyring.").size(12),
        text_input("Display Name (e.g. Home Navidrome)", &form.name)
            .on_input(Message::ServerNameChanged)
            .padding(8),
        text_input("Server URL (https://music.example.com)", &form.base_url)
            .on_input(Message::ServerUrlChanged)
            .padding(8),
        text_input("Username", &form.username)
            .on_input(Message::ServerUsernameChanged)
            .padding(8),
        text_input("Password", &form.password)
            .secure(true)
            .on_input(Message::ServerPasswordChanged)
            .padding(8),
        button(text("Connect & Save").size(14)).on_press(Message::SubmitServerConnect),
    ]
    .spacing(10)
    .max_width(480)
    .into()
}

fn player_bar(state: &AppState) -> Element<'_, Message> {
    let (title, artist) = state
        .queue
        .current()
        .map_or((String::from("Nothing playing"), String::new()), |item| {
            (item.title.clone(), item.artist_name.clone())
        });

    let play_label = match state.playback_state {
        PlaybackState::Playing => "Pause",
        PlaybackState::Loading => "Loading",
        PlaybackState::Paused | PlaybackState::Stopped => "Play",
    };

    let repeat_label = match state.queue.repeat_mode() {
        RepeatMode::Off => "Repeat: Off",
        RepeatMode::All => "Repeat: All",
        RepeatMode::One => "Repeat: One",
    };
    let shuffle_label = if state.queue.is_shuffle() {
        "Shuffle: On"
    } else {
        "Shuffle: Off"
    };

    let max_ms = u32::try_from(state.duration_ms.max(1)).unwrap_or(u32::MAX);
    let clamped_pos = u32::try_from(state.position_ms)
        .unwrap_or(u32::MAX)
        .min(max_ms);
    let seek_slider = slider(0..=max_ms, clamped_pos, |pos| {
        Message::SeekToMs(u64::from(pos))
    })
    .width(Length::Fill);
    let vol_slider =
        slider(0..=100, state.volume_percent, Message::VolumeChanged).width(Length::Fixed(100.0));

    column![
        row![
            column![text(title).size(14), text(artist).size(12)].width(Length::Fixed(240.0)),
            button("Prev").on_press(Message::PreviousTrack),
            button(play_label).on_press(Message::TogglePlayPause),
            button("Stop").on_press(Message::Stop),
            button("Next").on_press(Message::NextTrack),
            space::horizontal(),
            button(text(repeat_label).size(12)).on_press(Message::CycleRepeatMode),
            button(text(shuffle_label).size(12)).on_press(Message::ToggleShuffle),
            text(format!("Vol {}%", state.volume_percent)).size(12),
            vol_slider,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            text(format_duration_ms(state.position_ms)).size(12),
            seek_slider,
            text(format_duration_ms(state.duration_ms)).size(12),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(6)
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
