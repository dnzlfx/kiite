//! Native pure-Rust UI shell for Psyonic.
//!
//! Per accepted ADR-001 (`docs/adr/0001-gui-toolkit-and-target-platforms.md`), this crate uses
//! `iced` (Elm/MVU) targeting Linux `Wayland`-first (+ `X11`) while staying portable to macOS and
//! Windows. Visual design tokens and layout mirror `Psysonic/psysonic`.

pub mod icons;
pub mod state;
pub mod theme;
pub mod view;

use psyonic_core::PlaybackState;

pub use state::{
    AppState, BrandConfig, BrandLogoMode, MAX_COVER_TEXTURES, Message, NavSection, QueueTab,
    ServerForm, UiEffect,
};
pub use theme::{Palette, PsyonicTheme};
pub use view::{MAX_VISIBLE_ROWS, format_duration_ms, view};

/// Minimal UI shell boundary implemented by [`AppState`].
pub trait UiShell {
    /// Updates the displayed playback state.
    fn set_playback_state(&mut self, state: PlaybackState);
}
