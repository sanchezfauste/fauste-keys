//! Keyboard parts, style parts and volumes (spec §6.2, middle band).

use egui::{RichText, Slider, Ui, pos2, vec2};
use fk_engine::conductor::Command;
use fk_engine::snapshot::DEFAULT_PART_VOLUME;
use fk_model::control::ControlAction;
use fk_model::insert::{InsertKind, InsertSettings};
use fk_model::mixer::MixTarget;
use fk_model::transport::Request;
use fk_model::zones::KeyboardPart;

use super::app::Frame;
use super::fader::{Axis, fader, fader_u8};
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
    tone: super::tone::ToneState,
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

fn insert_of(f: &Frame<'_>, part: KeyboardPart) -> InsertSettings {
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
                        let r = slider(ui, &mut v, 1.0, &label);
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
                let r = slider(ui, &mut mix, 1.0, &label);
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

fn slider(ui: &mut Ui, value: &mut f32, max: f32, name: &str) -> egui::Response {
    let r = ui.add_sized(
        vec2(140.0, 18.0),
        Slider::new(value, 0.0..=max).show_value(false),
    );
    let v = f64::from(*value);
    r.widget_info(|| egui::WidgetInfo::slider(true, v, name));
    r
}

/// A channel strip's size, and its volume fader's length.
/// A channel strip's width, its tallest and shortest heights (the band
/// shrinks to leave the on-screen keyboard its room), and the room kept
/// for the keyboard below it.
const STRIP_W: f32 = 232.0;
const STRIP_MAX: f32 = 246.0;
const STRIP_MIN: f32 = 176.0;
const KEYBOARD_ROOM: f32 = 150.0;
/// What a strip's fader and a mixer fader leave of the strip's height.
const STRIP_FADER_LESS: f32 = 96.0;
const MIX_FADER_LESS: f32 = 110.0;
/// The song channels' faders (the song view's strip).
pub const SONG_FADER: f32 = 72.0;
const SMALL: egui::Vec2 = egui::Vec2::new(22.0, 22.0);
/// A mixer channel's M and S keys: side by side within its width.
const MS: egui::Vec2 = egui::Vec2::new(18.0, 22.0);
const ARROW: egui::Vec2 = egui::Vec2::new(34.0, 32.0);

/// A recessed well the strips and the mixer sit in.
fn well(ui: &mut Ui, size: egui::Vec2, add: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, egui::CornerRadius::same(6), theme::WELL);
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(6),
        egui::Stroke::new(1.0, theme::WELL_EDGE),
        egui::StrokeKind::Inside,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(10.0, 8.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    add(&mut child);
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

/// What a part's display shows: its icon and colour, its sound's name,
/// and the line under it.
fn display_of(f: &Frame<'_>, part: KeyboardPart) -> (&'static str, egui::Color32, String, String) {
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
    let chosen = f.snap.config.sound.keyboard.get(index).cloned().flatten();
    match chosen
        .as_ref()
        .and_then(|c| super::picker::position(&groups, c))
    {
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

/// The part's display: a click opens its sound picker (its organ panel
/// for an organ part).
fn display(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState, part: KeyboardPart) {
    let t = f.t;
    let (icon, color, shown, line) = display_of(f, part);
    let size = vec2(ui.available_width(), 58.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let part_name = t.tr(part_key(part));
    let name = t.tr_args(
        "part-sound",
        &[
            ("part", part_name.as_str().into()),
            ("name", shown.as_str().into()),
        ],
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let p = ui.painter();
    p.rect_filled(
        rect.expand(2.0),
        egui::CornerRadius::same(5),
        theme::KEY_RIM,
    );
    p.rect_filled(rect, egui::CornerRadius::same(4), theme::GLASS);
    if r.hovered() {
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(4),
            egui::Stroke::new(1.0, theme::GLASS_LABEL),
            egui::StrokeKind::Inside,
        );
    }
    let tile = egui::Rect::from_min_size(rect.left_top() + vec2(9.0, 11.0), vec2(36.0, 36.0));
    p.rect_filled(tile, egui::CornerRadius::same(5), color);
    p.text(
        tile.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        fonts::icon_fill(22.0),
        theme::GLASS,
    );
    let x = tile.right() + 10.0;
    let width = rect.right() - x - 6.0;
    let title = ui.fonts_mut(|fo| {
        fo.layout(
            shown.clone(),
            fonts::semibold(14.0),
            theme::TEXT,
            f32::INFINITY,
        )
    });
    let clip = egui::Rect::from_min_max(pos2(x, rect.top()), pos2(x + width, rect.bottom()));
    let painter = ui.painter().with_clip_rect(clip);
    let y = if line.is_empty() {
        rect.center().y
    } else {
        rect.center().y - 8.0
    };
    painter.galley(pos2(x, y - title.size().y / 2.0), title, theme::TEXT);
    if !line.is_empty() {
        let at = painter.text(
            pos2(x, rect.center().y + 11.0),
            egui::Align2::LEFT_CENTER,
            &line,
            fonts::medium(11.0),
            theme::GLASS_LABEL,
        );
        let id = r.id.with("position");
        let l = ui.interact(at, id, egui::Sense::hover());
        l.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &line));
    }
    if r.clicked() {
        let index = part_index(part);
        if super::tone::organ_of(f, part).is_some() && plugin_none(f, index) {
            state.tone.organ = Some(part);
        } else {
            state.picker = Some(part);
        }
    }
}

/// Picks the sound before or after the part's own, as the picker would.
fn step_sound(f: &Frame<'_>, part: KeyboardPart, forward: bool) {
    let entries = super::picker::entries(&f.snap.sources);
    let groups = super::picker::group(&entries, &f.snap.config.sound.drum_bank_msbs, "");
    let index = part_index(part);
    // A plugin or organ part steps from the start of the list.
    let current = if plugin_none(f, index) && super::tone::organ_of(f, part).is_none() {
        f.snap.config.sound.keyboard.get(index).cloned().flatten()
    } else {
        None
    };
    if let Some(e) = super::picker::step(&groups, current.as_ref(), forward) {
        super::picker::choose_for_part(f, part, e);
    }
}

fn keyboard_strip(
    ui: &mut Ui,
    f: &Frame<'_>,
    state: &mut PartsState,
    part: KeyboardPart,
    height: f32,
) {
    let t = f.t;
    let name = t.tr(part_key(part));
    let index = part_index(part);
    well(ui, vec2(STRIP_W, height), |ui| {
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            small_caption(ui, &name.to_uppercase());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if part != KeyboardPart::Right1 {
                    let on = f.snap.zones.enabled.contains(part);
                    let (text, look) = if on {
                        (t.tr("part-on"), Look::On)
                    } else {
                        (t.tr("part-off"), Look::Plain)
                    };
                    if button(ui, &text, &name, true, look, vec2(46.0, 26.0)).clicked() {
                        let mut zones = f.snap.zones;
                        if on {
                            zones.enabled.remove(part);
                        } else {
                            zones.enabled.insert(part);
                        }
                        f.send(Command::SetZones(zones));
                    }
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(STRIP_W - 20.0 - 40.0);
                ui.spacing_mut().item_spacing = vec2(5.0, 7.0);
                display(ui, f, state, part);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let prev = t.tr_args("strip-previous", &[("part", name.as_str().into())]);
                    if action(ui, egui_phosphor::regular::CARET_LEFT, &prev, true, ARROW).clicked()
                    {
                        step_sound(f, part, false);
                    }
                    let next = t.tr_args("strip-next", &[("part", name.as_str().into())]);
                    if action(ui, egui_phosphor::regular::CARET_RIGHT, &next, true, ARROW).clicked()
                    {
                        step_sound(f, part, true);
                    }
                    effect_key(ui, f, state, part, &name);
                    if part != KeyboardPart::Left {
                        arp_key(ui, f, state, part, &name);
                    }
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    small_caption(ui, &t.tr("strip-octave"));
                    let octave = f.snap.octaves.get(index).copied().unwrap_or(0);
                    let down = t.tr_args("strip-octave-down", &[("part", name.as_str().into())]);
                    if action(ui, "−", &down, octave > -2, SMALL).clicked() {
                        f.send(Command::SetOctave {
                            part,
                            octave: octave - 1,
                        });
                    }
                    let shown = match octave {
                        0 => "0".to_owned(),
                        o if o < 0 => format!("−{}", o.unsigned_abs()),
                        o => format!("+{o}"),
                    };
                    ui.add_sized(
                        vec2(22.0, 22.0),
                        egui::Label::new(RichText::new(shown).font(fonts::semibold(12.0)))
                            .selectable(false),
                    );
                    let up = t.tr_args("strip-octave-up", &[("part", name.as_str().into())]);
                    if action(ui, "+", &up, octave < 2, SMALL).clicked() {
                        f.send(Command::SetOctave {
                            part,
                            octave: octave + 1,
                        });
                    }
                });
            });
            let current = f
                .snap
                .part_volumes
                .get(index)
                .copied()
                .unwrap_or(DEFAULT_PART_VOLUME);
            let mut value = current;
            let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                let r = fader_u8(
                    ui,
                    &mut value,
                    Axis::Vertical,
                    height - STRIP_FADER_LESS,
                    false,
                    &label,
                );
                if r.changed() && value != current {
                    f.send(Command::SetPartVolume { part, value });
                }
            });
        });
    });
}

/// The insert effect key, or the plugin window key of a plugin part.
fn effect_key(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState, part: KeyboardPart, name: &str) {
    let t = f.t;
    let index = part_index(part);
    if !plugin_none(f, index) {
        let live = f.snap.keyboard_plugins_live.get(index) == Some(&true);
        let open = f.snap.keyboard_plugin_windows.get(index) == Some(&true);
        let label = t.tr_args("plugin-window-of", &[("part", name.into())]);
        let look = if open { Look::On } else { Look::Plain };
        if button(
            ui,
            &t.tr("plugin-window-button"),
            &label,
            live,
            look,
            vec2(46.0, 32.0),
        )
        .clicked()
        {
            f.send(Command::SetPluginWindow { part, open: !open });
        }
        return;
    }
    let insert = insert_of(f, part);
    let kind = t.tr(kind_key(insert.kind));
    let fx_name = t.tr_args(
        "fx-of",
        &[("part", name.into()), ("kind", kind.as_str().into())],
    );
    let look = if insert.kind == InsertKind::None {
        Look::Plain
    } else {
        Look::On
    };
    if button(
        ui,
        &t.tr("fx-button"),
        &fx_name,
        true,
        look,
        vec2(40.0, 32.0),
    )
    .clicked()
    {
        state.fx = Some(part);
    }
}

fn arp_key(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState, part: KeyboardPart, name: &str) {
    let t = f.t;
    let on = super::tone::arp_of(f, part).on;
    let state_text = if on {
        t.tr("arp-state-on")
    } else {
        t.tr("arp-state-off")
    };
    let label = t.tr_args(
        "arp-of",
        &[("part", name.into()), ("state", state_text.as_str().into())],
    );
    let look = if on { Look::On } else { Look::Plain };
    if button(
        ui,
        &t.tr("arp-button"),
        &label,
        true,
        look,
        vec2(44.0, 32.0),
    )
    .clicked()
    {
        state.tone.arp = Some(part);
    }
}

/// One mixer channel: its name over its fader, and what goes under it.
fn channel(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(38.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.vertical_centered(|ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(name)
                        .font(fonts::semibold(10.0))
                        .color(theme::NEUTRAL_300),
                )
                .selectable(false),
            );
            add(ui);
        });
    });
}

fn style_mixer(ui: &mut Ui, f: &Frame<'_>, length: f32) {
    let t = f.t;
    for (p, key) in STYLE_PARTS.iter().enumerate() {
        let short = t.tr(&format!("{key}-short"));
        channel(ui, &short, |ui| {
            let name = t.tr(key);
            let target = MixTarget::Style(p as u8);
            let overridden = f.snap.style_overrides.get(p).copied().flatten().is_some();
            let mut value = f.c.telemetry().style_volume(p as u8);
            let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
            mix_fader(ui, f, target, &mut value, overridden, &label, length);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let muted = f.snap.transport.mutes & (1 << p) != 0;
                let accessible = if muted {
                    t.tr_args("acc-muted", &[("name", name.as_str().into())])
                } else {
                    name.clone()
                };
                let look = if muted { Look::Muted } else { Look::Plain };
                if button(ui, &t.tr("mix-mute"), &accessible, true, look, MS).clicked() {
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
                if button(ui, &t.tr("mix-solo"), &accessible, true, look, MS).clicked() {
                    f.send(Command::Transport(Request::ToggleSolo(p as u8)));
                }
            });
        });
    }
}

/// The keyboard, style and master volumes, each with its level in dB.
fn group_faders(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState, length: f32) {
    let t = f.t;
    for (group, key) in [(0u8, "volume-keyboard-short"), (1u8, "volume-style-short")] {
        let full = t.tr(if group == 0 {
            "volume-keyboard"
        } else {
            "volume-style"
        });
        channel(ui, &t.tr(key), |ui| {
            let mut gain = f
                .snap
                .group_volumes
                .get(usize::from(group))
                .copied()
                .unwrap_or(1.0);
            let label = t.tr_args("volume-of", &[("name", full.as_str().into())]);
            if fader(ui, &mut gain, Axis::Vertical, length, false, &label).changed() {
                f.send(Command::SetGroupVolume { group, gain });
            }
            level(ui, gain);
        });
    }
    let full = t.tr("volume-master");
    channel(ui, &t.tr("volume-master-short"), |ui| {
        let saved = f.snap.config.sound.master_volume;
        if state.master.is_some_and(|m| (m - saved).abs() < 1e-4) {
            state.master = None;
        }
        let mut master = state.master.unwrap_or(saved);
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
        level(ui, master);
    });
}

fn level(ui: &mut Ui, gain: f32) {
    ui.add(
        egui::Label::new(
            RichText::new(super::format::db(gain))
                .font(fonts::medium(10.0))
                .color(theme::NEUTRAL_500),
        )
        .selectable(false),
    );
}

fn mixer(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState, height: f32) {
    let t = f.t;
    let size = vec2(ui.available_width(), height);
    let length = height - MIX_FADER_LESS;
    well(ui, size, |ui| {
        ui.horizontal(|ui| {
            ui.set_height(24.0);
            small_caption(ui, &t.tr("style-parts"));
            let any = f.snap.style_overrides.iter().any(Option::is_some);
            let label = t.tr("mix-reset-style");
            if action(ui, &t.tr("mix-reset"), &label, any, vec2(0.0, 22.0)).clicked() {
                f.send(Command::ResetMix { song: false });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let away = SHOWN.iter().any(|p| {
                    f.snap.part_volumes.get(part_index(*p)).copied() != Some(DEFAULT_PART_VOLUME)
                });
                let label = t.tr("mix-reset-keyboard");
                if action(ui, &t.tr("mix-reset"), &label, away, vec2(0.0, 22.0)).clicked() {
                    for part in SHOWN {
                        f.send(Command::SetPartVolume {
                            part,
                            value: DEFAULT_PART_VOLUME,
                        });
                    }
                }
                small_caption(ui, &t.tr("volume"));
            });
        });
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            style_mixer(ui, f, length);
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(vec2(1.0, height - 50.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, theme::NEUTRAL_800);
            ui.add_space(6.0);
            group_faders(ui, f, state, length);
        });
    });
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

pub fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState) {
    let height = (ui.available_height() - KEYBOARD_ROOM).clamp(STRIP_MIN, STRIP_MAX);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for part in SHOWN {
            keyboard_strip(ui, f, state, part, height);
        }
        mixer(ui, f, state, height);
    });
    // After the parts: a click opens the panel in the same frame.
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

fn plugin_none(f: &Frame<'_>, index: usize) -> bool {
    f.snap
        .config
        .sound
        .keyboard_plugins
        .get(index)
        .is_none_or(Option::is_none)
}
