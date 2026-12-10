//! MIDI: input ports and touch response.

use egui::{Sense, Ui};
use fk_model::touch::VelocityCurve;

use super::{SettingsState, combo, row};
use crate::ui::app::Frame;
use crate::ui::theme;
use crate::ui::widgets::{edit_config, gesture_number};

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    inputs(ui, f);
    ui.separator();
    touch(ui, f, state);
}

fn inputs(ui: &mut Ui, f: &Frame<'_>) {
    let inputs = &f.snap.config.midi.inputs;
    let caption = f.t.tr("settings-inputs");
    row(ui, &caption, |ui| {
        let mut all = inputs.is_none();
        if ui
            .checkbox(&mut all, f.t.tr("settings-all-ports"))
            .changed()
        {
            let names: Vec<String> = f.snap.ports.iter().map(|(n, _)| n.clone()).collect();
            edit_config(f, |c| c.midi.inputs = (!all).then_some(names));
        }
    });
    if let Some(chosen) = inputs {
        for (name, connected) in &f.snap.ports {
            ui.horizontal(|ui| {
                ui.add_space(232.0);
                let mut on = chosen.contains(name);
                if ui.checkbox(&mut on, name).changed() {
                    let mut list = chosen.clone();
                    if on {
                        list.push(name.clone());
                    } else {
                        list.retain(|n| n != name);
                    }
                    edit_config(f, |c| c.midi.inputs = Some(list));
                }
                if !connected {
                    ui.weak(f.t.tr("settings-port-absent"));
                }
            });
        }
    }
}

fn touch(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let curve = &f.snap.config.midi.touch;
    let label = |c: &VelocityCurve| match c {
        VelocityCurve::Soft => f.t.tr("touch-soft"),
        VelocityCurve::Normal => f.t.tr("touch-normal"),
        VelocityCurve::Hard => f.t.tr("touch-hard"),
        VelocityCurve::Fixed(_) => f.t.tr("touch-fixed"),
        VelocityCurve::Table(_) => f.t.tr("touch-custom"),
    };
    let name = f.t.tr("settings-touch");
    row(ui, &name, |ui| {
        let mut chosen = curve.clone();
        combo(ui, "touch", &name, label(curve), |ui| {
            for c in [
                VelocityCurve::Soft,
                VelocityCurve::Normal,
                VelocityCurve::Hard,
                VelocityCurve::Fixed(100),
            ] {
                let same = std::mem::discriminant(&c) == std::mem::discriminant(curve);
                if ui.selectable_label(same, label(&c)).clicked() && !same {
                    chosen = c;
                }
            }
        });
        if let VelocityCurve::Fixed(v) = curve {
            let fixed = f.t.tr("touch-fixed-velocity");
            if let Some(v) = gesture_number(ui, &mut state.fixed, *v, 1..=127, &fixed) {
                chosen = VelocityCurve::Fixed(v);
            }
        }
        if chosen != *curve {
            edit_config(f, |c| c.midi.touch = chosen);
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(232.0);
        preview(ui, curve, &f.t.tr("settings-touch-curve"));
    });
}

/// The curve over velocities 0–127: played on x, sounding on y.
fn preview(ui: &mut Ui, curve: &VelocityCurve, name: &str) {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(128.0, 64.0), Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 2.0, theme::SURFACE);
    let points: Vec<egui::Pos2> = (0..=127u8)
        .map(|v| {
            let out = if v == 0 { 0 } else { curve.apply(v) };
            egui::pos2(
                rect.left() + f32::from(v),
                rect.bottom() - f32::from(out) / 127.0 * rect.height(),
            )
        })
        .collect();
    p.add(egui::Shape::line(
        points,
        egui::Stroke::new(1.5, theme::ACCENT),
    ));
}
