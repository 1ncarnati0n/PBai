use ely_gpui_component::theme::{Density, Mode, Palette, Theme};
use gpui::{App, Hsla, rgb, rgba};

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn c8(hexes: [u32; 8]) -> [Hsla; 8] {
    hexes.map(c)
}

/// Builds a crisp neutral White-Gray (Zinc) palette for Light and Dark modes on top of
/// Ely's native semantic, chart, syntax, and ANSI tokens, removing the warm paper tint.
pub fn build_neutral_palette(mode: Mode, high_contrast: bool, color_blind_safe: bool) -> Palette {
    let mut p = match mode {
        Mode::Light => {
            let mut pal = Palette::light(high_contrast);
            pal.bg = c(0xFAFAFA);
            pal.surface = c(0xFFFFFF);
            pal.sunken = c(0xF4F4F5);
            pal.overlay = c(0xFFFFFF);
            pal.hover = c(0xF4F4F5);
            pal.active = c(0xE4E4E7);
            pal.border = c(0xE4E4E7);
            pal.border_strong = c(0xD4D4D8);
            pal.fg = c(0x18181B);
            pal.fg_muted = c(0x52525B);
            pal.fg_subtle = c(0x71717A);
            pal.fg_disabled = c(0xA1A1AA);
            pal.accent = c(0x18181B);
            pal.accent_hover = c(0x27272A);
            pal.on_accent = c(0xFFFFFF);
            pal.glass = rgba(0xFAFAFACC).into();
            pal.shadow = c(0x18181B);
            pal.tooltip_bg = c(0x18181B);
            pal.tooltip_fg = c(0xFAFAFA);
            pal.paper = c(0xFFFFFF);
            pal.ink = c(0x18181B);
            if high_contrast {
                pal.fg_muted = c(0x3F3F46);
                pal.fg_subtle = c(0x52525B);
                pal.border = c(0xA1A1AA);
                pal.border_strong = c(0x71717A);
                pal.glass = pal.bg;
            }
            pal
        }
        Mode::Dark => {
            let mut pal = Palette::dark(high_contrast);
            pal.bg = c(0x18181B);
            pal.surface = c(0x202024);
            pal.sunken = c(0x121215);
            pal.overlay = c(0x27272A);
            pal.hover = c(0x27272A);
            pal.active = c(0x323238);
            pal.border = c(0x2E2E34);
            pal.border_strong = c(0x3F3F46);
            pal.fg = c(0xF4F4F5);
            pal.fg_muted = c(0xA1A1AA);
            pal.fg_subtle = c(0x71717A);
            pal.fg_disabled = c(0x52525B);
            pal.accent = c(0xF4F4F5);
            pal.accent_hover = c(0xE4E4E7);
            pal.on_accent = c(0x18181B);
            pal.glass = rgba(0x18181BCC).into();
            pal.shadow = c(0x000000);
            pal.tooltip_bg = c(0x27272A);
            pal.tooltip_fg = c(0xF4F4F5);
            pal.paper = c(0xF4F4F5);
            pal.ink = c(0x18181B);
            if high_contrast {
                pal.fg_muted = c(0xD4D4D8);
                pal.fg_subtle = c(0xA1A1AA);
                pal.border = c(0x52525B);
                pal.border_strong = c(0x71717A);
                pal.glass = pal.bg;
            }
            pal
        }
    };

    if color_blind_safe {
        // Okabe-Ito inspired color-blind-safe series
        p.chart = match mode {
            Mode::Light => c8([
                0x0072B2, 0xE69F00, 0x009E73, 0xCC79A7, 0x56B4E9, 0xD55E00, 0xF0E442, 0x52525B,
            ]),
            Mode::Dark => c8([
                0x56B4E9, 0xE69F00, 0x22C58B, 0xCC79A7, 0x0072B2, 0xF27D3B, 0xF0E442, 0xA1A1AA,
            ]),
        };
    }

    p
}

/// Installs PBai's neutral White-Gray Light/Dark palettes on Ely GPUI, preserves Ely's
/// default radii (`radius_scale = 1.0`) and bundled Inter/JetBrains Mono fonts, and
/// switches to `mode`.
pub fn install_pbai_theme(
    mode: Mode,
    density: Density,
    high_contrast: bool,
    color_blind_safe: bool,
    immediate: bool,
    cx: &mut App,
) {
    Theme::set_palette(
        Mode::Light,
        Some(build_neutral_palette(Mode::Light, high_contrast, color_blind_safe)),
        cx,
    );
    Theme::set_palette(
        Mode::Dark,
        Some(build_neutral_palette(Mode::Dark, high_contrast, color_blind_safe)),
        cx,
    );
    Theme::update(cx, |theme| {
        theme.radius_scale = 1.0;
        theme.density = density;
    });
    if immediate {
        Theme::set_mode_now(mode, cx);
    } else {
        Theme::set_mode(mode, cx);
    }
}
