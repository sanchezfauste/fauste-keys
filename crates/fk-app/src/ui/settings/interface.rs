//! Interface: language, scale, stage mode and the stage lyrics size.

use egui::Ui;

use super::{SettingsState, combo, row};
use crate::i18n::LOCALES;
use crate::ui::app::Frame;
use crate::ui::widgets::{edit_config, gesture_slider};

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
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
