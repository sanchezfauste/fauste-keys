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

fn combo_pick(h: &mut H, combo: &str, item: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, combo)
        .click();
    h.run_steps(2);
    h.get_by_label(item).click();
    h.run_steps(2);
}

#[test]
fn audio_apply_restarts() {
    let (mut h, fake) = harness();
    fake.set(|s| s.audio_devices = crate::support::fake_hosts());
    open(&mut h, "Audio");
    combo_pick(&mut h, "Audio host", "ALSA");
    combo_pick(&mut h, "Audio device", "USB");
    h.get_by_label("Apply and restart audio").click();
    h.run_steps(2);
    let cmds = fake.commands();
    let n = cmds.len();
    assert!(n >= 2, "{cmds:?}");
    match &cmds[n - 2] {
        Command::SetConfig(c) => {
            assert_eq!(c.audio.host.as_deref(), Some("ALSA"));
            assert_eq!(c.audio.device.as_deref(), Some("USB"));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(cmds[n - 1], Command::RestartAudio));
}

#[test]
fn opening_audio_lists_the_devices() {
    use fk_app::session::ServiceRequest;
    let (mut h, fake) = harness();
    open(&mut h, "Audio");
    h.run_steps(5);
    let asked = fake
        .requests()
        .iter()
        .filter(|r| matches!(r, ServiceRequest::ListAudioDevices))
        .count();
    assert_eq!(asked, 1);
    h.get_by_label("Refresh").click();
    h.run_steps(2);
    let asked = fake
        .requests()
        .iter()
        .filter(|r| matches!(r, ServiceRequest::ListAudioDevices))
        .count();
    assert_eq!(asked, 2);
}

#[test]
fn audio_shows_priority_and_latency() {
    use fk_engine::audio::{AudioReport, AudioStatus};
    let (mut h, fake) = harness();
    fake.set(|s| {
        s.audio = Some(AudioReport {
            status: AudioStatus::Running {
                rate: 48_000,
                block: 128,
            },
            realtime: Some(false),
            xruns: 0,
            contention: 0,
        })
    });
    open(&mut h, "Audio");
    assert!(h.query_by_label("2.7 ms").is_some());
    assert!(h.query_by_label("Refused").is_some());
}
