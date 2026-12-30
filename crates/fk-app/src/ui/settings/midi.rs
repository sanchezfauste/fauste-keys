//! MIDI: input ports, touch response, the MIDI output and local echo.

use egui::{Sense, Ui};
use fk_model::touch::VelocityCurve;

use super::{SettingsState, combo, row};
use crate::ui::app::Frame;
use crate::ui::theme;
use crate::ui::widgets::{edit_config, gesture_number};

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) {
    let titles = ["card-midi-input", "card-touch", "card-midi-output"];
    super::cards(ui, f, &titles, |ui, i| match i {
        0 => inputs(ui, f),
        1 => touch(ui, f, state),
        _ => output(ui, f),
    });
}

/// The output port, where each channel group goes, and local echo
/// (Phase 6, R44–R47).
fn output(ui: &mut Ui, f: &Frame<'_>) {
    use fk_model::config::MidiOutRoute;
    let t = f.t;
    let cfg = &f.snap.config;
    let name = t.tr("settings-midi-out-port");
    let none = t.tr("settings-midi-out-none");
    row(ui, &name, |ui| {
        let port = cfg.midi_out.port.clone();
        let mut chosen = port.clone();
        combo(
            ui,
            "midi-out-port",
            &name,
            port.clone().unwrap_or_else(|| none.clone()),
            |ui| {
                ui.selectable_value(&mut chosen, None, &none);
                for p in &f.snap.out_ports {
                    ui.selectable_value(&mut chosen, Some(p.clone()), p);
                }
            },
        );
        if chosen != port {
            edit_config(f, |c| c.midi_out.port = chosen);
        }
        if port.as_ref().is_some_and(|p| !f.snap.out_ports.contains(p)) {
            ui.weak(t.tr("settings-port-absent"));
        }
    });
    let routes = [
        (MidiOutRoute::Off, t.tr("settings-midi-out-off")),
        (MidiOutRoute::Out, t.tr("settings-midi-out-out")),
        (MidiOutRoute::OutOnly, t.tr("settings-midi-out-only")),
    ];
    let groups = [
        "settings-midi-out-keyboard",
        "settings-midi-out-accompaniment",
        "settings-midi-out-song",
    ];
    for (g, key) in groups.into_iter().enumerate() {
        let name = t.tr(key);
        let now = cfg.midi_out.groups.get(g).copied().unwrap_or_default();
        row(ui, &name, |ui| {
            let mut chosen = now;
            let shown = routes
                .iter()
                .find(|(r, _)| *r == now)
                .map(|(_, s)| s.clone())
                .unwrap_or_default();
            combo(ui, key, &name, shown, |ui| {
                for (r, label) in &routes {
                    ui.selectable_value(&mut chosen, *r, label);
                }
            });
            if chosen != now {
                edit_config(f, |c| {
                    if let Some(slot) = c.midi_out.groups.get_mut(g) {
                        *slot = chosen;
                    }
                });
            }
        });
    }
    let name = t.tr("settings-local-echo");
    row(ui, &t.tr("settings-local-echo-caption"), |ui| {
        let mut on = cfg.midi.local_echo;
        if ui.checkbox(&mut on, &name).changed() {
            edit_config(f, |c| c.midi.local_echo = on);
        }
    });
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
            row(ui, "", |ui| {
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
    row(ui, "", |ui| {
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
