//! Keyboard parts, style parts and volumes (spec §6.2, middle band).

use egui::{RichText, Ui, pos2, vec2};
use fk_engine::conductor::Command;
use fk_engine::snapshot::DEFAULT_PART_VOLUME;
use fk_model::control::ControlAction;
use fk_model::insert::{InsertKind, InsertSettings};
use fk_model::mixer::MixTarget;
use fk_model::transport::Request;
use fk_model::zones::KeyboardPart;

use super::app::Frame;
use super::fader::{Axis, Ranged, fader, fader_u8};
use super::widgets::{Look, action, button, caption};
use super::{fonts, theme};

/// The keyboard parts the main screen shows (spec §6.2).
const SHOWN: [KeyboardPart; 3] = [
    KeyboardPart::Right1,
    KeyboardPart::Right2,
    KeyboardPart::Left,
];

/// The accompaniment parts, in channel order 9–16 (spec §1.3).
const STYLE_PARTS: [&str; 8] = [
    "acc-rhythm1",
    "acc-rhythm2",
    "acc-bass",
    "acc-chord1",
    "acc-chord2",
    "acc-pad",
    "acc-phrase1",
    "acc-phrase2",
];

pub fn part_key(part: KeyboardPart) -> &'static str {
    match part {
        KeyboardPart::Right1 => "part-right1",
        KeyboardPart::Right2 => "part-right2",
        KeyboardPart::Right3 => "part-right3",
        KeyboardPart::Left => "part-left",
    }
}

pub fn part_index(part: KeyboardPart) -> usize {
    match part {
        KeyboardPart::Right1 => 0,
        KeyboardPart::Right2 => 1,
        KeyboardPart::Right3 => 2,
        KeyboardPart::Left => 3,
    }
}

/// What the parts band keeps between frames.
#[derive(Default)]
pub struct PartsState {
    /// The part whose sound picker is open.
    pub picker: Option<KeyboardPart>,
    /// The master volume while its slider is held.
    master: Option<f32>,
    /// The part whose insert effect panel is open.
    pub fx: Option<KeyboardPart>,
    /// The insert settings of a slider being dragged: previewed every
    /// frame, saved once when the drag ends.
    fx_drag: Option<InsertSettings>,
    /// The organ and arpeggiator panels (Phase 7).
    pub(crate) tone: super::tone::ToneState,
    /// The first song channel the fader bank shows, when they do not all
    /// fit.
    song_first: usize,
}

/// Sends a slider's insert change: a preview while it is dragged, the
/// saved setting when the drag ends or a key moved it.
fn fx_gesture(
    f: &Frame<'_>,
    part: KeyboardPart,
    r: &egui::Response,
    changed: Option<InsertSettings>,
    drag: &mut Option<InsertSettings>,
) {
    if let Some(settings) = changed {
        // Held (pressed, before the drag threshold too), dragged, or the
        // drag's last frame (saved below).
        if r.dragged() || r.is_pointer_button_down_on() || r.drag_stopped() {
            *drag = Some(settings);
            if !r.drag_stopped() {
                f.send(Command::PreviewInsert { part, settings });
            }
        } else {
            f.send(Command::SetInsert { part, settings });
        }
    }
    if r.drag_stopped()
        && let Some(settings) = drag.take()
    {
        f.send(Command::SetInsert { part, settings });
    }
}

/// The insert kinds, in the order the panel lists them.
const KINDS: [InsertKind; 6] = [
    InsertKind::None,
    InsertKind::Rotary,
    InsertKind::Amp,
    InsertKind::Delay,
    InsertKind::Distortion,
    InsertKind::Phaser,
];

pub fn kind_key(kind: InsertKind) -> &'static str {
    match kind {
        InsertKind::None => "fx-kind-none",
        InsertKind::Rotary => "fx-kind-rotary",
        InsertKind::Amp => "fx-kind-amp",
        InsertKind::Delay => "fx-kind-delay",
        InsertKind::Distortion => "fx-kind-distortion",
        InsertKind::Phaser => "fx-kind-phaser",
    }
}

/// A parameter of a kind: its name, and whether it is an on/off switch
/// (on at 0.5 and above).
fn params(kind: InsertKind) -> &'static [(&'static str, bool)] {
    match kind {
        InsertKind::None => &[],
        InsertKind::Rotary => &[
            ("fx-rotary-drive", false),
            ("fx-rotary-balance", false),
            ("fx-rotary-depth", false),
        ],
        InsertKind::Amp => &[
            ("fx-amp-drive", false),
            ("fx-amp-bass", false),
            ("fx-amp-treble", false),
            ("fx-amp-level", false),
        ],
        InsertKind::Delay => &[
            ("fx-delay-time", false),
            ("fx-delay-feedback", false),
            ("fx-delay-ping-pong", true),
            ("fx-delay-tone", false),
        ],
        InsertKind::Distortion => &[
            ("fx-distortion-drive", false),
            ("fx-distortion-tone", false),
            ("fx-distortion-level", false),
            ("fx-distortion-hard", true),
        ],
        InsertKind::Phaser => &[
            ("fx-phaser-rate", false),
            ("fx-phaser-depth", false),
            ("fx-phaser-feedback", false),
            ("fx-phaser-stages", true),
        ],
    }
}

pub(crate) fn insert_of(f: &Frame<'_>, part: KeyboardPart) -> InsertSettings {
    f.snap
        .config
        .sound
        .inserts
        .get(part_index(part))
        .copied()
        .unwrap_or_default()
}

/// The insert effect panel of `part`; returns whether it stays open.
fn fx_panel(
    ctx: &egui::Context,
    f: &Frame<'_>,
    part: KeyboardPart,
    drag: &mut Option<InsertSettings>,
) -> bool {
    let t = f.t;
    let name = t.tr(part_key(part));
    let title = t.tr_args("fx-title", &[("part", name.as_str().into())]);
    let current = insert_of(f, part);
    let mut open = true;
    egui::Window::new(title)
        .id(egui::Id::unique("fx-panel"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            let send = |settings: InsertSettings| {
                if settings != current {
                    f.send(Command::SetInsert { part, settings });
                }
            };
            ui.horizontal_wrapped(|ui| {
                for kind in KINDS {
                    let text = t.tr(kind_key(kind));
                    let look = if kind == current.kind {
                        Look::On
                    } else {
                        Look::Plain
                    };
                    if button(ui, &text, &text, true, look, vec2(96.0, 24.0)).clicked() {
                        send(InsertSettings::for_kind(kind));
                    }
                }
            });
            if current.kind == InsertKind::None {
                return;
            }
            ui.add_space(6.0);
            egui::Grid::new("fx-params").num_columns(2).show(ui, |ui| {
                for (i, (key, switch)) in params(current.kind).iter().enumerate() {
                    let label = t.tr(key);
                    let Some(value) = current.params.get(i).copied() else {
                        continue;
                    };
                    ui.label(RichText::new(&label).font(fonts::regular(12.0)));
                    if *switch {
                        let on = value >= 0.5;
                        let look = if on { Look::On } else { Look::Plain };
                        let text = if on {
                            t.tr("part-on")
                        } else {
                            t.tr("part-off")
                        };
                        if button(ui, &text, &label, true, look, vec2(46.0, 24.0)).clicked() {
                            let mut s = current;
                            if let Some(p) = s.params.get_mut(i) {
                                *p = if on { 0.0 } else { 1.0 };
                            }
                            send(s);
                        }
                    } else {
                        let mut v = value;
                        let r = percent(&label).show(ui, &mut v);
                        let changed = r.changed().then(|| {
                            let mut s = drag.unwrap_or(current);
                            if let Some(p) = s.params.get_mut(i) {
                                *p = v;
                            }
                            s
                        });
                        fx_gesture(f, part, &r, changed, drag);
                    }
                    ui.end_row();
                }
                let label = t.tr("fx-mix");
                ui.label(RichText::new(&label).font(fonts::regular(12.0)));
                let mut mix = current.mix;
                let r = percent(&label).show(ui, &mut mix);
                let changed = r.changed().then(|| InsertSettings {
                    mix,
                    ..drag.unwrap_or(current)
                });
                fx_gesture(f, part, &r, changed, drag);
                ui.end_row();
            });
            if current.kind == InsertKind::Rotary {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    caption(ui, t.tr("fx-rotary-speed"));
                    let fast = f.snap.rotary_fast;
                    for (key, is_fast) in [("fx-rotary-slow", false), ("fx-rotary-fast", true)] {
                        let text = t.tr(key);
                        let look = if fast == is_fast {
                            Look::On
                        } else {
                            Look::Plain
                        };
                        if button(ui, &text, &text, true, look, vec2(64.0, 24.0)).clicked()
                            && fast != is_fast
                        {
                            f.send(Command::Control(ControlAction::RotarySpeed));
                        }
                    }
                });
            }
        });
    open
}

/// An effect parameter's fader.
fn percent(name: &str) -> Ranged<'_> {
    Ranged::new(name, 0.0..=1.0, 0.0).bare(|v| format!("{:.0}%", v * 100.0))
}

/// A channel strip's size, and its volume fader's length.
/// The fader bank's columns: their width, the gap between the columns
/// of a group, and the room between groups (a divider in its middle).
pub const COLUMN_W: f32 = 44.0;
/// A song channel's column when more than eight channels play, and the
/// narrowest a column gets (a fader's width).
const NARROW_W: f32 = 34.0;
const COLUMN_MIN: f32 = 28.0;
/// The bank's width with the eight style parts at full width, and the
/// room beside it (what the transport block may take beyond the wing).
pub const BANK_WIDTH: f32 =
    2.0 * (3.0 * COLUMN_W + 2.0 * GAP) + 2.0 * GROUP_GAP + 8.0 * COLUMN_W + 7.0 * GAP + 24.0 + 14.0;
/// The widest a column grows in a wide bank.
const COLUMN_MAX: f32 = 68.0;
/// The columns' width in a bank `width` points wide: the fourteen of
/// them share what is over the bank's width in the design's window,
/// keeping some for the gaps.
fn column_width(width: f32) -> f32 {
    const DESIGN: f32 = 890.0;
    (COLUMN_W + (width - DESIGN) * 0.7 / 14.0).clamp(COLUMN_W, COLUMN_MAX)
}
const GAP: f32 = 8.0;
const GROUP_GAP: f32 = 24.0;
/// The bank's header, the strip display under each fader, and the keys
/// under it.
const HEADER_H: f32 = 22.0;
const LCD_H: f32 = 30.0;
const KEYS_H: f32 = 22.0;
/// A column's M and S keys and the room between them.
const MS: egui::Vec2 = egui::Vec2::new(20.0, 22.0);
/// A fader never shorter than this.
pub const FADER_MIN: f32 = 48.0;
/// The bank's height that leaves its faders `length` long.
pub const fn bank_height(length: f32) -> f32 {
    length + 16.0 + HEADER_H + 6.0 + 6.0 + LCD_H + 6.0 + KEYS_H
}

/// A recessed well the bank and the transport block sit in.
pub(crate) fn well(ui: &Ui, rect: egui::Rect) {
    let p = ui.painter();
    p.rect_filled(rect, egui::CornerRadius::same(6), theme::WELL);
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(6),
        egui::Stroke::new(1.0, theme::WELL_EDGE),
        egui::StrokeKind::Inside,
    );
}

fn small_caption(ui: &mut Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(fonts::semibold(10.0))
                .color(theme::NEUTRAL_500),
        )
        .selectable(false),
    );
}

/// Opens what a click on a part's sound opens: its sound picker, or its
/// organ panel for an organ part.
pub(crate) fn open_sound(f: &Frame<'_>, state: &mut PartsState, part: KeyboardPart) {
    let index = part_index(part);
    if super::tone::organ_of(f, part).is_some() && plugin_none(f, index) {
        state.tone.organ = Some(part);
    } else {
        state.picker = Some(part);
    }
}

/// Whether the part's arpeggiator is on.
pub(crate) fn arp_of(f: &Frame<'_>, part: KeyboardPart) -> bool {
    super::tone::arp_of(f, part).on
}

/// What a part's display shows: its icon and colour, its sound's name,
/// and the line under it.
pub(crate) fn display_of(
    f: &Frame<'_>,
    part: KeyboardPart,
) -> (&'static str, egui::Color32, String, String) {
    let t = f.t;
    let index = part_index(part);
    let plugin = f
        .snap
        .config
        .sound
        .keyboard_plugins
        .get(index)
        .cloned()
        .flatten();
    if let Some(p) = plugin {
        let shown = if f.snap.keyboard_plugins_live.get(index) == Some(&true) {
            p.name
        } else {
            t.tr_args("part-plugin-starting", &[("name", p.name.as_str().into())])
        };
        return (
            egui_phosphor::regular::PLUGS,
            theme::NEUTRAL_300,
            shown,
            t.tr("strip-plugin"),
        );
    }
    if super::tone::organ_of(f, part).is_some() {
        return (
            egui_phosphor::regular::FADERS,
            theme::family_color(2),
            t.tr("part-organ"),
            String::new(),
        );
    }
    let name = f
        .snap
        .keyboard
        .get(index)
        .cloned()
        .flatten()
        .unwrap_or_else(|| t.tr("part-no-sound"));
    let entries = super::picker::entries(&f.snap.sources);
    let groups = super::picker::group(&entries, &f.snap.config.sound.drum_bank_msbs, "");
    let plays = f.snap.keyboard_choices.get(index).and_then(Option::as_ref);
    match plays.and_then(|c| super::picker::position(&groups, c)) {
        Some((family, n, count)) => {
            let (icon, color) = super::picker::family_icon(family);
            let line = t.tr_args(
                "strip-position",
                &[
                    ("family", t.tr(super::picker::family_key(family)).into()),
                    ("n", n.into()),
                    ("count", count.into()),
                ],
            );
            (icon, color, name, line)
        }
        None => (
            egui_phosphor::regular::MUSIC_NOTE,
            theme::NEUTRAL_400,
            name,
            String::new(),
        ),
    }
}

/// Picks the sound before or after the part's own, as the picker would.
pub(crate) fn step_sound(f: &Frame<'_>, part: KeyboardPart, forward: bool) {
    let entries = super::picker::entries(&f.snap.sources);
    let groups = super::picker::group(&entries, &f.snap.config.sound.drum_bank_msbs, "");
    let index = part_index(part);
    // A plugin or organ part steps from the start of the list.
    let current = if plugin_none(f, index) && super::tone::organ_of(f, part).is_none() {
        f.snap.keyboard_choices.get(index).and_then(Option::as_ref)
    } else {
        None
    };
    if let Some(e) = super::picker::step(&groups, current, forward) {
        super::picker::choose_for_part(f, part, e);
    }
}

/// The strip display under a fader: its name and its value, in a small
/// glass cell.
/// The name is announced unless `quiet` (a part whose ON key carries it).
fn lcd(ui: &mut Ui, rect: egui::Rect, name: &str, value: &str, quiet: bool) {
    let p = ui.painter();
    p.rect_filled(
        rect.expand(1.5),
        egui::CornerRadius::same(4),
        theme::KEY_RIM,
    );
    p.rect_filled(rect, egui::CornerRadius::same(3), theme::GLASS);
    let name_font = fonts::semibold(9.5);
    let shown = super::display::fit(ui, name, &name_font, rect.width() - 4.0);
    let at = ui.painter().with_clip_rect(rect).text(
        pos2(rect.center().x, rect.top() + 9.0),
        egui::Align2::CENTER_CENTER,
        shown,
        name_font,
        theme::NEUTRAL_200,
    );
    if !quiet {
        let id = ui.scope_id().with(("lcd", rect.min.x as i32));
        let r = ui.interact(at, id, egui::Sense::hover());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
    }
    let font = fonts::medium(9.5);
    let w = {
        let cell = ui.fonts_mut(|f| {
            ('0'..='9')
                .map(|c| f.glyph_width(&font, c))
                .fold(0.0_f32, f32::max)
        });
        value
            .chars()
            .map(|c| {
                if c.is_ascii_digit() {
                    cell
                } else {
                    ui.fonts_mut(|f| f.glyph_width(&font, c))
                }
            })
            .sum::<f32>()
    };
    super::display::digits(
        ui,
        pos2(rect.center().x - w / 2.0, rect.bottom() - 9.0),
        value,
        &font,
        theme::GLASS_LABEL,
    );
}

/// One column of the bank: the fader drawn by `fader`, the strip display,
/// and the keys drawn by `keys`, from `x` in `area`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn column(
    ui: &mut Ui,
    area: egui::Rect,
    x: f32,
    width: f32,
    name: &str,
    value: &str,
    fader: impl FnOnce(&mut Ui, f32),
    keys: impl FnOnce(&mut Ui),
) {
    strip(ui, area, x, width, (name, value, false), fader, keys);
}

/// A column whose strip display is not announced.
fn quiet_column(
    ui: &mut Ui,
    area: egui::Rect,
    (x, width): (f32, f32),
    name: &str,
    value: &str,
    fader: impl FnOnce(&mut Ui, f32),
    keys: impl FnOnce(&mut Ui),
) {
    strip(ui, area, x, width, (name, value, true), fader, keys);
}

fn strip(
    ui: &mut Ui,
    area: egui::Rect,
    x: f32,
    width: f32,
    (name, value, quiet): (&str, &str, bool),
    fader: impl FnOnce(&mut Ui, f32),
    keys: impl FnOnce(&mut Ui),
) {
    let length = (area.height() - 6.0 - LCD_H - 6.0 - KEYS_H).max(FADER_MIN);
    let fader_rect = egui::Rect::from_min_size(pos2(x, area.top()), vec2(width, length));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(fader_rect)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    fader(&mut child, length);
    let lcd_rect =
        egui::Rect::from_min_size(pos2(x, fader_rect.bottom() + 6.0), vec2(width, LCD_H));
    lcd(ui, lcd_rect, name, value, quiet);
    let keys_rect =
        egui::Rect::from_min_size(pos2(x, lcd_rect.bottom() + 6.0), vec2(width, KEYS_H));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(keys_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 4.0;
    keys(&mut child);
}

/// A group's header: its caption and, when given, a Reset key named
/// `reset` (enabled when `active`); whether that key was clicked.
fn header(
    ui: &mut Ui,
    f: &Frame<'_>,
    rect: egui::Rect,
    caption: &str,
    reset: Option<(&str, bool)>,
) -> bool {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    small_caption(&mut child, caption);
    let Some((label, active)) = reset else {
        return false;
    };
    child
        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            action(ui, &f.t.tr("mix-reset"), label, active, vec2(0.0, 20.0)).clicked()
        })
        .inner
}

fn volume_text(v: u8) -> String {
    v.to_string()
}

/// The fader bank (cockpit panel design): Right 1, Right 2 and Left; the
/// eight style parts (or the song's channels); the keyboard, style and
/// master volumes. Every column has the same width and fader length.
pub fn fader_bank(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState, rect: egui::Rect) {
    let t = f.t;
    well(ui, rect);
    let inner = rect.shrink2(vec2(12.0, 8.0));
    let col = column_width(rect.width());
    let song = f.snap.front == fk_engine::snapshot::Front::Song && f.snap.song.is_some();
    let channels: Vec<u8> = match (&f.snap.song, song) {
        (Some(s), true) => (0u8..)
            .zip(s.channels.iter())
            .filter(|(_, c)| c.has_notes)
            .map(|(ch, _)| ch)
            .collect(),
        _ => Vec::new(),
    };
    // The song channels that fit at a fader's width, a page at a time.
    let room_guess = rect.width() - 24.0 - 2.0 * (3.0 * col + 2.0 * GAP) - 2.0 * GROUP_GAP;
    let per_page = (((room_guess + 2.0) / (COLUMN_MIN + 2.0)).floor() as usize).max(1);
    let paged = song && channels.len() > per_page;
    let last_first = channels.len().saturating_sub(per_page);
    state.song_first = if paged {
        state.song_first.min(last_first)
    } else {
        0
    };
    let page: Vec<u8> = channels
        .iter()
        .copied()
        .skip(state.song_first)
        .take(if paged { per_page } else { channels.len() })
        .collect();
    let middle = if song { page.len() } else { STYLE_PARTS.len() };
    let side_w = 3.0 * col + 2.0 * GAP;
    let middle_room = inner.width() - 2.0 * side_w - 2.0 * GROUP_GAP;
    // The middle group's columns narrow to share its room, never under a
    // fader's width.
    let widest = if song && middle > 8 {
        NARROW_W.max(col - 10.0)
    } else {
        col
    };
    let fit = (middle_room - 2.0 * (middle as f32 - 1.0)) / middle.max(1) as f32;
    let middle_w = fit.clamp(COLUMN_MIN, widest);
    // The middle group's gap spreads its columns over its room.
    let middle_gap = if middle > 1 {
        ((middle_room - middle as f32 * middle_w) / (middle as f32 - 1.0)).max(2.0)
    } else {
        0.0
    };
    let body =
        egui::Rect::from_min_max(pos2(inner.left(), inner.top() + HEADER_H + 6.0), inner.max);
    let header_rect =
        |x: f32, w: f32| egui::Rect::from_min_size(pos2(x, inner.top()), vec2(w, HEADER_H));
    let divider = |ui: &Ui, x: f32| {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(pos2(x, inner.top() + 4.0), vec2(1.0, inner.height() - 8.0)),
            0.0,
            theme::NEUTRAL_800,
        );
    };
    // The keyboard parts.
    let mut x = inner.left();
    let away = SHOWN
        .iter()
        .any(|p| f.snap.part_volumes.get(part_index(*p)).copied() != Some(DEFAULT_PART_VOLUME));
    let label = t.tr("mix-reset-keyboard");
    if header(
        ui,
        f,
        header_rect(x, side_w),
        &t.tr("volume-keyboard").to_uppercase(),
        Some((&label, away)),
    ) {
        for part in SHOWN {
            f.send(Command::SetPartVolume {
                part,
                value: DEFAULT_PART_VOLUME,
            });
        }
    }
    for part in SHOWN {
        let index = part_index(part);
        let name = t.tr(part_key(part));
        let current = f
            .snap
            .part_volumes
            .get(index)
            .copied()
            .unwrap_or(DEFAULT_PART_VOLUME);
        quiet_column(
            ui,
            body,
            (x, col),
            &name,
            &volume_text(current),
            |ui, length| {
                let mut value = current;
                let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
                let r = fader_u8(ui, &mut value, Axis::Vertical, length, false, &label);
                if r.changed() && value != current {
                    f.send(Command::SetPartVolume { part, value });
                }
            },
            |ui| {
                if part == KeyboardPart::Right1 {
                    return;
                }
                let on = f.snap.zones.enabled.contains(part);
                let (text, look) = if on {
                    (t.tr("part-on"), Look::On)
                } else {
                    (t.tr("part-off"), Look::Plain)
                };
                if button(ui, &text, &name, true, look, vec2(col, KEYS_H)).clicked() {
                    let mut zones = f.snap.zones;
                    if on {
                        zones.enabled.remove(part);
                    } else {
                        zones.enabled.insert(part);
                    }
                    f.send(Command::SetZones(zones));
                }
            },
        );
        x += col + GAP;
    }
    x += GROUP_GAP - GAP;
    divider(ui, x - GROUP_GAP / 2.0);
    // The style parts, or the song's channels.
    let middle_x = x;
    let middle_w_total = middle_room;
    if song {
        let any = f.snap.song_overrides.iter().any(Option::is_some);
        let label = t.tr("mix-reset-song");
        if header(
            ui,
            f,
            header_rect(middle_x, middle_w_total),
            &t.tr("song-group").to_uppercase(),
            Some((&label, any)),
        ) {
            f.send(Command::ResetMix { song: true });
        }
        if paged {
            let keys = egui::Rect::from_min_size(
                pos2(middle_x + 64.0, inner.top() + 1.0),
                vec2(70.0, HEADER_H - 2.0),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(keys)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 4.0;
            let arrow = vec2(30.0, HEADER_H - 2.0);
            let prev = t.tr("song-channels-previous");
            let first = state.song_first;
            if action(
                &mut child,
                egui_phosphor::regular::CARET_LEFT,
                &prev,
                first > 0,
                arrow,
            )
            .clicked()
            {
                state.song_first = first.saturating_sub(per_page);
            }
            let next = t.tr("song-channels-next");
            let more = first < last_first;
            if action(
                &mut child,
                egui_phosphor::regular::CARET_RIGHT,
                &next,
                more,
                arrow,
            )
            .clicked()
            {
                state.song_first = (first + per_page).min(last_first);
            }
        }
        for ch in &page {
            super::song::bank_channel(ui, f, *ch, body, x, middle_w);
            x += middle_w + middle_gap;
        }
    } else {
        let any = f.snap.style_overrides.iter().any(Option::is_some);
        let label = t.tr("mix-reset-style");
        if header(
            ui,
            f,
            header_rect(middle_x, middle_w_total),
            &t.tr("style-parts"),
            Some((&label, any)),
        ) {
            f.send(Command::ResetMix { song: false });
        }
        for (p, key) in STYLE_PARTS.iter().enumerate() {
            style_column(ui, f, p, key, body, (x, middle_w));
            x += middle_w + middle_gap;
        }
    }
    let x = middle_x + middle_room + GROUP_GAP;
    divider(ui, x - GROUP_GAP / 2.0);
    header(ui, f, header_rect(x, side_w), &t.tr("volume"), None);
    group_columns(ui, f, state, body, (x, col));
}

fn style_column(
    ui: &mut Ui,
    f: &Frame<'_>,
    p: usize,
    key: &str,
    body: egui::Rect,
    (x, width): (f32, f32),
) {
    // M and S share the column: 20 points each, less when it is narrow.
    let ms = vec2(
        ((width - 4.0) / 2.0).clamp((width - 2.0).min(2.0 * MS.x) / 2.0, 28.0),
        MS.y,
    );
    let t = f.t;
    let short = t.tr(&format!("{key}-short"));
    let name = t.tr(key);
    let current = f.c.telemetry().style_volume(p as u8);
    column(
        ui,
        body,
        x,
        width,
        &short,
        &volume_text(current),
        |ui, length| {
            let target = MixTarget::Style(p as u8);
            let overridden = f.snap.style_overrides.get(p).copied().flatten().is_some();
            let mut value = current;
            let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
            mix_fader(ui, f, target, &mut value, overridden, &label, length);
        },
        |ui| {
            ui.spacing_mut().item_spacing.x = (width - 2.0 * ms.x).clamp(2.0, 4.0);
            let muted = f.snap.transport.mutes & (1 << p) != 0;
            let accessible = if muted {
                t.tr_args("acc-muted", &[("name", name.as_str().into())])
            } else {
                name.clone()
            };
            let look = if muted { Look::Muted } else { Look::Plain };
            if button(ui, &t.tr("mix-mute"), &accessible, true, look, ms).clicked() {
                f.send(Command::Transport(Request::ToggleMute(p as u8)));
            }
            let soloed = f.snap.transport.solos & (1 << p) != 0;
            let (accessible, look) = if soloed {
                (
                    t.tr_args("acc-soloed", &[("name", name.as_str().into())]),
                    Look::Solo,
                )
            } else {
                (
                    t.tr_args("acc-solo", &[("name", name.as_str().into())]),
                    Look::Plain,
                )
            };
            if button(ui, &t.tr("mix-solo"), &accessible, true, look, ms).clicked() {
                f.send(Command::Transport(Request::ToggleSolo(p as u8)));
            }
        },
    );
}

/// The keyboard, style and master volumes, each with its level in dB.
fn group_columns(
    ui: &mut Ui,
    f: &Frame<'_>,
    state: &mut PartsState,
    body: egui::Rect,
    (x, col): (f32, f32),
) {
    let t = f.t;
    let mut x = x;
    for (group, key) in [(0u8, "volume-keyboard-short"), (1u8, "volume-style-short")] {
        let full = t.tr(if group == 0 {
            "volume-keyboard"
        } else {
            "volume-style"
        });
        let gain = f
            .snap
            .group_volumes
            .get(usize::from(group))
            .copied()
            .unwrap_or(1.0);
        column(
            ui,
            body,
            x,
            col,
            &t.tr(key),
            &super::format::db(gain),
            |ui, length| {
                let mut gain = gain;
                let label = t.tr_args("volume-of", &[("name", full.as_str().into())]);
                if fader(ui, &mut gain, Axis::Vertical, length, false, &label).changed() {
                    f.send(Command::SetGroupVolume { group, gain });
                }
            },
            |_| {},
        );
        x += col + GAP;
    }
    let full = t.tr("volume-master");
    let saved = f.snap.config.sound.master_volume;
    if state.master.is_some_and(|m| (m - saved).abs() < 1e-4) {
        state.master = None;
    }
    let shown = state.master.unwrap_or(saved);
    column(
        ui,
        body,
        x,
        col,
        &t.tr("volume-master-short"),
        &super::format::db(shown),
        |ui, length| {
            let mut master = shown;
            let label = t.tr_args("volume-of", &[("name", full.as_str().into())]);
            let r = fader(ui, &mut master, Axis::Vertical, length, false, &label);
            if r.changed() {
                state.master = Some(master);
            }
            // One configuration change per gesture, not one per frame.
            if (r.drag_stopped() || (r.changed() && !r.dragged()))
                && let Some(m) = state.master
            {
                let mut cfg = (*f.snap.config).clone();
                cfg.sound.master_volume = m;
                f.send(Command::SetConfig(Box::new(cfg)));
            }
        },
        |_| {},
    );
}

/// A part mixer fader: moving it overrides the file's volume, a double
/// click gives the part back to the file (R69).
pub fn mix_fader(
    ui: &mut Ui,
    f: &Frame<'_>,
    target: MixTarget,
    value: &mut u8,
    overridden: bool,
    label: &str,
    length: f32,
) {
    // A double click always gives the part back: its first click may not
    // have reached the snapshot yet.
    let r = fader_u8(ui, value, Axis::Vertical, length, overridden, label);
    if r.double_clicked() {
        f.send(Command::SetMixVolume {
            target,
            value: None,
        });
    } else if r.changed() {
        f.send(Command::SetMixVolume {
            target,
            value: Some(*value),
        });
    }
}

/// The panels the parts open: the insert effect, the organ and the
/// arpeggiator.
pub fn panels(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState) {
    if let Some(part) = state.fx
        && !fx_panel(ui.ctx(), f, part, &mut state.fx_drag)
    {
        state.fx = None;
    }
    if let Some(part) = state.tone.organ {
        let mut pick = false;
        if !super::tone::organ_panel(ui.ctx(), f, part, &mut pick) {
            state.tone.organ = None;
        }
        if pick {
            state.picker = Some(part);
        }
    }
    if let Some(part) = state.tone.arp
        && !super::tone::arp_panel(ui.ctx(), f, part)
    {
        state.tone.arp = None;
    }
}

pub(crate) fn plugin_none(f: &Frame<'_>, index: usize) -> bool {
    f.snap
        .config
        .sound
        .keyboard_plugins
        .get(index)
        .is_none_or(Option::is_none)
}
