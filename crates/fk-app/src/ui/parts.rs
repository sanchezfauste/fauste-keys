//! Keyboard parts, style parts and volumes (spec §6.2, middle band).

use egui::{RichText, Slider, Ui, vec2};
use fk_engine::conductor::Command;
use fk_model::transport::Request;
use fk_model::zones::KeyboardPart;

use super::app::Frame;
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
            let sound = f.snap.keyboard.get(index).cloned().flatten();
            let shown = sound.clone().unwrap_or_else(|| t.tr("part-no-sound"));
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
                vec2(180.0, 24.0),
            )
            .clicked()
            {
                state.picker = Some(part);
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
            let current = f.snap.part_volumes.get(index).copied().unwrap_or(100);
            let mut v = f32::from(current);
            let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
            if slider(ui, &mut v, 127.0, &label).changed() {
                let value = v.round().clamp(0.0, 127.0) as u8;
                if value != current {
                    f.send(Command::SetPartVolume { part, value });
                }
            }
        });
    }
}

fn style_parts(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    ui.horizontal(|ui| {
        caption(ui, t.tr("style-parts"));
        for (p, key) in STYLE_PARTS.iter().enumerate() {
            let muted = f.snap.transport.mutes & (1 << p) != 0;
            let name = t.tr(key);
            let accessible = if muted {
                t.tr_args("acc-muted", &[("name", name.as_str().into())])
            } else {
                name
            };
            let look = if muted { Look::Plain } else { Look::On };
            let short = t.tr(&format!("{key}-short"));
            if button(ui, &short, &accessible, true, look, vec2(40.0, 24.0)).clicked() {
                f.send(Command::Transport(Request::ToggleMute(p as u8)));
            }
        }
    });
}

fn volumes(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState) {
    let t = f.t;
    ui.horizontal(|ui| {
        caption(ui, t.tr("volume"));
        for (group, key) in [(0u8, "volume-keyboard"), (1u8, "volume-style")] {
            let name = t.tr(key);
            ui.label(RichText::new(&name).font(fonts::regular(12.0)));
            let mut gain = f
                .snap
                .group_volumes
                .get(usize::from(group))
                .copied()
                .unwrap_or(1.0);
            let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
            if slider(ui, &mut gain, 1.0, &label).changed() {
                f.send(Command::SetGroupVolume { group, gain });
            }
        }
        let name = t.tr("volume-master");
        ui.label(RichText::new(&name).font(fonts::regular(12.0)));
        let saved = f.snap.config.sound.master_volume;
        if state.master.is_some_and(|m| (m - saved).abs() < 1e-4) {
            state.master = None;
        }
        let mut master = state.master.unwrap_or(saved);
        let label = t.tr_args("volume-of", &[("name", name.as_str().into())]);
        let r = slider(ui, &mut master, 1.0, &label);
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
}
