//! Settings › Controls: the bindings editor (Phase 2 design §2.4).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use egui_kittest::kittest::Queryable;
use fk_engine::conductor::Command;
use fk_model::control::{
    Binding, ControlAction as A, ControlSource, Shortcut, default_bindings, default_shortcuts,
};

use crate::fake::{FakeController, harness};
use crate::ui_settings::{configs, open};

type H = egui_kittest::Harness<'static, fk_app::ui::app::AppUi>;

fn cc(n: u8) -> ControlSource {
    ControlSource::Cc {
        channel: None,
        controller: n,
    }
}

fn controls(h: &mut H) {
    open(h, "Controls");
}

fn shortcut_lists(fake: &FakeController) -> Vec<Vec<Shortcut>> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetShortcuts(s) => Some(s),
            _ => None,
        })
        .collect()
}

fn binding_lists(fake: &FakeController) -> Vec<Vec<Binding>> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetBindings(b) => Some(b),
            _ => None,
        })
        .collect()
}

fn key_of(list: &[Shortcut], a: A) -> Option<&str> {
    list.iter().find(|s| s.action == a).map(|s| s.key.as_str())
}

fn set_shortcuts(fake: &FakeController, list: Vec<Shortcut>) {
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.controls.shortcuts = list;
        s.config = Arc::new(c);
    });
}

#[test]
fn rows_show_control_and_key() {
    let (mut h, _) = harness();
    controls(&mut h);
    for text in ["Start / stop", "CC 66, any channel", "Space", "Fill", "F5"] {
        assert!(h.query_by_label(text).is_some(), "{text}");
    }
    assert!(h.query_by_label("Learn a control for Fill").is_some());
    assert!(h.query_by_label("Learn a key for Fill").is_some());
}

#[test]
fn learn_a_control_starts_learning() {
    let (mut h, fake) = harness();
    controls(&mut h);
    h.get_by_label("Learn a control for Fill").click();
    h.run_steps(2);
    assert!(matches!(
        fake.commands().last(),
        Some(Command::Learn(Some(A::Fill)))
    ));
    fake.set(|s| s.learn = Some(A::Fill));
    h.run_steps(2);
    assert!(h.query_by_label_contains("Press a pedal").is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(matches!(fake.commands().last(), Some(Command::Learn(None))));
}

#[test]
fn learn_a_key_sets_it() {
    let (mut h, fake) = harness();
    controls(&mut h);
    h.get_by_label("Learn a key for Fill").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Press a key").is_some());
    h.key_press(egui::Key::Q);
    h.run_steps(2);
    let sent = shortcut_lists(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(key_of(&sent[0], A::Fill), Some("Q"));
    assert!(!sent[0].iter().any(|s| s.key == "F5"));
    assert!(h.query_by_label_contains("Press a key").is_none());
}

#[test]
fn learning_a_used_key_asks_and_keep_changes_nothing() {
    let (mut h, fake) = harness();
    controls(&mut h);
    h.get_by_label("Learn a key for Fill").click();
    h.run_steps(2);
    h.key_press(egui::Key::F6);
    h.run_steps(2);
    assert!(h.query_by_label_contains("F6 is used by Break").is_some());
    h.get_by_label("Keep").click();
    h.run_steps(2);
    assert!(shortcut_lists(&fake).is_empty());
    h.get_by_label("Learn a key for Fill").click();
    h.run_steps(2);
    h.key_press(egui::Key::F6);
    h.run_steps(2);
    h.get_by_label("Move").click();
    h.run_steps(2);
    let sent = shortcut_lists(&fake);
    assert_eq!(sent.len(), 1);
    assert_eq!(key_of(&sent[0], A::Fill), Some("F6"));
    assert_eq!(key_of(&sent[0], A::Break), None);
}

#[test]
fn escape_cancels_key_learning() {
    let (mut h, fake) = harness();
    controls(&mut h);
    h.get_by_label("Learn a key for Fill").click();
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(shortcut_lists(&fake).is_empty());
    assert!(h.query_by_label_contains("Press a key").is_none());
    // Still in the settings: this Escape only cancelled.
    assert!(h.query_by_label("Learn a key for Fill").is_some());
    // A chord is never learned.
    h.get_by_label("Learn a key for Fill").click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Q);
    h.run_steps(2);
    assert!(shortcut_lists(&fake).is_empty());
}

#[test]
fn learn_offer_asks_and_move_confirms() {
    let (mut h, fake) = harness();
    controls(&mut h);
    fake.set(|s| {
        s.learn_offer = Some((
            Binding {
                source: cc(66),
                action: A::Fill,
            },
            A::StartStop,
        ));
    });
    h.run_steps(2);
    assert!(
        h.query_by_label_contains("CC 66, any channel is used by Start / stop")
            .is_some()
    );
    h.get_by_label("Move").click();
    h.run_steps(2);
    assert!(matches!(
        fake.commands().last(),
        Some(Command::ConfirmLearn(true))
    ));
}

#[test]
fn remove_and_reset_send_lists() {
    let (mut h, fake) = harness();
    controls(&mut h);
    h.get_by_label("Remove the control of Next variation")
        .click();
    h.run_steps(2);
    let b = binding_lists(&fake);
    assert_eq!(b.len(), 1);
    assert!(!b[0].iter().any(|x| x.action == A::NextVariation));
    h.get_by_label("Remove the key of Fill").click();
    h.run_steps(2);
    let s = shortcut_lists(&fake);
    assert_eq!(key_of(&s[0], A::Fill), None);
    let mut list = default_shortcuts();
    list.retain(|s| s.action != A::Fill);
    set_shortcuts(&fake, list);
    h.run_steps(2);
    h.get_by_label("Reset Fill").click();
    h.run_steps(2);
    let s = shortcut_lists(&fake);
    assert_eq!(s.len(), 2);
    assert_eq!(key_of(&s[1], A::Fill), Some("F5"));
}

#[test]
fn reset_of_a_taken_default_asks() {
    let (mut h, fake) = harness();
    let mut list = default_shortcuts();
    list.retain(|s| s.action != A::Fill && s.action != A::Break);
    list.push(Shortcut {
        key: "F5".to_owned(),
        action: A::Break,
    });
    set_shortcuts(&fake, list);
    controls(&mut h);
    h.get_by_label("Reset Fill").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("F5 is used by Break").is_some());
    h.get_by_label("Move").click();
    h.run_steps(2);
    let s = shortcut_lists(&fake);
    assert_eq!(s.len(), 1);
    assert_eq!(key_of(&s[0], A::Fill), Some("F5"));
    assert_eq!(key_of(&s[0], A::Break), None);
}

#[test]
fn restore_all_resets_both_lists() {
    let (mut h, fake) = harness();
    set_shortcuts(&fake, Vec::new());
    controls(&mut h);
    h.get_by_label("Restore all defaults").click();
    h.run_steps(2);
    assert_eq!(binding_lists(&fake), [default_bindings()]);
    assert_eq!(shortcut_lists(&fake), [default_shortcuts()]);
}

#[test]
fn pedal_fields_edit_config() {
    let (mut h, fake) = harness();
    controls(&mut h);
    let c = h
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, "Switch threshold")
        .rect()
        .center();
    h.drag_at(c);
    h.run_steps(1);
    for dx in [10.0, 20.0, 30.0] {
        h.hover_at(c + egui::vec2(dx, 0.0));
        h.run_steps(1);
    }
    h.drop_at(c + egui::vec2(30.0, 0.0));
    h.run_steps(2);
    let sent = configs(&fake);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].controls.switch_threshold > 64);
    for name in ["Switch hysteresis", "Debounce (ms)"] {
        assert!(
            h.query_by_role_and_label(egui::accesskit::Role::SpinButton, name)
                .is_some()
        );
    }
}

#[test]
fn leaving_the_tab_cancels_learning() {
    let (mut h, fake) = harness();
    controls(&mut h);
    h.get_by_label("Learn a key for Fill").click();
    h.run_steps(2);
    fake.set(|s| s.learn = Some(A::Break));
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, "MIDI")
        .click();
    h.run_steps(2);
    assert!(matches!(fake.commands().last(), Some(Command::Learn(None))));
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Controls")
        .click();
    h.run_steps(2);
    h.key_press(egui::Key::Q);
    h.run_steps(2);
    assert!(shortcut_lists(&fake).is_empty());
}

#[test]
fn escape_cancels_control_learning_without_leaving() {
    let (mut h, fake) = harness();
    controls(&mut h);
    fake.set(|s| s.learn = Some(A::Fill));
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(matches!(fake.commands().last(), Some(Command::Learn(None))));
    assert!(h.query_by_label("Learn a key for Fill").is_some());
}

#[test]
fn learning_an_arrow_key_sees_its_owner() {
    let (mut h, fake) = harness();
    controls(&mut h);
    h.get_by_label("Learn a key for Fill").click();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowUp);
    h.run_steps(2);
    assert!(h.query_by_label_contains("is used by Tempo up").is_some());
    h.get_by_label("Move").click();
    h.run_steps(2);
    let s = shortcut_lists(&fake);
    assert_eq!(s.len(), 1);
    assert!(!s[0].iter().any(|x| x.action == A::TempoUp));
    let fill = key_of(&s[0], A::Fill).unwrap();
    assert_eq!(egui::Key::from_name(fill), Some(egui::Key::ArrowUp));
}

#[test]
fn move_uses_the_lists_as_they_are_then() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.controls.bindings = vec![Binding {
            source: cc(66),
            action: A::Break,
        }];
        s.config = Arc::new(c);
    });
    controls(&mut h);
    h.get_by_label("Reset Start / stop").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("is used by Break").is_some());
    // A control learned while the question is open.
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.controls.bindings.push(Binding {
            source: cc(80),
            action: A::Fill,
        });
        s.config = Arc::new(c);
    });
    h.run_steps(2);
    h.get_by_label("Move").click();
    h.run_steps(2);
    let b = binding_lists(&fake);
    assert_eq!(b.len(), 1, "{b:?}");
    assert!(b[0].contains(&Binding {
        source: cc(80),
        action: A::Fill
    }));
    assert!(b[0].contains(&Binding {
        source: cc(66),
        action: A::StartStop
    }));
}
