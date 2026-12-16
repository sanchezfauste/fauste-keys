//! Keyboard parts, style parts and volumes (spec §6.2, middle band).

use egui::{RichText, Slider, Ui, vec2};
use fk_engine::conductor::Command;
use fk_engine::snapshot::DEFAULT_PART_VOLUME;
use fk_model::control::ControlAction;
use fk_model::insert::{InsertKind, InsertSettings};
use fk_model::mixer::MixTarget;
use fk_model::transport::Request;
use fk_model::zones::KeyboardPart;

use super::app::Frame;
use super::fader::{Axis, fader, fader_u8};
use super::fonts;
use super::widgets::{Look, button, caption};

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

fn keyboard_parts(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState) {
    let t = f.t;
    for part in SHOWN {
        let name = t.tr(part_key(part));
        ui.horizontal(|ui| {
            ui.add_sized(
                vec2(64.0, 20.0),
                egui::Label::new(
                    RichText::new(name.to_uppercase())
                        .font(fonts::semibold(11.0))
                        .color(super::theme::NEUTRAL_400),
                )
                .selectable(false),
            );
            let index = part_index(part);
            let plugin = f
                .snap
                .config
                .sound
                .keyboard_plugins
                .get(index)
                .cloned()
                .flatten();
            let organ = super::tone::organ_of(f, part).is_some();
            let shown = match plugin {
                Some(p) if f.snap.keyboard_plugins_live.get(index) == Some(&true) => p.name,
                Some(p) => t.tr_args("part-plugin-starting", &[("name", p.name.as_str().into())]),
                None if organ => t.tr("part-organ"),
                None => f
                    .snap
                    .keyboard
                    .get(index)
                    .cloned()
                    .flatten()
                    .unwrap_or_else(|| t.tr("part-no-sound")),
            };
            let sound_name = t.tr_args(
                "part-sound",
                &[
                    ("part", name.as_str().into()),
                    ("name", shown.as_str().into()),
                ],
            );
            if button(
                ui,
                &shown,
                &sound_name,
                true,
                Look::Plain,
                vec2(144.0, 24.0),
            )
            .clicked()
            {
                if organ && plugin_none(f, index) {
                    state.tone.organ = Some(part);
                } else {
                    state.picker = Some(part);
                }
            }
            let has_plugin = f
                .snap
                .config
                .sound
                .keyboard_plugins
                .get(index)
                .is_some_and(Option::is_some);
            if has_plugin {
                // A plugin part has no insert effect: its window instead.
                let live = f.snap.keyboard_plugins_live.get(index) == Some(&true);
                let open = f.snap.keyboard_plugin_windows.get(index) == Some(&true);
                let label = t.tr_args("plugin-window-of", &[("part", name.as_str().into())]);
                let look = if open { Look::On } else { Look::Plain };
                if button(
                    ui,
                    &t.tr("plugin-window-button"),
                    &label,
                    live,
                    look,
                    vec2(36.0, 24.0),
                )
                .clicked()
                {
                    f.send(Command::SetPluginWindow { part, open: !open });
                }
            } else {
                let insert = insert_of(f, part);
                let kind = t.tr(kind_key(insert.kind));
                let fx_name = t.tr_args(
                    "fx-of",
                    &[
                        ("part", name.as_str().into()),
                        ("kind", kind.as_str().into()),
                    ],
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
                    vec2(36.0, 24.0),
                )
                .clicked()
                {
                    state.fx = Some(part);
                }
            }
            if part == KeyboardPart::Left {
                // Left plays chords: it has no arpeggiator.
                ui.add_space(36.0 + ui.spacing().item_spacing.x);
            } else {
                let on = super::tone::arp_of(f, part).on;
                let state_text = if on {
                    t.tr("arp-state-on")
                } else {
                    t.tr("arp-state-off")
                };
                let label = t.tr_args(
                    "arp-of",
                    &[
                        ("part", name.as_str().into()),
                        ("state", state_text.as_str().into()),
                    ],
                );
                let look = if on { Look::On } else { Look::Plain };
                if button(
                    ui,
                    &t.tr("arp-button"),
                    &label,
                    true,
                    look,
                    vec2(36.0, 24.0),
                )
                .clicked()
                {
                    state.tone.arp = Some(part);
                }
            }
            if part == KeyboardPart::Right1 {
                ui.add_space(52.0);
            } else {
                let on = f.snap.zones.enabled.contains(part);
                let (text, look) = if on {
                    (t.tr("part-on"), Look::On)
                } else {
                    (t.tr("part-off"), Look::Plain)
                };
                if button(ui, &text, &name, true, look, vec2(46.0, 24.0)).clicked() {
                    let mut zones = f.snap.zones;
                    if on {
                        zones.enabled.remove(part);
                    } else {
                        zones.enabled.insert(part);
                    }
                    f.send(Command::SetZones(zones));
                }
            }
            let current = f
                .snap
                .part_volumes
                .get(index)
                .copied()
                .unwrap_or(DEFAULT_PART_VOLUME);
            let mut value = current;
            let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
            let r = fader_u8(ui, &mut value, Axis::Horizontal, 140.0, false, &label);
            if r.changed() && value != current {
                f.send(Command::SetPartVolume { part, value });
            }
        });
    }
    let away = SHOWN
        .iter()
        .any(|p| f.snap.part_volumes.get(part_index(*p)).copied() != Some(DEFAULT_PART_VOLUME));
    let label = t.tr("mix-reset-keyboard");
    ui.horizontal(|ui| {
        if button(ui, &t.tr("mix-reset"), &label, away, Look::Plain, RESET).clicked() {
            for part in SHOWN {
                f.send(Command::SetPartVolume {
                    part,
                    value: DEFAULT_PART_VOLUME,
                });
            }
        }
    });
}

/// The Reset buttons of the mixer.
const RESET: egui::Vec2 = egui::Vec2::new(64.0, 24.0);
/// A style part's fader: as wide as its button.
const STYLE_FADER: f32 = 72.0;

fn style_parts(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    ui.horizontal(|ui| {
        caption(ui, t.tr("style-parts"));
        for (p, key) in STYLE_PARTS.iter().enumerate() {
            ui.vertical(|ui| {
                let muted = f.snap.transport.mutes & (1 << p) != 0;
                let name = t.tr(key);
                let accessible = if muted {
                    t.tr_args("acc-muted", &[("name", name.as_str().into())])
                } else {
                    name.clone()
                };
                let look = if muted { Look::Plain } else { Look::On };
                let short = t.tr(&format!("{key}-short"));
                if button(ui, &short, &accessible, true, look, vec2(40.0, 24.0)).clicked() {
                    f.send(Command::Transport(Request::ToggleMute(p as u8)));
                }
                let target = MixTarget::Style(p as u8);
                let overridden = f.snap.style_overrides.get(p).copied().flatten().is_some();
                let mut value = f.c.telemetry().style_volume(p as u8);
                let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    mix_fader(ui, f, target, &mut value, overridden, &label);
                });
            });
        }
        let any = f.snap.style_overrides.iter().any(Option::is_some);
        let label = t.tr("mix-reset-style");
        if button(ui, &t.tr("mix-reset"), &label, any, Look::Plain, RESET).clicked() {
            f.send(Command::ResetMix { song: false });
        }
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
) {
    // A double click always gives the part back: its first click may not
    // have reached the snapshot yet.
    let r = fader_u8(ui, value, Axis::Vertical, STYLE_FADER, overridden, label);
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

/// The room between two global volume strips.
const STRIP_GAP: f32 = 24.0;
/// A global volume fader's length.
const STRIP_FADER: f32 = 110.0;

/// One global volume strip: its name over its fader, as a desk labels
/// its channels.
fn strip(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(name).font(fonts::regular(12.0)));
        add(ui);
    });
}

fn volumes(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState) {
    let t = f.t;
    ui.horizontal(|ui| {
        caption(ui, t.tr("volume"));
        for (group, key) in [(0u8, "volume-keyboard"), (1u8, "volume-style")] {
            let name = t.tr(key);
            strip(ui, &name, |ui| {
                let mut gain = f
                    .snap
                    .group_volumes
                    .get(usize::from(group))
                    .copied()
                    .unwrap_or(1.0);
                let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
                if fader(ui, &mut gain, Axis::Horizontal, STRIP_FADER, false, &label).changed() {
                    f.send(Command::SetGroupVolume { group, gain });
                }
            });
            ui.add_space(STRIP_GAP);
        }
        let name = t.tr("volume-master");
        strip(ui, &name, |ui| {
            let saved = f.snap.config.sound.master_volume;
            if state.master.is_some_and(|m| (m - saved).abs() < 1e-4) {
                state.master = None;
            }
            let mut master = state.master.unwrap_or(saved);
            let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
            let r = fader(
                ui,
                &mut master,
                Axis::Horizontal,
                STRIP_FADER,
                false,
                &label,
            );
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
        });
    });
}

pub fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState) {
    ui.columns(2, |cols| {
        if let [left, right] = cols {
            keyboard_parts(left, f, state);
            style_parts(right, f);
            right.add_space(6.0);
            volumes(right, f, state);
        }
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
