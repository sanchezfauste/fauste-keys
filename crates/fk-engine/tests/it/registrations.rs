use fk_engine::conductor::Command;
use fk_model::config::{Config, ReverbType};
use fk_model::control::{ControlAction, SoundChoice};
use fk_model::registration::{Bank, FreezeGroup};
use fk_model::section::Variation;
use fk_model::transport::Request;
use fk_model::zones::{KeyboardPart, ZoneSettings};

use crate::conductor::{Rig, running, two_mains_file};
use crate::support::style_file;

fn act(rig: &mut Rig, a: ControlAction) {
    rig.send(Command::Control(a));
    rig.tick(10);
    rig.tick(10);
}

fn choice(program: u8) -> SoundChoice {
    SoundChoice {
        source: "gm.sf2".to_owned(),
        bank: 0,
        program,
    }
}

/// A rig with style R loaded and one empty bank.
fn rig_with(cfg: Config) -> (Rig, std::path::PathBuf) {
    let mut rig = Rig::new(cfg);
    let r = rig.file("R.sty", &two_mains_file());
    rig.send(Command::SetBanks(Vec::new()));
    rig.send(Command::OpenStyle(r.clone()));
    rig.tick(10);
    rig.tick(10);
    (rig, r)
}

/// Sets tempo 140, Main B, transpose +2, Right 1 an octave up, Right 2 at
/// volume 50, Right 1 on program 5, split 60, Plate reverb.
fn set_up(rig: &mut Rig) {
    rig.send(Command::Transport(Request::SetTempo(14_000)));
    rig.send(Command::Transport(Request::Variation(Variation::B)));
    rig.send(Command::Transport(Request::Transpose(2)));
    rig.send(Command::SetOctave {
        part: KeyboardPart::Right1,
        octave: 1,
    });
    rig.send(Command::SetPartVolume {
        part: KeyboardPart::Right2,
        value: 50,
    });
    rig.send(Command::SetKeyboardSound {
        part: KeyboardPart::Right1,
        sound: choice(5),
    });
    rig.send(Command::SetZones(ZoneSettings::new(60)));
    let mut cfg = (*rig.snap().config).clone();
    cfg.sound.reverb_type = ReverbType::Plate;
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    rig.tick(10);
}

/// Undoes `set_up` in every respect.
fn change_all(rig: &mut Rig) {
    rig.send(Command::Transport(Request::SetTempo(9_000)));
    rig.send(Command::Transport(Request::Variation(Variation::A)));
    rig.send(Command::Transport(Request::Transpose(-5)));
    rig.send(Command::SetOctave {
        part: KeyboardPart::Right1,
        octave: -1,
    });
    rig.send(Command::SetPartVolume {
        part: KeyboardPart::Right2,
        value: 90,
    });
    rig.send(Command::SetKeyboardSound {
        part: KeyboardPart::Right1,
        sound: choice(40),
    });
    rig.send(Command::SetZones(ZoneSettings::new(48)));
    let mut cfg = (*rig.snap().config).clone();
    cfg.sound.reverb_type = ReverbType::Room;
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    rig.tick(10);
}

fn store(rig: &mut Rig, slot: usize, name: &str) {
    rig.send(Command::StoreRegistration {
        slot,
        name: name.to_owned(),
    });
    rig.tick(10);
}

#[test]
fn store_then_recall_restores_state() {
    let (mut rig, _) = rig_with(Config::default());
    set_up(&mut rig);
    let before = rig.snap().banks_revision;
    store(&mut rig, 0, "Ballad");
    let snap = rig.snap();
    assert_eq!(snap.banks_revision, before + 1);
    assert_eq!(
        snap.banks[0].slots[0].as_ref().map(|r| r.name.as_str()),
        Some("Ballad")
    );
    change_all(&mut rig);
    act(&mut rig, ControlAction::Registration(0));
    let snap = rig.snap();
    assert_eq!(rig.h.telemetry.tempo(), 14_000);
    assert_eq!(snap.transport.variation, Variation::B.index());
    assert_eq!(snap.transport.transpose, 2);
    assert_eq!(snap.octaves[0], 1);
    assert_eq!(snap.part_volumes[1], 50);
    assert_eq!(snap.config.sound.keyboard[0], Some(choice(5)));
    assert_eq!(snap.zones.split_point, 60);
    assert_eq!(snap.config.sound.reverb_type, ReverbType::Plate);
}

#[test]
fn recall_loads_the_stored_style_at_its_tempo() {
    let (mut rig, r) = rig_with(Config::default());
    set_up(&mut rig);
    store(&mut rig, 1, "R");
    let a = rig.file("A.sty", &style_file());
    rig.send(Command::OpenStyle(a));
    rig.tick(10);
    rig.tick(10);
    act(&mut rig, ControlAction::Registration(1));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(r));
    assert_eq!(rig.h.telemetry.tempo(), 14_000);
    assert_eq!(snap.transport.variation, Variation::B.index());
}

#[test]
fn frozen_groups_are_not_recalled() {
    let mut cfg = Config::default();
    cfg.registration.freeze = vec![FreezeGroup::Style, FreezeGroup::Transpose];
    let (mut rig, _) = rig_with(cfg);
    set_up(&mut rig);
    store(&mut rig, 0, "x");
    change_all(&mut rig);
    act(&mut rig, ControlAction::Registration(0));
    let snap = rig.snap();
    assert_eq!(rig.h.telemetry.tempo(), 9_000);
    assert_eq!(snap.transport.variation, Variation::A.index());
    assert_eq!(snap.transport.transpose, -3);
    // Not frozen: recalled.
    assert_eq!(snap.octaves[0], 1);
    assert_eq!(snap.zones.split_point, 60);
    assert_eq!(snap.config.sound.reverb_type, ReverbType::Plate);
}

#[test]
fn recall_while_running_keeps_running() {
    let (mut rig, _) = rig_with(Config::default());
    let a = rig.file("A.sty", &style_file());
    rig.send(Command::OpenStyle(a.clone()));
    rig.tick(10);
    rig.tick(10);
    store(&mut rig, 0, "A");
    let r = rig.file("R2.sty", &two_mains_file());
    rig.send(Command::OpenStyle(r));
    rig.tick(10);
    rig.tick(10);
    act(&mut rig, ControlAction::StartStop);
    assert!(running(&rig));
    act(&mut rig, ControlAction::Registration(0));
    for _ in 0..10 {
        rig.tick(50);
    }
    assert!(running(&rig));
    assert_eq!(rig.snap().style.as_ref().map(|s| s.path.clone()), Some(a));
}

#[test]
fn recall_of_a_missing_style_applies_the_rest() {
    let (mut rig, r) = rig_with(Config::default());
    let gone = rig.file("Gone.sty", &style_file());
    rig.send(Command::OpenStyle(gone.clone()));
    rig.tick(10);
    rig.tick(10);
    set_up(&mut rig);
    store(&mut rig, 0, "gone");
    rig.send(Command::OpenStyle(r.clone()));
    rig.tick(10);
    rig.tick(10);
    change_all(&mut rig);
    std::fs::remove_file(&gone).unwrap();
    act(&mut rig, ControlAction::Registration(0));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(r));
    assert_eq!(snap.octaves[0], 1);
    assert_eq!(snap.zones.split_point, 60);
    assert!(!snap.messages.is_empty());
}

#[test]
fn memory_then_action_stores_with_the_style_name() {
    let (mut rig, _) = rig_with(Config::default());
    act(&mut rig, ControlAction::StoreMode);
    assert!(rig.snap().memory);
    act(&mut rig, ControlAction::Registration(3));
    let snap = rig.snap();
    assert!(!snap.memory);
    assert_eq!(
        snap.banks[0]
            .slots
            .get(3)
            .and_then(|s| s.as_ref())
            .map(|r| r.name.as_str()),
        Some("R")
    );
}

#[test]
fn banks_wrap_and_add() {
    let mut rig = Rig::new(Config::default());
    rig.send(Command::SetBanks(vec![Bank::new("A"), Bank::new("B")]));
    rig.tick(10);
    assert_eq!(rig.snap().bank, 0);
    act(&mut rig, ControlAction::PreviousBank);
    assert_eq!(rig.snap().bank, 1);
    act(&mut rig, ControlAction::NextBank);
    assert_eq!(rig.snap().bank, 0);
    let before = rig.snap().banks_revision;
    rig.send(Command::AddBank);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.banks.len(), 3);
    assert_eq!(snap.banks[2].name, "Bank 1");
    assert_eq!(snap.bank, 2);
    assert_eq!(snap.banks_revision, before + 1);
}

#[test]
fn empty_set_banks_gives_one_bank() {
    let mut rig = Rig::new(Config::default());
    rig.send(Command::SetBanks(Vec::new()));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.banks.len(), 1);
    assert_eq!(snap.banks[0].name, "Bank 1");
    assert_eq!(snap.banks_revision, 0);
}

#[test]
fn slot_beyond_slots_per_bank_is_ignored() {
    let mut cfg = Config::default();
    cfg.registration.slots_per_bank = 4;
    let (mut rig, _) = rig_with(cfg);
    store(&mut rig, 4, "x");
    assert!(rig.snap().banks[0].slots.len() <= 4);
    assert_eq!(rig.snap().banks_revision, 0);
}

fn store_with(rig: &mut Rig, slot: usize, transpose_to: i8, mute3: bool) {
    let t = rig.snap().transport;
    rig.send(Command::Transport(Request::Transpose(
        transpose_to - t.transpose,
    )));
    if ((t.mutes >> 3) & 1 == 1) != mute3 {
        rig.send(Command::Transport(Request::ToggleMute(3)));
    }
    rig.tick(10);
    rig.tick(10);
    store(rig, slot, "s");
}

#[test]
fn two_recalls_in_one_round_end_on_the_second() {
    let (mut rig, _) = rig_with(Config::default());
    store_with(&mut rig, 0, 2, true);
    store_with(&mut rig, 1, 5, false);
    store_with(&mut rig, 2, 0, false);
    act(&mut rig, ControlAction::Registration(2));
    rig.send(Command::Control(ControlAction::Registration(0)));
    rig.send(Command::Control(ControlAction::Registration(1)));
    rig.tick(10);
    rig.tick(10);
    let t = rig.snap().transport;
    assert_eq!((t.transpose, t.mutes), (5, 0));
}

#[test]
fn the_last_recall_wins_over_a_pending_load() {
    let (mut rig, r) = rig_with(Config::default());
    let x = rig.file("X.sty", &style_file());
    rig.send(Command::OpenStyle(x));
    rig.tick(10);
    rig.tick(10);
    rig.send(Command::Transport(Request::SetTempo(9_000)));
    rig.tick(10);
    store(&mut rig, 0, "X");
    rig.send(Command::OpenStyle(r.clone()));
    rig.tick(10);
    rig.tick(10);
    rig.send(Command::Transport(Request::SetTempo(14_000)));
    rig.tick(10);
    store(&mut rig, 1, "R");
    rig.send(Command::Control(ControlAction::Registration(0)));
    rig.send(Command::Control(ControlAction::Registration(1)));
    for _ in 0..4 {
        rig.tick(10);
    }
    assert_eq!(rig.snap().style.as_ref().map(|s| s.path.clone()), Some(r));
    assert_eq!(rig.h.telemetry.tempo(), 14_000);
}

#[test]
fn recall_with_the_style_frozen_ends_a_preview_restoring() {
    let mut cfg = Config::default();
    cfg.registration.freeze = vec![FreezeGroup::Style];
    let (mut rig, r) = rig_with(cfg);
    store(&mut rig, 0, "x");
    let a = rig.file("A.sty", &style_file());
    rig.send(Command::Preview(Some(a)));
    rig.tick(10);
    rig.tick(10);
    act(&mut rig, ControlAction::Registration(0));
    rig.tick(10);
    assert_eq!(rig.snap().style.as_ref().map(|s| s.path.clone()), Some(r));
    assert_eq!(rig.snap().preview, None);
}

#[test]
fn memory_can_be_set_off_absolutely() {
    let (mut rig, _) = rig_with(Config::default());
    rig.send(Command::SetStoreMode(false));
    rig.tick(10);
    assert!(!rig.snap().memory);
    act(&mut rig, ControlAction::StoreMode);
    rig.send(Command::SetStoreMode(false));
    rig.tick(10);
    assert!(!rig.snap().memory);
}

#[test]
fn an_added_bank_avoids_file_names_in_use() {
    let mut rig = Rig::new(Config::default());
    rig.send(Command::SetBanks(vec![Bank::new("bank 1")]));
    rig.send(Command::AddBank);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.banks[1].name, "Bank 2");
    assert_eq!(snap.banks[1].file, "Bank 2.json");
}

#[test]
fn a_store_marks_only_its_bank_changed() {
    let mut rig = Rig::new(Config::default());
    rig.send(Command::SetBanks(vec![Bank::new("A"), Bank::new("B")]));
    rig.tick(10);
    store(&mut rig, 0, "x");
    let snap = rig.snap();
    assert_eq!((snap.banks[0].revision, snap.banks[1].revision), (1, 0));
}
