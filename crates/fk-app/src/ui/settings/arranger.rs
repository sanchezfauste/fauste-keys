//! Arranger: chord mode, split point, registration slots and the section
//! behaviour switches.

use egui::Ui;
use fk_engine::conductor::Command;
use fk_model::config::{ArrangerConfig, ChordMode};

use super::{SettingsState, combo, row};
use crate::ui::app::Frame;
use crate::ui::format::midi_note_name;
use crate::ui::widgets::{edit_config, gesture_number, gesture_slider};

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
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
    if a.chord_mode == ChordMode::FullKeyboard {
        let window = f.t.tr("settings-full-keyboard-window");
        row(ui, &window, |ui| {
            if let Some(ms) = gesture_number(
                ui,
                &mut state.full_window,
                a.full_keyboard_window_ms,
                0..=500,
                &window,
            ) {
                edit_config(f, |c| c.arranger.full_keyboard_window_ms = ms);
            }
        });
    }
    split(ui, f, state);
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
    let slots = f.t.tr("settings-slots-per-bank");
    row(ui, &slots, |ui| {
        let saved = u8::try_from(f.snap.config.registration.slots_per_bank).unwrap_or(16);
        if let Some(n) = gesture_number(ui, &mut state.slots, saved, 1..=16, &slots) {
            edit_config(f, |c| c.registration.slots_per_bank = u32::from(n));
        }
    });
    type Field = fn(&mut ArrangerConfig) -> &mut bool;
    let switches: [(&str, Field); 7] = [
        ("settings-sync-stop", |c| &mut c.sync_stop),
        ("settings-fill-on-change", |c| &mut c.fill_on_change),
        ("settings-tempo-hold", |c| &mut c.tempo_hold),
        ("settings-left-hold", |c| &mut c.left_hold),
        ("settings-bass-inversion", |c| &mut c.bass_inversion),
        ("settings-tap-starts", |c| &mut c.tap_starts),
        ("settings-stop-with-ending", |c| &mut c.stop_with_ending),
    ];
    for (key, field) in switches {
        let mut copy = a.clone();
        let mut on = *field(&mut copy);
        if ui.checkbox(&mut on, f.t.tr(key)).changed() {
            edit_config(f, |c| *field(&mut c.arranger) = on);
        }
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
