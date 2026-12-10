//! The bindings editor's conductor side (Phase 2 design §2.4).

use std::sync::atomic::Ordering;

use fk_engine::conductor::Command;
use fk_model::config::Config;
use fk_model::control::{Binding, ControlAction, ControlEvent, ControlSource, Shortcut};

use crate::conductor::Rig;

fn cc(n: u8) -> ControlSource {
    ControlSource::Cc {
        channel: None,
        controller: n,
    }
}

fn learn(rig: &mut Rig, action: ControlAction, source: ControlSource) {
    rig.send(Command::Learn(Some(action)));
    rig.tick(10);
    assert!(
        rig.h
            .control
            .try_send(ControlEvent::Learned(source))
            .is_ok()
    );
    rig.tick(10);
}

#[test]
fn learning_a_free_control_binds_it() {
    let mut rig = Rig::new(Config::default());
    learn(&mut rig, ControlAction::Fill, cc(80));
    let snap = rig.snap();
    assert!(snap.config.controls.bindings.contains(&Binding {
        source: cc(80),
        action: ControlAction::Fill
    }));
    assert_eq!(snap.learn_offer, None);
    assert_eq!(snap.learn, None);
}

#[test]
fn learning_a_used_control_waits_for_confirmation() {
    let mut rig = Rig::new(Config::default());
    let before = rig.snap().config.controls.bindings.clone();
    learn(&mut rig, ControlAction::Fill, cc(66));
    let snap = rig.snap();
    let offer = Binding {
        source: cc(66),
        action: ControlAction::Fill,
    };
    assert_eq!(snap.learn_offer, Some((offer, ControlAction::StartStop)));
    assert_eq!(snap.config.controls.bindings, before);
    assert!(!rig.h.learning.load(Ordering::Relaxed));
    rig.send(Command::ConfirmLearn(true));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.learn_offer, None);
    assert!(snap.config.controls.bindings.contains(&offer));
    assert!(rig.h.bindings.load().contains(&offer));
    assert!(
        !snap
            .config
            .controls
            .bindings
            .iter()
            .any(|b| b.action == ControlAction::StartStop)
    );
    // Keep: nothing changes.
    let now = snap.config.controls.bindings.clone();
    learn(&mut rig, ControlAction::Break, cc(66));
    assert!(rig.snap().learn_offer.is_some());
    rig.send(Command::ConfirmLearn(false));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.learn_offer, None);
    assert_eq!(snap.config.controls.bindings, now);
}

#[test]
fn cancel_learn_drops_the_offer() {
    let mut rig = Rig::new(Config::default());
    learn(&mut rig, ControlAction::Fill, cc(66));
    assert!(rig.snap().learn_offer.is_some());
    rig.send(Command::Learn(None));
    rig.tick(10);
    assert_eq!(rig.snap().learn_offer, None);
    rig.send(Command::ConfirmLearn(true));
    rig.tick(10);
    assert!(
        !rig.snap()
            .config
            .controls
            .bindings
            .iter()
            .any(|b| b.action == ControlAction::Fill)
    );
}

#[test]
fn set_shortcuts_is_kept_by_set_config() {
    let mut rig = Rig::new(Config::default());
    let list = vec![Shortcut {
        key: "Q".to_owned(),
        action: ControlAction::Fill,
    }];
    rig.send(Command::SetShortcuts(list.clone()));
    rig.tick(10);
    assert_eq!(rig.snap().config.controls.shortcuts, list);
    rig.send(Command::SetConfig(Box::default()));
    rig.tick(10);
    assert_eq!(rig.snap().config.controls.shortcuts, list);
}
