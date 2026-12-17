//! The header (spec §6.2, first two rows): style, tempo, bar and beat,
//! chord, transpose, and the MIDI and audio state.

use egui::{RichText, Ui, vec2};
use fk_engine::audio::AudioStatus;
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;

use super::app::Frame;
use super::widgets::{Look, button, caption};
use super::{fonts, format, theme};

const STEP: egui::Vec2 = egui::Vec2::new(26.0, 24.0);

fn value(ui: &mut Ui, text: String) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(fonts::semibold(16.0))
                .color(theme::TEXT),
        )
        .selectable(false),
    );
}

fn step(ui: &mut Ui, f: &Frame<'_>, text: &str, key: &str, action: ControlAction) {
    if super::widgets::action(ui, text, &f.t.tr(key), true, STEP).clicked() {
        f.send(Command::Control(action));
    }
}

/// A state dot with its name. In a right-to-left layout the name is
/// added first.
fn dot(ui: &mut Ui, name: String, color: egui::Color32) {
    ui.label(RichText::new(name).font(fonts::medium(12.0)));
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.5, color);
}

/// The microphone switch, lit while the voice is heard, and the input's
/// level beside it once a microphone is chosen.
fn mic(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    let look = if f.snap.mic_on {
        Look::Lit
    } else {
        Look::Plain
    };
    let text = format!(
        "{} {}",
        egui_phosphor::regular::MICROPHONE,
        t.tr("header-mic")
    );
    let name = t.tr("action-mic");
    if button(ui, &text, &name, true, look, vec2(72.0, 24.0)).clicked() {
        f.send(Command::Control(ControlAction::Mic));
    }
    if f.snap.config.mic.device.is_some() {
        let level = f.c.telemetry().mic_level() as f32 / 1000.0;
        ui.add(
            egui::ProgressBar::new(level.clamp(0.0, 1.0))
                .desired_width(48.0)
                .desired_height(6.0),
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// The record switch: lit with the time elapsed while recording.
fn record(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    let (text, name, look) = match f.snap.recording {
        Some(since) => {
            let s = since.elapsed().as_secs();
            let time = format!("{:02}:{:02}", s / 60, s % 60);
            (
                format!("{} {time}", egui_phosphor::regular::RECORD),
                t.tr_args("header-recording", &[("time", time.as_str().into())]),
                Look::Lit,
            )
        }
        None => (
            format!("{} {}", egui_phosphor::regular::RECORD, t.tr("header-rec")),
            t.tr("action-record"),
            Look::Plain,
        ),
    };
    if button(ui, &text, &name, true, look, vec2(84.0, 24.0)).clicked() {
        f.send(Command::Control(ControlAction::Record));
    }
    if f.snap.recording.is_some() {
        // The time moves on its own.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// Draws the header; the kind of file the library was asked for (the
/// style or the song button), if it was.
pub fn show(ui: &mut Ui, f: &Frame<'_>) -> Option<fk_library::FileKind> {
    let mut library = None;
    let t = f.t;
    let tel = f.c.telemetry();
    ui.horizontal(|ui| {
        let style = match &f.snap.style {
            Some(s) => t.tr_args("header-style", &[("name", s.name.as_str().into())]),
            None => t.tr("header-style-none"),
        };
        let open = egui::Button::new(
            RichText::new(format!("{style}  {}", egui_phosphor::regular::CARET_DOWN))
                .font(fonts::medium(13.0)),
        )
        .min_size(vec2(220.0, 26.0));
        let r = ui.add(open);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &style));
        if r.clicked() {
            library = Some(fk_library::FileKind::Style);
        }
        let song = match &f.snap.song {
            Some(s) => t.tr_args("header-song", &[("name", s.name.as_str().into())]),
            None => t.tr("header-song-none"),
        };
        let open = egui::Button::new(RichText::new(&song).font(fonts::medium(13.0)))
            .min_size(vec2(120.0, 26.0));
        let r = ui.add(open);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &song));
        if r.clicked() {
            library = Some(fk_library::FileKind::Song);
        }
        ui.add_space(16.0);
        value(ui, format::tempo(tel.tempo()));
        step(ui, f, "−", "header-tempo-down", ControlAction::TempoDown);
        step(ui, f, "+", "header-tempo-up", ControlAction::TempoUp);
        if button(
            ui,
            &t.tr("header-tap"),
            &t.tr("header-tap-tempo"),
            true,
            Look::Plain,
            vec2(44.0, 24.0),
        )
        .clicked()
        {
            f.send(Command::Control(ControlAction::TapTempo));
        }
        ui.add_space(16.0);
        let bar = if tel.bar() == 0 {
            t.tr("header-bar-stopped")
        } else {
            t.tr_args(
                "header-bar",
                &[("bar", tel.bar().into()), ("beat", tel.beat().into())],
            )
        };
        value(ui, bar);
        ui.add_space(16.0);
        record(ui, f);
        mic(ui, f);
    });
    ui.horizontal(|ui| {
        caption(ui, t.tr("header-chord"));
        let chord =
            format::chord_from_code(tel.chord()).map_or_else(|| "–".to_owned(), format::chord_name);
        value(ui, chord);
        ui.add_space(24.0);
        caption(ui, t.tr("header-transpose"));
        let tr = f.snap.transport.transpose;
        value(
            ui,
            if tr == 0 {
                "0".to_owned()
            } else {
                format!("{tr:+}")
            },
        );
        step(
            ui,
            f,
            "−",
            "header-transpose-down",
            ControlAction::TransposeDown,
        );
        step(
            ui,
            f,
            "+",
            "header-transpose-up",
            ControlAction::TransposeUp,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let audio = match f.snap.audio.as_ref().map(|a| &a.status) {
                Some(AudioStatus::Running { .. }) => theme::LIT,
                Some(AudioStatus::Lost { .. }) => theme::DANGER,
                None => theme::NEUTRAL_600,
            };
            dot(ui, t.tr("header-audio"), audio);
            let midi = if f.snap.ports.iter().any(|(_, on)| *on) {
                theme::LIT
            } else {
                theme::NEUTRAL_600
            };
            dot(ui, t.tr("header-midi"), midi);
        });
    });
    library
}
