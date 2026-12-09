use fk_engine::conductor::Command;
use fk_model::config::Config;
use fk_model::control::ControlAction;
use fk_model::registration::{Bank, Registration};
use fk_model::setlist::{Setlist, SetlistEntry};

use crate::conductor::Rig;

fn reg(name: &str, tempo: u32) -> Option<Registration> {
    Some(Registration {
        name: name.to_owned(),
        tempo,
        ..Registration::default()
    })
}

fn entry(bank: &str, slot: u8) -> SetlistEntry {
    SetlistEntry {
        bank: bank.to_owned(),
        slot,
        note: String::new(),
    }
}

/// Banks A (slots 0, 1 held) and B (slot 0 held); a setlist of five
/// entries, the 2nd (missing bank) and 4th (empty slot) unusable.
fn rig() -> Rig {
    let mut rig = Rig::new(Config::default());
    let mut a = Bank::new("A");
    a.slots = vec![reg("a0", 9_000), reg("a1", 10_000)];
    let mut b = Bank::new("B");
    b.slots = vec![reg("b0", 11_000)];
    rig.send(Command::SetBanks(vec![a, b]));
    let mut s = Setlist::new("Gig");
    s.entries = vec![
        entry("A", 0),
        entry("Gone", 0),
        entry("B", 0),
        entry("A", 5),
        entry("A", 1),
    ];
    rig.send(Command::SetSetlists(vec![s]));
    rig.tick(10);
    rig
}

fn act(rig: &mut Rig, a: ControlAction) {
    rig.send(Command::Control(a));
    rig.tick(10);
    rig.tick(10);
}

#[test]
fn next_and_previous_skip_unusable_and_stop_at_the_ends() {
    let mut rig = rig();
    act(&mut rig, ControlAction::SetlistPrevious);
    assert_eq!(rig.snap().setlist_entry, None);
    let mut seen = Vec::new();
    for _ in 0..4 {
        act(&mut rig, ControlAction::SetlistNext);
        seen.push(rig.snap().setlist_entry);
    }
    assert_eq!(seen, [Some(0), Some(2), Some(4), Some(4)]);
    act(&mut rig, ControlAction::SetlistPrevious);
    assert_eq!(rig.snap().setlist_entry, Some(2));
    act(&mut rig, ControlAction::SetlistPrevious);
    act(&mut rig, ControlAction::SetlistPrevious);
    assert_eq!(rig.snap().setlist_entry, Some(0));
}

#[test]
fn select_goes_to_an_entry_and_recalls_it() {
    let mut rig = rig();
    act(&mut rig, ControlAction::SetlistSelect(2));
    let snap = rig.snap();
    assert_eq!(snap.setlist_entry, Some(2));
    assert_eq!(snap.bank, 1);
    assert_eq!(snap.recalled, Some(("B".to_owned(), 0)));
    assert_eq!(rig.h.telemetry.tempo(), 11_000);
}

#[test]
fn select_of_an_unusable_entry_does_nothing() {
    let mut rig = rig();
    act(&mut rig, ControlAction::SetlistSelect(4));
    act(&mut rig, ControlAction::SetlistSelect(3));
    act(&mut rig, ControlAction::SetlistSelect(9));
    let snap = rig.snap();
    assert_eq!(snap.setlist_entry, Some(4));
    assert_eq!(snap.recalled, Some(("A".to_owned(), 1)));
}

#[test]
fn add_edit_select_setlists() {
    let mut rig = rig();
    act(&mut rig, ControlAction::SetlistSelect(4));
    let before = rig.snap().setlists_revision;
    rig.send(Command::AddSetlist);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.setlists.len(), 2);
    assert_eq!(snap.setlists[1].name, "Setlist 1");
    assert_eq!(snap.setlist, 1);
    assert_eq!(snap.setlist_entry, None);
    assert_eq!(snap.config.setlists.active, "Setlist 1");
    assert_eq!(snap.setlists_revision, before + 1);
    rig.send(Command::SelectSetlist(0));
    rig.tick(10);
    act(&mut rig, ControlAction::SetlistSelect(4));
    let mut edited = rig.snap().setlists[0].clone();
    edited.entries.truncate(2);
    edited.name = "Gig two".to_owned();
    rig.send(Command::EditSetlist(edited));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.setlists[0].name, "Gig two");
    assert_eq!(snap.setlists[0].file, "Gig.json");
    assert_eq!(snap.setlists[0].revision, 1);
    assert_eq!(snap.setlists[0].entries.len(), 2);
    assert_eq!(snap.setlist_entry, Some(1));
    assert_eq!(snap.config.setlists.active, "Gig two");
}

#[test]
fn set_setlists_picks_the_active_by_name() {
    let mut cfg = Config::default();
    cfg.setlists.active = "Two".to_owned();
    let mut rig = Rig::new(cfg);
    rig.send(Command::SetSetlists(vec![
        Setlist::new("One"),
        Setlist::new("Two"),
    ]));
    rig.tick(10);
    assert_eq!(rig.snap().setlist, 1);
    let mut cfg = Config::default();
    cfg.setlists.active = "Gone".to_owned();
    let mut rig = Rig::new(cfg);
    rig.send(Command::SetSetlists(vec![
        Setlist::new("One"),
        Setlist::new("Two"),
    ]));
    rig.tick(10);
    assert_eq!(rig.snap().setlist, 0);
    assert_eq!(rig.snap().setlists_revision, 0);
}

#[test]
fn stage_mode_action_toggles_the_setting() {
    let mut rig = Rig::new(Config::default());
    let before = rig.snap().config_revision;
    act(&mut rig, ControlAction::StageMode);
    assert!(rig.snap().config.ui.stage_mode);
    assert!(rig.snap().config_revision > before);
    act(&mut rig, ControlAction::StageMode);
    assert!(!rig.snap().config.ui.stage_mode);
}
