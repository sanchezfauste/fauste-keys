//! Colours and visuals (spec §6.1): a dark stage theme with one accent,
//! and the section-button states (lit, pending, unavailable).

use egui::{Color32, CornerRadius, Stroke, Theme};

pub const BG: Color32 = Color32::from_rgb(0x14, 0x16, 0x1d);
pub const SURFACE: Color32 = Color32::from_rgb(0x20, 0x23, 0x2c);
pub const PANEL: Color32 = Color32::from_rgb(0x1a, 0x1c, 0x24);
pub const TEXT: Color32 = Color32::from_rgb(0xe9, 0xea, 0xee);
pub const ACCENT: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x3c);
pub const ACCENT_400: Color32 = Color32::from_rgb(0xf2, 0xa9, 0x62);

pub const NEUTRAL_100: Color32 = Color32::from_rgb(0xf3, 0xf4, 0xf8);
pub const NEUTRAL_200: Color32 = Color32::from_rgb(0xe2, 0xe4, 0xec);
pub const NEUTRAL_300: Color32 = Color32::from_rgb(0xcb, 0xce, 0xd9);
pub const NEUTRAL_400: Color32 = Color32::from_rgb(0xa9, 0xad, 0xbb);
pub const NEUTRAL_500: Color32 = Color32::from_rgb(0x8a, 0x8e, 0x9d);
pub const NEUTRAL_600: Color32 = Color32::from_rgb(0x6c, 0x70, 0x7e);
pub const NEUTRAL_700: Color32 = Color32::from_rgb(0x51, 0x54, 0x60);
pub const NEUTRAL_800: Color32 = Color32::from_rgb(0x39, 0x3c, 0x46);
pub const NEUTRAL_900: Color32 = Color32::from_rgb(0x27, 0x29, 0x31);

/// A section playing now.
pub const LIT: Color32 = Color32::from_rgb(0x3f, 0xc1, 0x68);
/// A section that starts at the next boundary.
pub const PENDING: Color32 = Color32::from_rgb(0xf0, 0xb1, 0x35);
/// A section the style lacks.
pub const UNAVAILABLE: Color32 = NEUTRAL_800;
/// A switch that is on (ACMP, SYNC START, a keyboard part).
pub const ON: Color32 = ACCENT;
/// Errors and the recovery banner.
pub const DANGER: Color32 = Color32::from_rgb(0xd8, 0x4f, 0x4f);
/// Start/Stop's lamp while the style runs.
pub const RUNNING: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
/// A muted part's M key.
pub const MUTED: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
/// A soloed part's S key (R72).
pub const SOLO: Color32 = Color32::from_rgb(0x4a, 0x9c, 0xf0);

/// A key's cap: lit from above, darker at its foot, in a dark rim.
pub const KEY_TOP: Color32 = Color32::from_rgb(0x3b, 0x3e, 0x47);
pub const KEY_BOTTOM: Color32 = Color32::from_rgb(0x25, 0x27, 0x2d);
pub const KEY_RIM: Color32 = Color32::from_rgb(0x11, 0x12, 0x16);
/// The read-out's glass: its fill, captions, dimmed text, dividers and
/// idle section cells.
pub const GLASS: Color32 = Color32::from_rgb(0x0b, 0x10, 0x18);
pub const GLASS_LABEL: Color32 = Color32::from_rgb(0x6f, 0x86, 0xa3);
pub const GLASS_DIM: Color32 = Color32::from_rgb(0x8a, 0xa0, 0xbd);
pub const GLASS_LINE: Color32 = Color32::from_rgb(0x18, 0x21, 0x2e);
pub const GLASS_CELL: Color32 = Color32::from_rgb(0x13, 0x1b, 0x27);
/// The beat lights: the first beat, the others, and a beat not reached.
pub const BEAT_FIRST: Color32 = Color32::from_rgb(0xff, 0xd9, 0xa8);
pub const BEAT_ON: Color32 = Color32::from_rgb(0xff, 0xb3, 0x5c);
pub const BEAT_OFF: Color32 = Color32::from_rgb(0x1c, 0x28, 0x38);
/// The recessed wells the channel strips and the mixer sit in.
pub const WELL: Color32 = Color32::from_rgb(0x17, 0x18, 0x1d);
pub const WELL_EDGE: Color32 = Color32::from_rgb(0x2a, 0x2c, 0x33);

/// A sound family's colour on a part's display: the sixteen General MIDI
/// families, then the drum kits (16).
pub fn family_color(n: usize) -> Color32 {
    const COLORS: [Color32; 17] = [
        Color32::from_rgb(0xff, 0xb3, 0x5c),
        Color32::from_rgb(0xf7, 0xd7, 0x74),
        Color32::from_rgb(0xf0, 0x8a, 0x5d),
        Color32::from_rgb(0x8f, 0xd1, 0x6a),
        Color32::from_rgb(0x5f, 0xd4, 0xc4),
        Color32::from_rgb(0xff, 0x7a, 0xa8),
        Color32::from_rgb(0xc7, 0x92, 0xff),
        Color32::from_rgb(0xff, 0xd1, 0x66),
        Color32::from_rgb(0xf4, 0xa2, 0x59),
        Color32::from_rgb(0x9b, 0xd5, 0xff),
        Color32::from_rgb(0x6e, 0xc6, 0xff),
        Color32::from_rgb(0xa7, 0x8b, 0xfa),
        Color32::from_rgb(0xf4, 0x72, 0xb6),
        Color32::from_rgb(0xc3, 0xa3, 0x7a),
        Color32::from_rgb(0xe2, 0xe8, 0xf0),
        Color32::from_rgb(0x94, 0xa3, 0xb8),
        Color32::from_rgb(0xef, 0x83, 0x54),
    ];
    COLORS.get(n).copied().unwrap_or(NEUTRAL_400)
}

/// A light window that is off.
pub const LAMP_OFF: Color32 = Color32::from_rgb(0x12, 0x13, 0x18);

/// The space between the window's edges and what the app draws.
pub const MARGIN_X: i8 = 16;
pub const MARGIN_Y: i8 = 12;

/// Dark visuals with square corners.
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |style| {
        let v = &mut style.visuals;
        v.dark_mode = true;
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.extreme_bg_color = BG;
        v.faint_bg_color = SURFACE;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT_400;
        v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, ACCENT_400);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.window_stroke = Stroke::new(1.0, NEUTRAL_800);
        let w = &mut v.widgets;
        for s in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            s.corner_radius = CornerRadius::same(2);
        }
        w.noninteractive.bg_fill = SURFACE;
        w.noninteractive.bg_stroke = Stroke::new(1.0, NEUTRAL_900);
        w.noninteractive.fg_stroke = Stroke::new(1.0, NEUTRAL_400);
        w.inactive.bg_fill = NEUTRAL_900;
        w.inactive.weak_bg_fill = NEUTRAL_900;
        w.inactive.fg_stroke = Stroke::new(1.0, NEUTRAL_200);
        w.hovered.bg_fill = NEUTRAL_800;
        w.hovered.weak_bg_fill = NEUTRAL_800;
        w.hovered.bg_stroke = Stroke::new(1.0, NEUTRAL_700);
        w.hovered.fg_stroke = Stroke::new(1.0, NEUTRAL_100);
        w.active.bg_fill = NEUTRAL_700;
        w.active.weak_bg_fill = NEUTRAL_700;
        w.active.fg_stroke = Stroke::new(1.0, NEUTRAL_100);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.window_margin = egui::Margin::same(14);
        style.spacing.menu_margin = egui::Margin::same(8);
    });
}
