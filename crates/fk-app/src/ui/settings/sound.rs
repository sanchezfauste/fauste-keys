//! Sound: the sound libraries, the sound map's substitutions, voices and
//! effects.

use egui::Ui;
use fk_engine::conductor::Command;
use fk_model::config::{ChorusType, ReverbType};

use super::{SettingsState, combo, row};
use crate::i18n::Arg;
use crate::session::ServiceRequest;
use crate::ui::app::Frame;
use crate::ui::picker::{PickFor, Picker};
use crate::ui::status::fallback_key;
use crate::ui::widgets::{self, Look, edit_config};

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / f64::from(1u32 << 20))
}

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    sources(ui, f);
    ui.separator();
    plugins(ui, f);
    ui.separator();
    substitutions(ui, f, state);
    ui.separator();
    voices_and_effects(ui, f, state);
}

/// The plugin folders, the scan, and how many instruments it found.
fn plugins(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    ui.label(t.tr("settings-plugins"));
    let folders = &f.snap.config.plugins.folders;
    let mut remove = None;
    for folder in folders {
        ui.horizontal(|ui| {
            ui.label(folder);
            let name = t.tr_args(
                "settings-plugins-remove-folder",
                &[("folder", Arg::from(folder.as_str()))],
            );
            let r = ui
                .add(egui::Button::new(egui_phosphor::regular::TRASH))
                .on_hover_text(&name);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
            if r.clicked() {
                remove = Some(folder.clone());
            }
        });
    }
    if let Some(folder) = remove {
        f.send(Command::RemovePluginFolder(folder.into()));
    }
    let scanning = f.snap.plugin_scan_running;
    ui.horizontal(|ui| {
        let add = t.tr("settings-plugins-add-folder");
        if widgets::button(ui, &add, &add, true, Look::Plain, egui::Vec2::ZERO).clicked() {
            f.request(ServiceRequest::AddPluginFolder);
        }
        let rescan = t.tr("settings-plugins-rescan");
        if widgets::button(
            ui,
            &rescan,
            &rescan,
            !scanning,
            Look::Plain,
            egui::Vec2::ZERO,
        )
        .clicked()
        {
            f.send(Command::ScanPlugins);
        }
    });
    let n = f.snap.plugins.len();
    if scanning {
        ui.weak(t.tr("settings-plugins-scanning"));
    } else if n == 0 {
        ui.weak(t.tr("settings-plugins-none"));
    } else {
        ui.weak(t.tr_args("settings-plugins-found", &[("count", Arg::from(n as u64))]));
    }
}

fn sources(ui: &mut Ui, f: &Frame<'_>) {
    ui.horizontal(|ui| {
        ui.label(f.t.tr("settings-sources"));
        ui.hyperlink_to(
            f.t.tr("settings-sounds-guide"),
            crate::ui::about::sounds_guide_url(),
        );
    });
    let mut remove = None;
    for (i, s) in f.snap.sources.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(&s.name);
            ui.weak(f.t.tr_args(
                "settings-source-detail",
                &[
                    ("sounds", Arg::from(s.presets.len())),
                    ("memory", Arg::from(mib(s.memory).as_str())),
                    ("warnings", Arg::from(s.warnings)),
                ],
            ));
            let name = f.t.tr_args(
                "settings-remove-source",
                &[("name", Arg::from(s.name.as_str()))],
            );
            let r = ui
                .add(egui::Button::new(egui_phosphor::regular::TRASH))
                .on_hover_text(&name);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
            if r.clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        f.send(Command::RemoveSource(i));
    }
    for p in &f.snap.loading {
        let file = p
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        ui.weak(f.t.tr_args("settings-loading", &[("file", Arg::from(file.as_str()))]));
    }
    ui.horizontal(|ui| {
        let add = f.t.tr("picker-add-sources");
        if widgets::button(ui, &add, &add, true, Look::Plain, egui::Vec2::ZERO).clicked() {
            f.request(ServiceRequest::AddSources);
        }
        let used: u64 = f.snap.sources.iter().map(|s| s.memory).sum();
        ui.weak(f.t.tr_args(
            "settings-memory",
            &[
                ("used", Arg::from(mib(used).as_str())),
                (
                    "limit",
                    Arg::from(mib(f.snap.config.limits.max_sample_memory_bytes).as_str()),
                ),
            ],
        ));
    });
}

fn substitutions(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    ui.label(f.t.tr("settings-substitutions"));
    if f.snap.substitutions.is_empty() {
        ui.weak(f.t.tr("settings-no-substitutions"));
    }
    for s in &f.snap.substitutions {
        let program = u16::from(s.program) + 1;
        ui.horizontal(|ui| {
            ui.label(f.t.tr_args(
                "status-substitution",
                &[
                    ("bank", Arg::from(s.bank)),
                    ("program", Arg::from(program)),
                    ("level", Arg::from(f.t.tr(fallback_key(s.level)).as_str())),
                ],
            ));
            let text = f.t.tr("settings-choose-sound");
            let name = f.t.tr_args(
                "settings-choose-sound-for",
                &[("bank", Arg::from(s.bank)), ("program", Arg::from(program))],
            );
            if widgets::button(
                ui,
                &text,
                &name,
                !f.snap.sources.is_empty(),
                Look::Plain,
                egui::Vec2::ZERO,
            )
            .clicked()
            {
                state.picker = Some(Picker::for_target(PickFor::MapEntry {
                    bank: s.bank,
                    program: s.program,
                }));
            }
        });
    }
}

fn voices_and_effects(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let s = &f.snap.config.sound;
    let name = f.t.tr("settings-max-voices");
    row(ui, &name, |ui| {
        if state.voices.is_some_and(|v| v == s.max_voices) {
            state.voices = None;
        }
        let mut v = state.voices.unwrap_or(s.max_voices);
        let r = ui.add(egui::DragValue::new(&mut v).range(16..=2048));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, &name));
        if r.changed() {
            state.voices = Some(v);
        }
        if (r.drag_stopped() || (r.changed() && !r.dragged()))
            && let Some(v) = state.voices
        {
            edit_config(f, |c| c.sound.max_voices = v);
        }
        ui.weak(f.t.tr("settings-next-start"));
    });
    let reverb_name = |r: ReverbType| {
        f.t.tr(match r {
            ReverbType::Room => "reverb-room",
            ReverbType::Hall => "reverb-hall",
            ReverbType::Stage => "reverb-stage",
            ReverbType::Plate => "reverb-plate",
        })
    };
    let name = f.t.tr("settings-reverb");
    row(ui, &name, |ui| {
        let mut r = s.reverb_type;
        combo(ui, "reverb", &name, reverb_name(r), |ui| {
            for x in [
                ReverbType::Room,
                ReverbType::Hall,
                ReverbType::Stage,
                ReverbType::Plate,
            ] {
                ui.selectable_value(&mut r, x, reverb_name(x));
            }
        });
        if r != s.reverb_type {
            edit_config(f, |c| c.sound.reverb_type = r);
        }
    });
    let chorus_name = |c: ChorusType| {
        f.t.tr(match c {
            ChorusType::Chorus => "chorus-chorus",
            ChorusType::Flanger => "chorus-flanger",
        })
    };
    let name = f.t.tr("settings-chorus");
    row(ui, &name, |ui| {
        let mut c = s.chorus_type;
        combo(ui, "chorus", &name, chorus_name(c), |ui| {
            for x in [ChorusType::Chorus, ChorusType::Flanger] {
                ui.selectable_value(&mut c, x, chorus_name(x));
            }
        });
        if c != s.chorus_type {
            edit_config(f, |cfg| cfg.sound.chorus_type = c);
        }
    });
}
