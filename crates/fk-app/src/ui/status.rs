//! The status bar (spec §6.2): voices, CPU, latency and xruns, sound
//! substitutions, the latest notice, and Panic.

use egui::{RichText, Ui, vec2};
use fk_engine::audio::AudioStatus;
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;

use super::app::Frame;
use super::widgets::{Look, button};
use super::{fonts, theme};
use crate::i18n::notice_text;

/// Which list the status bar has open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusList {
    #[default]
    None,
    Substitutions,
    Notices,
}

/// Buffer over rate, in ms with one decimal; "–" without a device.
pub fn latency(status: Option<&AudioStatus>) -> String {
    match status {
        Some(AudioStatus::Running { rate, block }) if *rate > 0 => {
            format!("{:.1}", *block as f64 * 1000.0 / f64::from(*rate))
        }
        _ => "–".to_owned(),
    }
}

fn small(ui: &mut Ui, text: String, color: egui::Color32) {
    ui.add(
        egui::Label::new(RichText::new(text).font(fonts::regular(12.0)).color(color))
            .selectable(false),
    );
}

pub fn show(ui: &mut Ui, f: &Frame<'_>, list: &mut StatusList) {
    let t = f.t;
    let tel = f.c.telemetry();
    ui.horizontal(|ui| {
        let audio = f.snap.audio.as_ref();
        let line = t.tr_args(
            "status-line",
            &[
                ("voices", tel.voices().into()),
                ("max", f.snap.config.sound.max_voices.into()),
                ("cpu", ((tel.load_permille() + 5) / 10).into()),
                ("latency", latency(audio.map(|a| &a.status)).into()),
                ("xruns", audio.map_or(0, |a| a.xruns).into()),
            ],
        );
        small(ui, line, theme::NEUTRAL_400);
        let subs = f.snap.substitutions.len();
        if subs > 0 {
            let text = format!(
                "{} {}",
                t.tr_args("status-substituted", &[("n", subs.into())]),
                egui_phosphor::regular::CARET_RIGHT
            );
            let name = t.tr_args("status-substituted", &[("n", subs.into())]);
            if button(ui, &text, &name, true, Look::Plain, vec2(0.0, 22.0)).clicked() {
                *list = toggle(*list, StatusList::Substitutions);
            }
        }
        let lost = tel
            .record_dropped()
            .saturating_sub(f.snap.record_dropped_base);
        if f.snap.recording.is_some() && lost > 0 {
            ui.add_space(8.0);
            small(ui, t.tr("status-recording-lost"), theme::PENDING);
        }
        if let Some(last) = f.snap.messages.last() {
            ui.add_space(8.0);
            small(ui, notice_text(t, last), theme::PENDING);
            let all = t.tr("status-notices");
            if button(ui, &all, &all, true, Look::Plain, vec2(0.0, 22.0)).clicked() {
                *list = toggle(*list, StatusList::Notices);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let panic = t.tr("status-panic");
            if button(
                ui,
                &panic.to_uppercase(),
                &panic,
                true,
                Look::Plain,
                vec2(80.0, 24.0),
            )
            .clicked()
            {
                f.send(Command::Control(ControlAction::Panic));
            }
        });
    });
    lists(ui.ctx(), f, list);
}

fn toggle(current: StatusList, which: StatusList) -> StatusList {
    if current == which {
        StatusList::None
    } else {
        which
    }
}

fn lists(ctx: &egui::Context, f: &Frame<'_>, list: &mut StatusList) {
    let t = f.t;
    let (title, lines): (String, Vec<String>) = match list {
        StatusList::None => return,
        StatusList::Substitutions => (
            t.tr("status-substitutions-title"),
            f.snap
                .substitutions
                .iter()
                .map(|s| {
                    t.tr_args(
                        "status-substitution",
                        &[
                            ("bank", s.bank.into()),
                            ("program", (u16::from(s.program) + 1).into()),
                            ("level", t.tr(fallback_key(s.level)).into()),
                        ],
                    )
                })
                .collect(),
        ),
        StatusList::Notices => (
            t.tr("status-notices"),
            f.snap
                .messages
                .iter()
                .rev()
                .map(|n| notice_text(t, n))
                .collect(),
        ),
    };
    let mut open = true;
    egui::Window::new(title)
        .id(egui::Id::unique("status-list"))
        .open(&mut open)
        .collapsible(false)
        .default_size([420.0, 320.0])
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for line in lines {
                    ui.label(line);
                }
            });
        });
    if !open {
        *list = StatusList::None;
    }
}

pub(crate) fn fallback_key(level: fk_model::soundmap::Fallback) -> &'static str {
    use fk_model::soundmap::Fallback::*;
    match level {
        Exact => "fallback-exact",
        SameMsbProgram => "fallback-same-msb",
        GeneralMidi => "fallback-general-midi",
        FirstSound => "fallback-first-sound",
        Nothing => "fallback-nothing",
    }
}
