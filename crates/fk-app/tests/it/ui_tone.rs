//! The organ and the arpeggiator in the parts band (Phase 7 design §7.3).

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use fk_engine::conductor::Command;
use fk_model::arpeggio::{ArpPattern, ArpSettings};
use fk_model::organ::OrganSettings;
use fk_model::zones::KeyboardPart;

use crate::fake::{FakeController, harness};

fn organs_sent(fake: &FakeController) -> Vec<(KeyboardPart, Option<OrganSettings>)> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetOrgan { part, settings } => Some((part, settings)),
            _ => None,
        })
        .collect()
}

fn arps_sent(fake: &FakeController) -> Vec<(KeyboardPart, ArpSettings)> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetArp { part, settings } => Some((part, settings)),
            _ => None,
        })
        .collect()
}

#[test]
fn r59_the_sound_picker_offers_the_organ() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    h.get_by_label("Right 2 sound: none").click();
    h.run_steps(2);
    h.get_by_label("Drawbar organ").click();
    h.run_steps(2);
    assert_eq!(
        organs_sent(&fake),
        vec![(KeyboardPart::Right2, Some(OrganSettings::default()))]
    );
}

#[test]
fn r59_a_part_playing_the_organ_opens_its_drawbars() {
    let (mut h, fake) = harness();
    fake.set(|s| s.organs[0] = Some(OrganSettings::default()));
    h.run_steps(2);
    h.get_by_label("Right 1 sound: Drawbar organ").click();
    h.run_steps(2);
    let drawbar = h.get_by_role_and_label(Role::Slider, "16′");
    // The mixer's fader.
    assert_eq!(drawbar.rect().width(), 28.0);
    drawbar.focus();
    h.run_steps(1);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    let sent = organs_sent(&fake);
    let last = sent.last().expect("a SetOrgan");
    assert_eq!(last.0, KeyboardPart::Right1);
    assert_eq!(last.1.map(|o| o.drawbars[0]), Some(7));
    // Percussion on.
    h.get_by_role_and_label(Role::Button, "Percussion").click();
    h.run_steps(2);
    let sent = organs_sent(&fake);
    assert!(
        sent.last()
            .and_then(|s| s.1)
            .is_some_and(|o| o.percussion.on)
    );
    // Another sound: the picker opens.
    h.get_by_label("Choose another sound…").click();
    h.run_steps(2);
    assert!(h.query_by_label("Sound for Right 1").is_some());
}

#[test]
fn r60_the_arpeggiator_panel_switches_and_shapes_it() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    // Left has none.
    assert!(h.query_by_label("Left arpeggiator: off").is_none());
    h.get_by_label("Right 1 arpeggiator: off").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Arpeggiator").click();
    h.run_steps(2);
    let sent = arps_sent(&fake);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, KeyboardPart::Right1);
    assert!(sent[0].1.on);
    fake.set(|s| s.arps[0] = sent[0].1);
    h.run_steps(2);
    assert!(h.query_by_label("Right 1 arpeggiator: on").is_some());
    h.get_by_role_and_label(Role::Button, "Down").click();
    h.run_steps(2);
    let sent = arps_sent(&fake);
    let last = sent.last().expect("a SetArp");
    assert_eq!((last.1.on, last.1.pattern), (true, ArpPattern::Down));
}

#[test]
fn r59_choosing_the_organ_for_a_plugin_part_ends_the_plugin() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut cfg = (*s.config).clone();
        cfg.sound.keyboard_plugins[0] = Some(fk_model::control::PluginSound {
            id: "x".into(),
            path: "/p/x.clap".into(),
            name: "Synth X".into(),
            state: None,
        });
        s.config = std::sync::Arc::new(cfg);
    });
    h.run_steps(2);
    h.get_by_label("Right 1 sound: Synth X (starting)").click();
    h.run_steps(2);
    h.get_by_label("Drawbar organ").click();
    h.run_steps(2);
    assert!(fake.commands().iter().any(|c| matches!(
        c,
        Command::SetKeyboardPlugin {
            part: KeyboardPart::Right1,
            plugin: None
        }
    )));
    assert_eq!(organs_sent(&fake).len(), 1);
}
