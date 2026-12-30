//! Arranger: chord mode, split point, registration slots and the section
//! behaviour switches.

use egui::Ui;
use fk_engine::conductor::Command;
use fk_model::config::{ArrangerConfig, ChordMode};
use fk_model::harmony::{EchoValue, HarmonyType};

use super::{SettingsState, combo, row, row_with};
use crate::ui::app::Frame;
use crate::ui::format::midi_note_name;
use crate::ui::widgets::{action, edit_config, gesture_number, gesture_slider};

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let titles = [
        "card-chords",
        "card-harmony",
        "card-pads",
        "card-fills-tempo",
        "card-start-stop",
        "card-registrations",
    ];
    super::cards(ui, f, &titles, |ui, i| match i {
        0 => chords(ui, f, state),
        1 => harmony(ui, f, state),
        2 => pads(ui, f),
        3 => fills_and_tempo(ui, f, state),
        4 => switches(
            ui,
            f,
            &[
                ("settings-sync-stop", |c| &mut c.sync_stop),
                ("settings-stop-with-ending", |c| &mut c.stop_with_ending),
            ],
        ),
        _ => registrations(ui, f, state),
    });
}

type Field = fn(&mut ArrangerConfig) -> &mut bool;

fn switches(ui: &mut Ui, f: &Frame<'_>, list: &[(&str, Field)]) {
    for (key, field) in list {
        let mut copy = f.snap.config.arranger.clone();
        let mut on = *field(&mut copy);
        if ui.checkbox(&mut on, f.t.tr(key)).changed() {
            edit_config(f, |c| *field(&mut c.arranger) = on);
        }
    }
}

/// How chords are read, the split point and what the left hand does.
fn chords(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let a = &f.snap.config.arranger;
    let name = f.t.tr("settings-chord-mode");
    let mode_name = |m: ChordMode| match m {
        ChordMode::SingleFinger => f.t.tr("chord-mode-single"),
        ChordMode::Fingered => f.t.tr("chord-mode-fingered"),
        ChordMode::FullKeyboard => f.t.tr("chord-mode-full"),
    };
    row(ui, &name, |ui| {
        let mut mode = a.chord_mode;
        combo(ui, "chord-mode", &name, mode_name(mode), |ui| {
            for m in [
                ChordMode::SingleFinger,
                ChordMode::Fingered,
                ChordMode::FullKeyboard,
            ] {
                ui.selectable_value(&mut mode, m, mode_name(m));
            }
        });
        if mode != a.chord_mode {
            edit_config(f, |c| c.arranger.chord_mode = mode);
        }
    });
    if a.chord_mode != ChordMode::Fingered {
        let window = f.t.tr("settings-chord-window");
        row(ui, &window, |ui| {
            if let Some(ms) = gesture_number(
                ui,
                &mut state.chord_window,
                a.chord_window_ms,
                0..=500,
                &window,
            ) {
                edit_config(f, |c| c.arranger.chord_window_ms = ms);
            }
        });
    }
    let late = f.t.tr("settings-late-chord");
    row(ui, &late, |ui| {
        let ms = gesture_number(ui, &mut state.late_chord, a.late_chord_ms, 0..=500, &late);
        if let Some(ms) = ms {
            edit_config(f, |c| c.arranger.late_chord_ms = ms);
        }
    });
    split(ui, f, state);
    switches(
        ui,
        f,
        &[
            ("settings-left-hold", |c| &mut c.left_hold),
            ("settings-bass-inversion", |c| &mut c.bass_inversion),
        ],
    );
}

fn fills_and_tempo(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let a = &f.snap.config.arranger;
    let late = f.t.tr("settings-late-fill");
    row(ui, &late, |ui| {
        if let Some(v) = gesture_slider(
            ui,
            &mut state.late_fill,
            a.late_fill_threshold,
            0.0..=1.0,
            0.05,
            &late,
        ) {
            edit_config(f, |c| c.arranger.late_fill_threshold = v);
        }
    });
    let taps = f.t.tr("settings-tap-taps");
    row(ui, &taps, |ui| {
        if let Some(n) = gesture_number(ui, &mut state.taps, a.tap_taps, 2..=8, &taps) {
            edit_config(f, |c| c.arranger.tap_taps = n);
        }
    });
    switches(
        ui,
        f,
        &[
            ("settings-fill-on-change", |c| &mut c.fill_on_change),
            ("settings-tempo-hold", |c| &mut c.tempo_hold),
            ("settings-tap-starts", |c| &mut c.tap_starts),
        ],
    );
}

fn registrations(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let slots = f.t.tr("settings-slots-per-bank");
    row(ui, &slots, |ui| {
        let saved = u8::try_from(f.snap.config.registration.slots_per_bank).unwrap_or(16);
        if let Some(n) = gesture_number(ui, &mut state.slots, saved, 1..=16, &slots) {
            edit_config(f, |c| c.registration.slots_per_bank = u32::from(n));
        }
    });
    let mut keep = f.snap.config.panel.restore_at_start;
    if ui
        .checkbox(&mut keep, f.t.tr("settings-restore-panel"))
        .changed()
    {
        edit_config(f, |c| c.panel.restore_at_start = keep);
    }
}

/// Harmony on Right 1: its type, volume, and the echo's repeats and
/// spacing (R35, R36).
fn harmony(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let h = &f.snap.config.arranger.harmony;
    let name = f.t.tr("settings-harmony-type");
    let type_name = |k: HarmonyType| {
        f.t.tr(match k {
            HarmonyType::Duet => "harmony-duet",
            HarmonyType::Trio => "harmony-trio",
            HarmonyType::Block => "harmony-block",
            HarmonyType::Octave => "harmony-octave",
            HarmonyType::Echo => "harmony-echo",
        })
    };
    row(ui, &name, |ui| {
        let mut kind = h.kind;
        combo(ui, "harmony-type", &name, type_name(kind), |ui| {
            for k in HarmonyType::ALL {
                ui.selectable_value(&mut kind, k, type_name(k));
            }
        });
        if kind != h.kind {
            edit_config(f, |c| c.arranger.harmony.kind = kind);
        }
    });
    if h.kind == HarmonyType::Echo {
        let repeats = f.t.tr("settings-echo-repeats");
        row(ui, &repeats, |ui| {
            if let Some(n) =
                gesture_number(ui, &mut state.echo_repeats, h.echo_repeats, 1..=8, &repeats)
            {
                edit_config(f, |c| c.arranger.harmony.echo_repeats = n);
            }
        });
        let name = f.t.tr("settings-echo-value");
        let value_name = |v: EchoValue| {
            f.t.tr(match v {
                EchoValue::Quarter => "echo-quarter",
                EchoValue::Eighth => "echo-eighth",
                EchoValue::TripletEighth => "echo-triplet-eighth",
                EchoValue::Sixteenth => "echo-sixteenth",
            })
        };
        row(ui, &name, |ui| {
            let mut value = h.echo_value;
            combo(ui, "echo-value", &name, value_name(value), |ui| {
                for v in EchoValue::ALL {
                    ui.selectable_value(&mut value, v, value_name(v));
                }
            });
            if value != h.echo_value {
                edit_config(f, |c| c.arranger.harmony.echo_value = value);
            }
        });
    } else {
        let volume = f.t.tr("settings-harmony-volume");
        row(ui, &volume, |ui| {
            if let Some(v) =
                gesture_number(ui, &mut state.harmony_volume, h.volume, 0..=100, &volume)
            {
                edit_config(f, |c| c.arranger.harmony.volume = v);
            }
        });
    }
}

/// Each phrase pad's file (chosen in a dialog on the services thread),
/// loop, and whether it follows the chord (R38, R39).
fn pads(ui: &mut Ui, f: &Frame<'_>) {
    let p = &f.snap.config.pads;
    for n in 0..4usize {
        let number = u32::try_from(n + 1).unwrap_or(1);
        let name = f.t.tr_args("settings-pad", &[("n", number.into())]);
        row_with(ui, &name, 56.0, |ui| {
            let file = p.files.get(n).cloned().flatten();
            let shown = file
                .as_deref()
                .and_then(|s| std::path::Path::new(s).file_stem())
                .map_or_else(
                    || f.t.tr("settings-pad-none"),
                    |s| s.to_string_lossy().into_owned(),
                );
            ui.label(shown);
            let choose = f.t.tr_args("settings-pad-choose", &[("n", number.into())]);
            let small = egui::vec2(0.0, 0.0);
            if action(
                ui,
                &f.t.tr("settings-pad-choose-short"),
                &choose,
                true,
                small,
            )
            .clicked()
            {
                f.c.request(crate::session::ServiceRequest::PickPad(n as u8));
            }
            if file.is_some() {
                let clear = f.t.tr_args("settings-pad-clear", &[("n", number.into())]);
                if action(ui, &f.t.tr("settings-pad-clear-short"), &clear, true, small).clicked() {
                    f.send(Command::SetPadFile {
                        pad: n as u8,
                        file: None,
                    });
                }
            }
            let mut looped = p.looped.get(n).copied().unwrap_or(false);
            if ui
                .checkbox(&mut looped, f.t.tr("settings-pad-loop"))
                .changed()
            {
                edit_config(f, |c| {
                    if let Some(l) = c.pads.looped.get_mut(n) {
                        *l = looped;
                    }
                });
            }
            let mut follow = !p.fixed.get(n).copied().unwrap_or(false);
            if ui
                .checkbox(&mut follow, f.t.tr("settings-pad-follow"))
                .changed()
            {
                edit_config(f, |c| {
                    if let Some(x) = c.pads.fixed.get_mut(n) {
                        *x = !follow;
                    }
                });
            }
        });
    }
}

/// The split point, sent once the drag ends (as on the keyboard).
fn split(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let zones = f.snap.zones;
    let name = f.t.tr("settings-split");
    row(ui, &name, |ui| {
        if state.split.is_some_and(|s| s == zones.split_point) {
            state.split = None;
        }
        let mut v = state.split.unwrap_or(zones.split_point);
        let r = ui.add(
            egui::DragValue::new(&mut v)
                .range(0..=127)
                .speed(0.25)
                .custom_formatter(|n, _| midi_note_name(n.clamp(0.0, 127.0) as u8)),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, &name));
        if r.changed() {
            state.split = Some(v);
        }
        if (r.drag_stopped() || (r.changed() && !r.dragged()))
            && let Some(split) = state.split
        {
            f.send(Command::SetZones(fk_model::zones::ZoneSettings {
                split_point: split,
                ..zones
            }));
        }
    });
}
