//! MIDI: input ports, touch response, and the control bindings with
//! Learn.

use egui::{Sense, Ui};
use fk_engine::conductor::Command;
use fk_model::control::{ControlAction, default_bindings};
use fk_model::touch::VelocityCurve;

use super::{SettingsState, combo, row};
use crate::i18n::Arg;
use crate::ui::app::Frame;
use crate::ui::format::{action_name, bindable_actions, source_name};
use crate::ui::theme;
use crate::ui::widgets::{self, Look, edit_config};

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    inputs(ui, f);
    ui.separator();
    touch(ui, f);
    ui.separator();
    bindings(ui, f, state);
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

fn touch(ui: &mut Ui, f: &Frame<'_>) {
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
            let mut v = *v;
            let r = ui.add(egui::DragValue::new(&mut v).range(1..=127));
            let fixed = f.t.tr("touch-fixed-velocity");
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, &fixed));
            if r.changed() {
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

fn bindings(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let bindings = &f.snap.config.controls.bindings;
    ui.label(f.t.tr("settings-bindings"));
    let mut remove = None;
    for (i, b) in bindings.iter().enumerate() {
        ui.horizontal(|ui| {
            let source = source_name(f.t, &b.source);
            ui.label(&source);
            ui.label("→");
            ui.label(action_name(f.t, b.action));
            let name = f.t.tr_args(
                "settings-remove-binding",
                &[("source", Arg::from(source.as_str()))],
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
        let mut list = bindings.clone();
        if i < list.len() {
            list.remove(i);
        }
        f.send(Command::SetBindings(list));
    }
    match f.snap.learn {
        Some(action) => {
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::PENDING,
                    f.t.tr_args(
                        "settings-learning",
                        &[("action", Arg::from(action_name(f.t, action).as_str()))],
                    ),
                );
                let cancel = f.t.tr("settings-cancel");
                if widgets::button(ui, &cancel, &cancel, true, Look::Plain, egui::Vec2::ZERO)
                    .clicked()
                {
                    f.send(Command::Learn(None));
                }
            });
        }
        None => {
            ui.horizontal(|ui| {
                let name = f.t.tr("settings-learn-action");
                let mut chosen: ControlAction = state.learn;
                combo(ui, "learn-action", &name, action_name(f.t, chosen), |ui| {
                    for a in bindable_actions() {
                        ui.selectable_value(&mut chosen, a, action_name(f.t, a));
                    }
                });
                state.learn = chosen;
                let learn = f.t.tr("settings-learn");
                if widgets::button(ui, &learn, &learn, true, Look::Plain, egui::Vec2::ZERO)
                    .clicked()
                {
                    f.send(Command::Learn(Some(state.learn)));
                }
            });
        }
    }
    let restore = f.t.tr("settings-restore-bindings");
    if widgets::button(ui, &restore, &restore, true, Look::Plain, egui::Vec2::ZERO).clicked() {
        f.send(Command::SetBindings(default_bindings()));
    }
}
