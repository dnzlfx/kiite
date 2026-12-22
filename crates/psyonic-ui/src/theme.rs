#![allow(clippy::large_types_passed_by_value)]
//! Authentic Psysonic design tokens, color themes, and custom `iced 0.14` widget styles.

use iced::widget::{button, container, slider, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

/// Built-in Psysonic color palettes ported directly from `Psysonic/psysonic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PsyonicTheme {
    /// Default Psysonic dark palette matching the reference screenshots (`Catppuccin Mocha`).
    #[default]
    CatppuccinMocha,
    /// `rebelot/kanagawa.nvim` dark palette.
    KanagawaWave,
    /// Catppuccin Latte light palette.
    CatppuccinLatte,
    /// High-contrast cyan HUD theme.
    StarkHud,
    /// Minimal dark charcoal + cool silver palette.
    VisionDark,
    /// Deep midnight navy + sky accent palette.
    VisionNavy,
}

impl PsyonicTheme {
    /// Returns all built-in themes in display order.
    #[must_use]
    pub const fn all() -> [Self; 6] {
        [
            Self::CatppuccinMocha,
            Self::KanagawaWave,
            Self::CatppuccinLatte,
            Self::StarkHud,
            Self::VisionDark,
            Self::VisionNavy,
        ]
    }

    /// Stable persistence identifier saved in `app_prefs`.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::CatppuccinMocha => "mocha",
            Self::KanagawaWave => "kanagawa-wave",
            Self::CatppuccinLatte => "latte",
            Self::StarkHud => "stark-hud",
            Self::VisionDark => "vision-dark",
            Self::VisionNavy => "vision-navy",
        }
    }

    /// Parses a persisted theme identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "mocha" => Some(Self::CatppuccinMocha),
            "kanagawa-wave" => Some(Self::KanagawaWave),
            "latte" => Some(Self::CatppuccinLatte),
            "stark-hud" => Some(Self::StarkHud),
            "vision-dark" => Some(Self::VisionDark),
            "vision-navy" => Some(Self::VisionNavy),
            _ => None,
        }
    }

    /// Human-readable theme name shown in Settings and Login.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::KanagawaWave => "Kanagawa Wave",
            Self::CatppuccinLatte => "Catppuccin Latte",
            Self::StarkHud => "Stark HUD",
            Self::VisionDark => "Vision Dark",
            Self::VisionNavy => "Vision Navy",
        }
    }

    /// Semantic color tokens matching upstream Psysonic CSS variables.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub const fn palette(self) -> Palette {
        match self {
            Self::KanagawaWave => Palette {
                bg_app: hex(0x1F_1F_28),
                bg_sidebar: hex(0x18_18_20),
                bg_card: hex(0x2A_2A_37),
                bg_hover: hex(0x36_36_46),
                bg_player: hex(0x18_18_20),
                bg_deep: hex(0x16_16_1D),
                accent: hex(0x7E_9C_D8),
                accent_dim: rgba(0x7E, 0x9C, 0xD8, 0.16),
                accent_2: hex(0x7F_B4_CA),
                text_primary: hex(0xDC_D7_BA),
                text_secondary: hex(0xC8_C0_93),
                text_muted: hex(0x72_71_69),
                text_on_accent: hex(0x16_16_1D),
                border: hex(0x36_36_46),
                border_subtle: hex(0x2A_2A_37),
                positive: hex(0x98_BB_6C),
                warning: hex(0xE6_C3_84),
                danger: hex(0xE4_68_76),
            },
            Self::CatppuccinMocha => Palette {
                bg_app: hex(0x1E_1E_2E),
                bg_sidebar: hex(0x18_18_25),
                bg_card: hex(0x26_26_37),
                bg_hover: hex(0x31_32_44),
                bg_player: hex(0x11_11_1B),
                bg_deep: hex(0x14_14_20),
                accent: hex(0xCB_A6_F7),
                accent_dim: rgba(0xCB, 0xA6, 0xF7, 0.16),
                accent_2: hex(0x89_B4_FA),
                text_primary: hex(0xCD_D6_F4),
                text_secondary: hex(0xBA_C2_DE),
                text_muted: hex(0x93_99_B2),
                text_on_accent: hex(0x11_11_1B),
                border: hex(0x31_32_44),
                border_subtle: hex(0x24_24_34),
                positive: hex(0xA6_E3_A1),
                warning: hex(0xF9_E2_AF),
                danger: hex(0xF3_8B_A8),
            },
            Self::CatppuccinLatte => Palette {
                bg_app: hex(0xEF_F1_F5),
                bg_sidebar: hex(0xE6_E9_EF),
                bg_card: hex(0xCC_D0_DA),
                bg_hover: hex(0xBC_C0_CC),
                bg_player: hex(0xDC_E0_E8),
                bg_deep: hex(0xDC_E0_E8),
                accent: hex(0x88_39_EF),
                accent_dim: rgba(0x88, 0x39, 0xEF, 0.14),
                accent_2: hex(0x1E_66_F5),
                text_primary: hex(0x4C_4F_69),
                text_secondary: hex(0x5C_5F_77),
                text_muted: hex(0x6C_6F_85),
                text_on_accent: hex(0xEF_F1_F5),
                border: hex(0xBC_C0_CC),
                border_subtle: hex(0xCC_D0_DA),
                positive: hex(0x40_A0_2B),
                warning: hex(0xDF_8E_1D),
                danger: hex(0xD2_0F_39),
            },
            Self::StarkHud => Palette {
                bg_app: hex(0x0B_12_18),
                bg_sidebar: hex(0x08_0E_13),
                bg_card: hex(0x10_1B_24),
                bg_hover: hex(0x17_28_35),
                bg_player: hex(0x06_0A_0E),
                bg_deep: hex(0x08_0D_12),
                accent: hex(0x38_BD_F8),
                accent_dim: rgba(0x38, 0xBD, 0xF8, 0.16),
                accent_2: hex(0x22_D3_EE),
                text_primary: hex(0xE2_F1_F8),
                text_secondary: hex(0x9C_C2_D4),
                text_muted: hex(0x64_85_96),
                text_on_accent: hex(0x06_10_18),
                border: hex(0x1D_35_47),
                border_subtle: hex(0x0014_2532),
                positive: hex(0x34_D3_99),
                warning: hex(0xFB_BF_24),
                danger: hex(0xFB_71_85),
            },
            Self::VisionDark => Palette {
                bg_app: hex(0x14_14_17),
                bg_sidebar: hex(0x0F_0F_12),
                bg_card: hex(0x1E_1E_23),
                bg_hover: hex(0x29_29_30),
                bg_player: hex(0x0B_0B_0D),
                bg_deep: hex(0x11_11_14),
                accent: hex(0xE4_E4_E7),
                accent_dim: rgba(0xE4, 0xE4, 0xE7, 0.14),
                accent_2: hex(0xA1_A1_AA),
                text_primary: hex(0xF4_F4_F5),
                text_secondary: hex(0xC4_C4_CC),
                text_muted: hex(0x88_88_94),
                text_on_accent: hex(0x11_11_14),
                border: hex(0x2E_2E_36),
                border_subtle: hex(0x22_22_28),
                positive: hex(0x4A_DE_80),
                warning: hex(0xFA_CC_15),
                danger: hex(0xF8_71_71),
            },
            Self::VisionNavy => Palette {
                bg_app: hex(0x0F_17_2A),
                bg_sidebar: hex(0x0B_12_20),
                bg_card: hex(0x17_22_3B),
                bg_hover: hex(0x1F_2E_4F),
                bg_player: hex(0x08_0D_18),
                bg_deep: hex(0x0C_14_25),
                accent: hex(0x60_A5_FA),
                accent_dim: rgba(0x60, 0xA5, 0xFA, 0.18),
                accent_2: hex(0x93_C5_FD),
                text_primary: hex(0xE2_E8_F0),
                text_secondary: hex(0xBD_C9_DC),
                text_muted: hex(0x7F_92_AD),
                text_on_accent: hex(0x08_0D_18),
                border: hex(0x24_35_57),
                border_subtle: hex(0x1A_27_42),
                positive: hex(0x34_D3_99),
                warning: hex(0xFB_BF_24),
                danger: hex(0xF8_71_71),
            },
        }
    }

    /// Converts this palette into a custom `iced::Theme`.
    #[must_use]
    pub fn iced_theme(self) -> Theme {
        let p = self.palette();
        Theme::custom(
            self.label().to_owned(),
            iced::theme::Palette {
                background: p.bg_app,
                text: p.text_primary,
                primary: p.accent,
                success: p.positive,
                warning: p.warning,
                danger: p.danger,
            },
        )
    }
}

/// Semantic color tokens used across all Psyonic UI components.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg_app: Color,
    pub bg_sidebar: Color,
    pub bg_card: Color,
    pub bg_hover: Color,
    pub bg_player: Color,
    pub bg_deep: Color,
    pub accent: Color,
    pub accent_dim: Color,
    pub accent_2: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_on_accent: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub positive: Color,
    pub warning: Color,
    pub danger: Color,
}

const fn hex(rgb: u32) -> Color {
    let r = ((rgb >> 16) & 0xFF) as u8;
    let g = ((rgb >> 8) & 0xFF) as u8;
    let b = (rgb & 0xFF) as u8;
    Color::from_rgb8(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba8(r, g, b, a)
}

fn shadow_md() -> Shadow {
    Shadow {
        color: Color::from_rgba(0.0, 0.0, 0.0, 0.42),
        offset: Vector::new(0.0, 6.0),
        blur_radius: 18.0,
    }
}

/// Root app background container style.
#[must_use]
pub fn app_bg(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_app)),
        text_color: Some(p.text_primary),
        ..container::Style::default()
    }
}

/// Left sidebar surface (`--bg-sidebar` with crisp right edge separation via layout divider).
#[must_use]
pub fn sidebar_surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_sidebar)),
        text_color: Some(p.text_secondary),
        ..container::Style::default()
    }
}

/// Top navigation bar surface (`64px`).
#[must_use]
pub fn topbar_surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_app)),
        text_color: Some(p.text_primary),
        ..container::Style::default()
    }
}

/// Bottom player bar surface (`88px`, `--bg-player`).
#[must_use]
pub fn player_bar_surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_player)),
        text_color: Some(p.text_primary),
        ..container::Style::default()
    }
}

/// Right queue drawer surface (`290px`, `--bg-sidebar`).
#[must_use]
pub fn queue_panel_surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_sidebar)),
        text_color: Some(p.text_primary),
        ..container::Style::default()
    }
}

/// Standard rounded card surface (`--bg-card`, `radius-lg`).
#[must_use]
pub fn card_surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_card)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 14.0.into(),
        },
        ..container::Style::default()
    }
}

/// Featured hero spotlight card surface.
#[must_use]
pub fn hero_surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_card)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 18.0.into(),
        },
        shadow: shadow_md(),
        ..container::Style::default()
    }
}

/// Centered login card matching `.login-card`.
#[must_use]
pub fn login_card_surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_sidebar)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 20.0.into(),
        },
        shadow: shadow_md(),
        ..container::Style::default()
    }
}

/// Subtle accent pill badge (genre / year / audio format).
#[must_use]
pub fn pill_badge(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.accent_dim)),
        text_color: Some(p.accent),
        border: Border {
            color: Color {
                a: 0.28,
                ..p.accent
            },
            width: 1.0,
            radius: 6.0.into(),
        },
        ..container::Style::default()
    }
}

/// Muted placeholder box for missing cover art.
#[must_use]
pub fn cover_placeholder(p: Palette, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg_deep)),
        text_color: Some(p.text_muted),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: radius.into(),
        },
        ..container::Style::default()
    }
}

/// Dismissible error banner surface.
#[must_use]
pub fn error_banner_surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color {
            a: 0.16,
            ..p.danger
        })),
        text_color: Some(p.danger),
        border: Border {
            color: Color {
                a: 0.45,
                ..p.danger
            },
            width: 1.0,
            radius: 8.0.into(),
        },
        ..container::Style::default()
    }
}

/// Circular colored connection status indicator dot.
#[must_use]
pub fn status_dot_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: 999.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Crisp 1px divider surface using `--border-subtle`.
#[must_use]
pub fn divider_style(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.border_subtle)),
        ..container::Style::default()
    }
}

/// Color swatch preview circle/pill for theme selector.
#[must_use]
pub fn swatch_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.15),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..container::Style::default()
    }
}

/// Sidebar navigation item button.
pub fn nav_item_button(
    p: Palette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (bg, fg) = if active {
            (Some(Background::Color(p.accent_dim)), p.accent)
        } else if hovered {
            (Some(Background::Color(p.bg_hover)), p.text_primary)
        } else {
            (None, p.text_secondary)
        };
        button::Style {
            background: bg,
            text_color: fg,
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Primary filled accent pill button (Play Album, Connect & Sync).
pub fn primary_pill_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => p.accent_2,
            button::Status::Pressed => Color {
                a: 0.85,
                ..p.accent
            },
            button::Status::Disabled => p.bg_hover,
            button::Status::Active => p.accent,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.text_on_accent,
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Secondary outlined pill button.
pub fn secondary_pill_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                p.bg_hover
            } else {
                p.bg_card
            })),
            text_color: p.text_primary,
            border: Border {
                color: if hovered { p.accent } else { p.border },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// Circular `40x40` accent Play/Pause transport button.
pub fn play_circle_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => p.accent_2,
            button::Status::Pressed => Color {
                a: 0.85,
                ..p.accent
            },
            _ => p.accent,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.text_on_accent,
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Subtle ghost icon/action button used in transport, top bar, and queue header.
pub fn ghost_button(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if hovered {
            Some(Background::Color(p.bg_hover))
        } else if active {
            Some(Background::Color(p.accent_dim))
        } else {
            None
        };
        let fg = if active {
            p.accent
        } else if hovered {
            p.text_primary
        } else {
            p.text_muted
        };
        button::Style {
            background: bg,
            text_color: fg,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Interactive album/artist grid card button matching `.album-card`.
pub fn album_card_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                p.bg_hover
            } else {
                p.bg_card
            })),
            text_color: p.text_primary,
            border: Border {
                color: if hovered {
                    Color {
                        a: 0.55,
                        ..p.accent
                    }
                } else {
                    p.border_subtle
                },
                width: 1.0,
                radius: 14.0.into(),
            },
            shadow: if hovered {
                shadow_md()
            } else {
                Shadow::default()
            },
            ..button::Style::default()
        }
    }
}

/// Tracklist row button highlighting the currently playing track with `--accent-dim`.
pub fn track_row_button(
    p: Palette,
    is_playing: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if is_playing {
            Some(Background::Color(p.accent_dim))
        } else if hovered {
            Some(Background::Color(p.bg_hover))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if is_playing { p.accent } else { p.text_primary },
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Rounded pill search input matching Psysonic's topbar search bar.
pub fn pill_search_input_style(
    p: Palette,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(p.bg_card),
            border: Border {
                color: if focused { p.accent } else { p.border_subtle },
                width: 1.0,
                radius: 999.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: p.accent_dim,
        }
    }
}

/// Compact hoverable rail card button (no heavy border at rest, matches `screenshot1.png`).
pub fn album_rail_card_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if hovered {
                Some(Background::Color(p.bg_hover))
            } else {
                None
            },
            text_color: p.text_primary,
            border: Border {
                color: if hovered {
                    p.border
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 12.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// Rounded search / settings text input matching Psysonic tokens.
pub fn input_style(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(p.bg_card),
            border: Border {
                color: if focused { p.accent } else { p.border },
                width: 1.0,
                radius: 10.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: p.accent_dim,
        }
    }
}

/// Slim rounded progress/volume slider matching Psysonic's scrubber.
pub fn scrubber_slider_style(p: Palette) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_theme, status| {
        let active = matches!(status, slider::Status::Hovered | slider::Status::Dragged);
        slider::Style {
            rail: slider::Rail {
                backgrounds: (Background::Color(p.accent), Background::Color(p.bg_hover)),
                width: 4.0,
                border: Border {
                    radius: 2.0.into(),
                    ..Border::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle {
                    radius: if active { 7.0 } else { 5.5 },
                },
                background: Background::Color(if active { p.accent_2 } else { p.accent }),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        }
    }
}
