#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;
use std::sync::Arc;

use egui_kittest::kittest::Queryable;
use fk_engine::conductor::Command;
use fk_engine::snapshot::StyleInfo;
use fk_model::control::ControlAction;
use fk_model::registration::{Bank, FreezeGroup, Registration};

use crate::fake::{FakeController, harness};

fn with_bank(fake: &FakeController) {
    let mut b = Bank::new("Gig");
    b.slots = vec![
        Some(Registration {
            name: "Ballad".to_owned(),
            ..Registration::default()
        }),
        None,
        None,
        Some(Registration {
            name: "A very long registration name".to_owned(),
            ..Registration::default()
        }),
    ];
    fake.set(|s| {
        s.banks = Arc::new(vec![b, Bank::new("Other")]);
        s.style = Some(StyleInfo {
            path: PathBuf::from("/styles/Swing.sty"),
            name: "Swing".into(),
            sections: Vec::new(),
            tempo: 12_000,
            presets: 0,
            time_signature: (4, 4),
        });
    });
}

#[test]
fn slot_click_recalls() {
    let (mut h, fake) = harness();
    with_bank(&fake);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Gig").is_some());
    h.get_by_label("Registration 1: Ballad").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::Registration(0)))),
        "{:?}",
        fake.commands()
    );
}

#[test]
fn memory_then_slot_asks_a_name_and_stores() {
    let (mut h, fake) = harness();
    with_bank(&fake);
    h.run_steps(2);
    h.get_by_label("Store mode").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::StoreMode)))
    );
    fake.set(|s| s.memory = true);
    h.run_steps(2);
    h.get_by_label("Registration 3 (empty)").click();
    h.run_steps(2);
    assert!(h.query_by_label("Registration name").is_some());
    h.get_by_label("Store").click();
    h.run_steps(2);
    assert!(
        fake.commands().iter().any(|c| matches!(
            c,
            Command::StoreRegistration { slot: 2, name } if name == "Swing"
        )),
        "{:?}",
        fake.commands()
    );
    assert!(h.query_by_label("Registration name").is_none());
}

#[test]
fn cancelling_the_name_leaves_memory_mode() {
    let (mut h, fake) = harness();
    with_bank(&fake);
    fake.set(|s| s.memory = true);
    h.run_steps(2);
    h.get_by_label("Registration 2 (empty)").click();
    h.run_steps(2);
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::SetStoreMode(false)))
    );
    assert!(
        !fake
            .commands()
            .iter()
            .any(|c| matches!(c, Command::StoreRegistration { .. }))
    );
}

#[test]
fn freeze_menu_sets_config() {
    let (mut h, fake) = harness();
    with_bank(&fake);
    h.run_steps(2);
    h.get_by_label("Freeze").click();
    h.run_steps(2);
    h.get_by_label("Style, tempo and variation").click();
    h.run_steps(2);
    assert!(
        fake.commands().iter().any(|c| matches!(
            c,
            Command::SetConfig(cfg) if cfg.registration.freeze == [FreezeGroup::Style]
        )),
        "{:?}",
        fake.commands()
    );
}

#[test]
fn bank_arrows_send_actions() {
    let (mut h, fake) = harness();
    with_bank(&fake);
    h.run_steps(2);
    h.get_by_label("Next registration bank").click();
    h.get_by_label("Previous registration bank").click();
    h.get_by_label("Add a bank").click();
    h.run_steps(2);
    let cmds = fake.commands();
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::Control(ControlAction::NextBank)))
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::Control(ControlAction::PreviousBank)))
    );
    assert!(cmds.iter().any(|c| matches!(c, Command::AddBank)));
}

#[test]
fn a_digit_in_memory_mode_asks_a_name() {
    let (mut h, fake) = harness();
    with_bank(&fake);
    fake.set(|s| s.memory = true);
    h.run_steps(2);
    h.key_press(egui::Key::Num3);
    h.run_steps(2);
    assert!(h.query_by_label("Registration name").is_some());
    assert!(
        !fake
            .commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::Registration(_))))
    );
}

#[test]
fn the_recalled_slot_is_marked() {
    let (mut h, fake) = harness();
    with_bank(&fake);
    fake.set(|s| s.recalled = Some(("Gig".to_owned(), 0)));
    h.run_steps(2);
    assert!(
        h.query_by_label("Registration 1: Ballad, current")
            .is_some()
    );
    // Another bank's slot 1 is not the one recalled.
    fake.set(|s| s.bank = 1);
    h.run_steps(2);
    assert!(h.query_by_label_contains("current").is_none());
}
