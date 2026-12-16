//! Buttons with a state colour and an accessible name of their own, so
//! a button that shows "B" is "Main B, playing" to a screen reader and to
//! the tests.

use egui::{Button, Color32, Response, RichText, Ui, Vec2};

use super::pulse::lamp;
use super::{fonts, theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// Playing now.
    Lit,
    /// Next, at the coming boundary: blinks with the beat.
    Pending,
    /// A switch that is on.
    On,
    /// A switch that is on and waiting for the player (sync start before
    /// the first chord): blinks with the beat.
    Waiting,
    /// The Start/Stop lamp while the style plays: a flash on each beat,
    /// in the accent colour on the first beat of the bar.
    Beat,
}

/// Where the lamps are in the beat this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beat {
    pub phase: f32,
    pub downbeat: bool,
}

fn beat_id() -> egui::Id {
    egui::Id::unique("fk-lamp-beat")
}

/// Sets the beat the lamps blink with for this frame.
pub fn set_beat(ctx: &egui::Context, beat: Beat) {
    ctx.data_mut(|d| d.insert_temp(beat_id(), beat));
}

fn fill(ui: &Ui, look: Look) -> Option<Color32> {
    let beat = || -> Beat { ui.ctx().data(|d| d.get_temp(beat_id())).unwrap_or_default() };
    let blink = |on: Color32| {
        if lamp(beat().phase) {
            on.gamma_multiply(0.75)
        } else {
            theme::NEUTRAL_900
        }
    };
    match look {
        Look::Plain => None,
        Look::Lit => Some(theme::LIT.gamma_multiply(0.75)),
        Look::On => Some(theme::ON.gamma_multiply(0.75)),
        Look::Pending => Some(blink(theme::PENDING)),
        Look::Waiting => Some(blink(theme::ON)),
        Look::Beat => {
            let b = beat();
            Some(match (lamp(b.phase), b.downbeat) {
                (true, true) => theme::ACCENT.gamma_multiply(0.9),
                (true, false) => theme::LIT.gamma_multiply(0.9),
                (false, _) => theme::LIT.gamma_multiply(0.45),
            })
        }
    }
}

/// A button showing `text`, named `name` for accessibility.
pub fn button(
    ui: &mut Ui,
    text: &str,
    name: &str,
    enabled: bool,
    look: Look,
    min: Vec2,
) -> Response {
    let mut b = Button::new(RichText::new(text).font(fonts::medium(13.0))).min_size(min);
    if let Some(c) = fill(ui, look) {
        b = b.fill(c);
    }
    let r = ui.add_enabled(enabled, b);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    r
}

/// A text label in the theme's caption style.
pub fn caption(ui: &mut Ui, text: String) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(fonts::semibold(11.0))
                .color(theme::NEUTRAL_500),
        )
        .selectable(false),
    );
}

/// Sends the snapshot's configuration with `change` applied, if that
/// changed anything.
pub(crate) fn edit_config(
    f: &super::app::Frame<'_>,
    change: impl FnOnce(&mut fk_model::config::Config),
) {
    let mut cfg = (*f.snap.config).clone();
    change(&mut cfg);
    if cfg != *f.snap.config {
        f.send(fk_engine::conductor::Command::SetConfig(Box::new(cfg)));
    }
}

/// A slider that reports its value once per gesture: on release, or on a
/// click or keyboard change. `held` keeps the value while it is dragged;
/// `saved` is the value in the configuration.
pub(crate) fn gesture_slider(
    ui: &mut Ui,
    held: &mut Option<f32>,
    saved: f32,
    range: std::ops::RangeInclusive<f32>,
    step: f64,
    name: &str,
) -> Option<f32> {
    if held.is_some_and(|v| (v - saved).abs() < 1e-4) {
        *held = None;
    }
    let mut value = held.unwrap_or(saved);
    let r = ui.add(egui::Slider::new(&mut value, range).step_by(step));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, name));
    if r.changed() {
        *held = Some(value);
    }
    if r.drag_stopped() || (r.changed() && !r.dragged()) {
        return held.take();
    }
    None
}

/// A number field that reports its value once per gesture, as
/// [`gesture_slider`] does.
pub(crate) fn gesture_number<T: egui::emath::Numeric>(
    ui: &mut Ui,
    held: &mut Option<T>,
    saved: T,
    range: std::ops::RangeInclusive<T>,
    name: &str,
) -> Option<T> {
    if *held == Some(saved) {
        *held = None;
    }
    let mut value = held.unwrap_or(saved);
    let r = ui.add(egui::DragValue::new(&mut value).range(range));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, name));
    if r.changed() {
        *held = Some(value);
    }
    if r.drag_stopped() || (r.changed() && !r.dragged()) {
        return held.take();
    }
    None
}
