//! Buttons with a state colour and an accessible name of their own, so
//! a button that shows "B" is "Main B, playing" to a screen reader and to
//! the tests.

use egui::{Response, RichText, Ui, Vec2};

use super::key::Key;
pub use super::key::{Beat, Look, set_beat};
use super::{fonts, theme};

/// A key's label size: larger on the stage view's big keys.
fn key_font(min: Vec2) -> egui::FontId {
    fonts::medium(if min.y >= 56.0 { 22.0 } else { 13.0 })
}

/// A key showing `text`, named `name` for accessibility, with a light
/// window that shows `look`.
pub fn button(
    ui: &mut Ui,
    text: &str,
    name: &str,
    enabled: bool,
    look: Look,
    min: Vec2,
) -> Response {
    icon_key(ui, &[], text, name, enabled, look, min)
}

/// A key with filled icons before its text and a light window.
pub fn icon_key(
    ui: &mut Ui,
    icons: &[&str],
    text: &str,
    name: &str,
    enabled: bool,
    look: Look,
    min: Vec2,
) -> Response {
    Key {
        icons,
        text,
        sub: "",
        name,
        enabled,
        look: Some(look),
        min,
        font: key_font(min),
    }
    .show(ui)
}

/// An action key showing filled icons only.
pub fn icon_action(ui: &mut Ui, icons: &[&str], name: &str, min: Vec2) -> Response {
    Key {
        icons,
        text: "",
        sub: "",
        name,
        enabled: true,
        look: None,
        min,
        font: key_font(min),
    }
    .show(ui)
}

/// An action key (a stepper, an arrow, Tap, Reset): no light window.
pub fn action(ui: &mut Ui, text: &str, name: &str, enabled: bool, min: Vec2) -> Response {
    Key {
        icons: &[],
        text,
        sub: "",
        name,
        enabled,
        look: None,
        min,
        font: key_font(min),
    }
    .show(ui)
}

/// An action key with a second, smaller line under its text: a step key
/// that says what it steps.
pub fn action_sub(
    ui: &mut Ui,
    text: &str,
    sub: &str,
    name: &str,
    enabled: bool,
    min: Vec2,
) -> Response {
    Key {
        icons: &[],
        text,
        sub,
        name,
        enabled,
        look: None,
        min,
        font: fonts::semibold(15.0),
    }
    .show(ui)
}

/// A key with a second, smaller line under its text and a light window.
pub fn two_line_key(
    ui: &mut Ui,
    text: &str,
    sub: &str,
    name: &str,
    enabled: bool,
    look: Look,
    min: Vec2,
) -> Response {
    Key {
        icons: &[],
        text,
        sub,
        name,
        enabled,
        look: Some(look),
        min,
        font: fonts::semibold(12.0),
    }
    .show(ui)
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
