use gpui::{App, Global, Rgba, rgb, rgba};

use crate::prefs::Theme;

#[derive(Clone, Copy, Debug)]
pub struct ActiveTheme(pub Theme);

impl Global for ActiveTheme {}

pub fn install_theme(cx: &mut App, theme: Theme) {
    cx.set_global(ActiveTheme(theme));
}

pub fn active_theme(cx: &App) -> Theme {
    cx.try_global::<ActiveTheme>()
        .map(|theme| theme.0)
        .unwrap_or_default()
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Rgba,
    pub sidebar: Rgba,
    pub panel: Rgba,
    pub panel_alt: Rgba,
    pub field: Rgba,
    pub table_header: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub text_faint: Rgba,
    pub accent: Rgba,
    pub accent_soft: Rgba,
    pub accent_fg: Rgba,
    pub danger: Rgba,
    pub danger_soft: Rgba,
    pub success: Rgba,
    pub row_alt: Rgba,
    pub row_hover: Rgba,
    pub selection: Rgba,
    pub scrim: Rgba,
}

pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Dark => Palette {
            bg: rgb(0x121212),
            sidebar: rgb(0x0D0D0D),
            panel: rgb(0x191919),
            panel_alt: rgb(0x1F1F1F),
            field: rgb(0x161616),
            table_header: rgb(0x1B1B1B),
            border: rgb(0x33302B),
            border_strong: rgb(0x524D45),
            text: rgb(0xE8E4DC),
            text_muted: rgb(0xB6B0A6),
            text_faint: rgb(0x8A847A),
            accent: rgb(0xD97729),
            accent_soft: rgb(0x3A2A1B),
            accent_fg: rgb(0x16120D),
            danger: rgb(0xC65B4B),
            danger_soft: rgb(0x321D1A),
            success: rgb(0x9AAE80),
            row_alt: rgb(0x171717),
            row_hover: rgb(0x24211D),
            selection: rgba(0xD9772955),
            scrim: rgba(0x000000B8),
        },
        Theme::Light => Palette {
            bg: rgb(0xE9E5DC),
            sidebar: rgb(0xE2DED4),
            panel: rgb(0xF5F2EA),
            panel_alt: rgb(0xEEE9DF),
            field: rgb(0xFBF9F4),
            table_header: rgb(0xE7E2D8),
            border: rgb(0xC9C1B2),
            border_strong: rgb(0x928A7A),
            text: rgb(0x1B1A18),
            text_muted: rgb(0x554F45),
            text_faint: rgb(0x7A7266),
            accent: rgb(0xB45A1E),
            accent_soft: rgb(0xF0DFD0),
            accent_fg: rgb(0xFFFAF2),
            danger: rgb(0xAE3D32),
            danger_soft: rgb(0xF1DCD8),
            success: rgb(0x596D47),
            row_alt: rgb(0xF0ECE3),
            row_hover: rgb(0xF7EAD9),
            selection: rgba(0xB45A1E44),
            scrim: rgba(0x00000080),
        },
    }
}

pub fn ui_font() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "PingFang SC"
    }
    #[cfg(target_os = "windows")]
    {
        "Microsoft YaHei UI"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "Noto Sans SC"
    }
}

pub fn mono_font() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(target_os = "windows")]
    {
        "Consolas"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "Liberation Mono"
    }
}
