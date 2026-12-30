//! Interface: language, scale, stage mode, the stage lyrics size and the
//! score views.

use egui::Ui;

use super::{SettingsState, combo, row};
use crate::i18n::LOCALES;
use crate::ui::app::Frame;
use crate::ui::widgets::{edit_config, gesture_slider};
use fk_model::config::Quantum;

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let titles = ["card-language-size", "card-stage", "card-scores"];
    super::cards(ui, f, &titles, |ui, i| match i {
        0 => language_and_size(ui, f, state),
        1 => stage(ui, f, state),
        _ => scores(ui, f, state),
    });
}

fn language_and_size(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let language = f.t.tr("settings-language");
    let current = f.snap.config.ui.language.clone();
    let system = f.t.tr("settings-language-system");
    let shown = current
        .as_deref()
        .and_then(|tag| LOCALES.iter().find(|l| l.tag == tag))
        .map_or(system.clone(), |l| l.name.to_owned());
    row(ui, &language, |ui| {
        let mut chosen = current.clone();
        combo(ui, "language", &language, shown, |ui| {
            ui.selectable_value(&mut chosen, None, &system);
            for l in LOCALES {
                ui.selectable_value(&mut chosen, Some(l.tag.to_owned()), l.name);
            }
        });
        if chosen != current {
            edit_config(f, |c| c.ui.language = chosen);
        }
    });
    let scale = f.t.tr("settings-scale");
    row(ui, &scale, |ui| {
        if let Some(v) = gesture_slider(
            ui,
            &mut state.scale,
            f.snap.config.ui.scale,
            0.5..=3.0,
            0.1,
            &scale,
        ) {
            edit_config(f, |c| c.ui.scale = v);
        }
    });
}

fn stage(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let mut stage = f.snap.config.ui.stage_mode;
    if ui
        .checkbox(&mut stage, f.t.tr("settings-stage-mode"))
        .changed()
    {
        edit_config(f, |c| c.ui.stage_mode = stage);
    }
    let lyrics = f.t.tr("settings-lyrics-scale");
    row(ui, &lyrics, |ui| {
        if let Some(v) = gesture_slider(
            ui,
            &mut state.lyrics_scale,
            f.snap.config.ui.lyrics_scale,
            1.0..=4.0,
            0.25,
            &lyrics,
        ) {
            edit_config(f, |c| c.ui.lyrics_scale = v);
        }
    });
}

fn scores(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let shortest = f.t.tr("settings-score-quantum");
    let names = [
        (Quantum::Eighth, f.t.tr("settings-score-eighth")),
        (Quantum::Sixteenth, f.t.tr("settings-score-sixteenth")),
        (
            Quantum::ThirtySecond,
            f.t.tr("settings-score-thirty-second"),
        ),
    ];
    let current = f.snap.config.score.quantum;
    row(ui, &shortest, |ui| {
        let mut chosen = current;
        let shown = names
            .iter()
            .find(|(q, _)| *q == current)
            .map_or_else(String::new, |(_, n)| n.clone());
        combo(ui, "score-quantum", &shortest, shown, |ui| {
            for (q, n) in &names {
                ui.selectable_value(&mut chosen, *q, n);
            }
        });
        if chosen != current {
            edit_config(f, |c| c.score.quantum = chosen);
        }
    });
    let bars = f.t.tr("settings-live-bars");
    row(ui, &bars, |ui| {
        if let Some(v) = gesture_slider(
            ui,
            &mut state.live_bars,
            f32::from(f.snap.config.score.live_bars),
            1.0..=16.0,
            1.0,
            &bars,
        ) {
            edit_config(f, |c| c.score.live_bars = v.round().clamp(1.0, 16.0) as u8);
        }
    });
}
