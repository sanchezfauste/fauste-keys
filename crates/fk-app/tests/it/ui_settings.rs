#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use egui_kittest::kittest::Queryable;
use fk_engine::conductor::Command;
use fk_model::config::Config;
use fk_model::control::ControlAction;

use crate::fake::{FakeController, harness, harness_in};

type H = egui_kittest::Harness<'static, fk_app::ui::app::AppUi>;

/// Opens the settings on `tab`.
pub fn open(h: &mut H, tab: &str) {
    h.get_by_label("Settings").click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, tab)
        .click();
    h.run_steps(2);
}

/// The configurations sent, oldest first.
pub fn configs(fake: &FakeController) -> Vec<Config> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetConfig(c) => Some(*c),
            _ => None,
        })
        .collect()
}

/// Applies the last configuration sent, as the conductor would.
pub fn apply_last(fake: &FakeController) {
    if let Some(c) = configs(fake).pop() {
        fake.set(|s| s.config = Arc::new(c));
    }
}

#[test]
fn the_gear_opens_the_settings_and_back_returns() {
    let (mut h, _) = harness();
    h.get_by_label("Settings").click();
    h.run_steps(2);
    for tab in ["Audio", "MIDI", "Arranger", "Sound", "Interface"] {
        assert!(
            h.query_by_role_and_label(egui::accesskit::Role::Button, tab)
                .is_some(),
            "{tab}"
        );
    }
    assert!(h.query_by_label("Back").is_some());
    assert!(h.query_by_label_contains("Main A").is_none());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Main A").is_some());
    h.get_by_label("Settings").click();
    h.run_steps(2);
    h.get_by_label("Back").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Main A").is_some());
}

#[test]
fn shortcuts_are_off_in_the_settings() {
    let (mut h, fake) = harness();
    h.get_by_label("Settings").click();
    h.run_steps(2);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    assert!(
        !fake
            .commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::StartStop)))
    );
}

#[test]
fn language_switches_live() {
    let (mut h, fake) = harness_in("en-US");
    open(&mut h, "Interface");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Language")
        .click();
    h.run_steps(2);
    h.get_by_label("Español").click();
    h.run_steps(2);
    let last = configs(&fake).pop().unwrap();
    assert_eq!(last.ui.language.as_deref(), Some("es-ES"));
    apply_last(&fake);
    h.run_steps(3);
    assert!(
        h.query_by_role_and_label(egui::accesskit::Role::Button, "Interfaz")
            .is_some()
    );
    assert!(h.query_by_label("Interface").is_none());
}

#[test]
fn scale_sends_once_per_gesture() {
    let (mut h, fake) = harness();
    open(&mut h, "Interface");
    let slider = h.get_by_role_and_label(egui::accesskit::Role::Slider, "Interface scale");
    let rect = slider.rect();
    h.drag_at(rect.left_center() + egui::vec2(4.0, 0.0));
    h.run_steps(1);
    for dx in [20.0, 40.0, 60.0] {
        h.hover_at(rect.left_center() + egui::vec2(dx, 0.0));
        h.run_steps(1);
    }
    h.drop_at(rect.left_center() + egui::vec2(60.0, 0.0));
    h.run_steps(2);
    let sent = configs(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].ui.scale > 1.0);
}
