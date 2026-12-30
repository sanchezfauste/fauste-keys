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
use fk_engine::snapshot::{LoopInfo, LoopView, StyleInfo};
use fk_engine::telemetry_set as set;
use fk_model::chord_loop::{ChordLoop, LoopLight};
use fk_model::control::ControlAction;
use fk_model::registration::{Bank, FreezeGroup, Registration};

use crate::fake::{FakeController, harness};

type H = egui_kittest::Harness<'static, fk_app::ui::app::AppUi>;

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
            Command::StoreRegistration { slot: 2, name, chord_loop: false } if name == "Swing"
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
    h.get_by_label("Style, tempo, variation and chord loop")
        .click();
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

fn eight_bars() -> Arc<ChordLoop> {
    Arc::new(ChordLoop {
        bars: 8,
        chords: Vec::new(),
    })
}

fn ask_to_store(info: Option<LoopInfo>, looping: LoopLight) -> (H, Arc<FakeController>) {
    let (mut h, fake) = harness();
    with_bank(&fake);
    let bars = info.as_ref().map_or(0, |l| l.chords.bars);
    fake.set(|s| {
        s.memory = true;
        s.chord_loop = info;
    });
    let view = LoopView {
        looping,
        bars,
        ..LoopView::default()
    };
    set::chord_loop(&fake.telemetry, view.bits());
    h.run_steps(2);
    h.get_by_label("Registration 3 (empty)").click();
    h.run_steps(2);
    (h, fake)
}

fn kept(h: &mut H, fake: &FakeController) -> bool {
    h.get_by_label("Store").click();
    h.run_steps(2);
    fake.commands()
        .iter()
        .find_map(|c| match c {
            Command::StoreRegistration { chord_loop, .. } => Some(*chord_loop),
            _ => None,
        })
        .unwrap()
}

#[test]
fn r80_the_store_window_offers_the_loop() {
    let info = |fresh| {
        Some(LoopInfo {
            chords: eight_bars(),
            fresh,
        })
    };
    for (fresh, looping, want) in [
        (true, LoopLight::Off, true),
        (false, LoopLight::On, true),
        (false, LoopLight::Waiting, true),
        (false, LoopLight::Off, false),
    ] {
        let (mut h, fake) = ask_to_store(info(fresh), looping);
        assert_eq!(kept(&mut h, &fake), want, "{fresh} {looping:?}");
    }
    let (mut h, fake) = ask_to_store(info(false), LoopLight::Off);
    h.get_by_label("Chord loop (8 bars)").click();
    h.run_steps(2);
    assert!(kept(&mut h, &fake));
    let (mut h, fake) = ask_to_store(None, LoopLight::Off);
    assert!(h.query_by_label_contains("Chord loop (").is_none());
    assert!(!kept(&mut h, &fake));
}

#[test]
fn r80_the_tick_follows_the_loop_until_it_is_touched() {
    // The first recording ends with the window open.
    let (mut h, fake) = ask_to_store(None, LoopLight::Off);
    let info = Some(LoopInfo {
        chords: eight_bars(),
        fresh: true,
    });
    fake.set(|s| s.chord_loop = info);
    h.run_steps(2);
    assert!(kept(&mut h, &fake));
}

#[test]
fn r80_storing_over_the_same_loop_keeps_it() {
    let (mut h, fake) = harness();
    with_bank(&fake);
    fake.set(|s| {
        s.memory = true;
        let mut banks = (*s.banks).clone();
        if let Some(r) = &mut banks[0].slots[0] {
            r.chord_loop = Some((*eight_bars()).clone());
        }
        s.banks = Arc::new(banks);
        s.chord_loop = Some(LoopInfo {
            chords: eight_bars(),
            fresh: false,
        });
    });
    h.run_steps(2);
    h.get_by_label("Registration 1: Ballad").click();
    h.run_steps(2);
    assert!(kept(&mut h, &fake));
}
