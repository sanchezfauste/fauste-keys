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
    rig.send(Command::SetMixes(fk_model::mixer::MixMemory::default()));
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
        chord_loop: false,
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

mod songs {
    use fk_engine::conductor::Command;
    use fk_engine::snapshot::Front;
    use fk_engine::{SongRequest, SongState};
    use fk_model::config::Config;
    use fk_model::control::ControlAction;
    use fk_model::registration::FreezeGroup;

    use super::{act, rig_with, store};
    use crate::conductor::{Rig, running};
    use crate::support::{off, on, song_bytes};

    fn song_file(rig: &Rig, name: &str) -> std::path::PathBuf {
        rig.file(
            name,
            &song_bytes(&[
                (0, on(0, 60)),
                (0, on(9, 36)),
                (100, off(9, 36)),
                (96_000, off(0, 60)),
            ]),
        )
    }

    fn open(rig: &mut Rig, p: &std::path::Path) {
        rig.send(Command::OpenSong(p.to_path_buf()));
        rig.tick(10);
        rig.tick(10);
    }

    fn state(rig: &Rig) -> SongState {
        SongState::from_u32(rig.h.telemetry.song_state())
    }

    fn song_name(rig: &Rig) -> Option<String> {
        rig.snap().song.as_ref().map(|s| s.name.clone())
    }

    /// Song A in front at ratio 120 with channel 10 muted, stored in slot 0.
    fn store_song_a(rig: &mut Rig) -> std::path::PathBuf {
        let a = song_file(rig, "A.mid");
        open(rig, &a);
        rig.send(Command::Song(SongRequest::SetTempoRatio(120)));
        rig.send(Command::Song(SongRequest::SetMute(9, true)));
        rig.tick(10);
        store(rig, 0, "With song");
        a
    }

    #[test]
    fn store_keeps_the_song_in_front() {
        let (mut rig, _) = rig_with(Config::default());
        let a = store_song_a(&mut rig);
        let snap = rig.snap();
        let reg = snap.banks[0].slots[0].as_ref().unwrap();
        assert_eq!(reg.song.as_deref(), a.to_str());
        assert_eq!(reg.song_tempo_ratio, 120);
        assert_eq!(reg.song_mutes, 1 << 9);
        rig.send(Command::ShowStyle);
        rig.tick(10);
        store(&mut rig, 1, "Style only");
        let snap = rig.snap();
        assert_eq!(snap.banks[0].slots[1].as_ref().unwrap().song, None);
    }

    #[test]
    fn recall_with_a_song_loads_it_cued() {
        let (mut rig, _) = rig_with(Config::default());
        store_song_a(&mut rig);
        let b = song_file(&rig, "B.mid");
        open(&mut rig, &b);
        rig.send(Command::Song(SongRequest::PlayPause));
        rig.tick(10);
        assert_eq!(state(&rig), SongState::Playing);
        act(&mut rig, ControlAction::Registration(0));
        rig.tick(10);
        rig.tick(10);
        assert_eq!(song_name(&rig).as_deref(), Some("A"));
        assert_eq!(state(&rig), SongState::Stopped);
        let snap = rig.snap();
        assert_eq!(snap.front, Front::Song);
        assert_eq!(snap.song_ratio, 120);
        assert_eq!(snap.song_mutes, 1 << 9);
        assert_eq!(rig.h.telemetry.song_tempo(), 14_400);
    }

    #[test]
    fn recalling_a_song_leaves_the_style_playing() {
        let (mut rig, _) = rig_with(Config::default());
        store_song_a(&mut rig);
        rig.send(Command::ShowStyle);
        act(&mut rig, ControlAction::StartStop);
        assert!(running(&rig));
        act(&mut rig, ControlAction::Registration(0));
        rig.tick(10);
        assert!(running(&rig), "the style plays until the song starts");
        assert_eq!(song_name(&rig).as_deref(), Some("A"));
        assert_eq!(state(&rig), SongState::Stopped);
    }

    #[test]
    fn recall_without_a_song_brings_the_style_front() {
        let (mut rig, _) = rig_with(Config::default());
        let a = store_song_a(&mut rig);
        rig.send(Command::ShowStyle);
        rig.tick(10);
        store(&mut rig, 1, "Style only");
        open(&mut rig, &a);
        assert_eq!(rig.snap().front, Front::Song);
        act(&mut rig, ControlAction::Registration(1));
        assert_eq!(rig.snap().front, Front::Style);
        assert_eq!(
            song_name(&rig).as_deref(),
            Some("A"),
            "the song stays loaded"
        );
    }

    #[test]
    fn freeze_style_keeps_the_song() {
        let mut cfg = Config::default();
        cfg.registration.freeze = vec![FreezeGroup::Style];
        let (mut rig, _) = rig_with(cfg);
        store_song_a(&mut rig);
        let b = song_file(&rig, "B.mid");
        open(&mut rig, &b);
        act(&mut rig, ControlAction::Registration(0));
        rig.tick(10);
        assert_eq!(song_name(&rig).as_deref(), Some("B"));
    }

    #[test]
    fn a_later_recall_without_a_song_cancels_the_pending_song() {
        let (mut rig, _) = rig_with(Config::default());
        store_song_a(&mut rig);
        rig.send(Command::ShowStyle);
        rig.tick(10);
        store(&mut rig, 1, "Style only");
        let b = song_file(&rig, "B.mid");
        open(&mut rig, &b);
        rig.send(Command::Control(ControlAction::Registration(0)));
        rig.send(Command::Control(ControlAction::Registration(1)));
        for _ in 0..4 {
            rig.tick(10);
        }
        assert_eq!(song_name(&rig).as_deref(), Some("B"));
        assert_eq!(rig.snap().front, Front::Style);
    }

    #[test]
    fn recalling_the_same_song_twice_keeps_its_settings() {
        let (mut rig, _) = rig_with(Config::default());
        store_song_a(&mut rig);
        let b = song_file(&rig, "B.mid");
        open(&mut rig, &b);
        rig.send(Command::Control(ControlAction::Registration(0)));
        rig.send(Command::Control(ControlAction::Registration(0)));
        for _ in 0..4 {
            rig.tick(10);
        }
        assert_eq!(song_name(&rig).as_deref(), Some("A"));
        assert_eq!(rig.snap().song_ratio, 120);
        assert_eq!(rig.snap().song_mutes, 1 << 9);
    }
}

mod inserts {
    use super::*;
    use fk_model::insert::{InsertKind, InsertSettings};

    fn set_insert(rig: &mut Rig, part: KeyboardPart, kind: InsertKind) {
        rig.send(Command::SetInsert {
            part,
            settings: InsertSettings::for_kind(kind),
        });
        rig.tick(10);
    }

    #[test]
    fn set_insert_reaches_the_config() {
        let (mut rig, _) = rig_with(Config::default());
        let before = rig.snap().config_revision;
        set_insert(&mut rig, KeyboardPart::Right2, InsertKind::Phaser);
        let snap = rig.snap();
        assert_eq!(snap.config.sound.inserts[1].kind, InsertKind::Phaser);
        assert!(snap.config_revision > before);
    }

    #[test]
    fn rotary_speed_toggles() {
        let (mut rig, _) = rig_with(Config::default());
        assert!(!rig.snap().rotary_fast);
        act(&mut rig, ControlAction::RotarySpeed);
        assert!(rig.snap().rotary_fast);
        act(&mut rig, ControlAction::RotarySpeed);
        assert!(!rig.snap().rotary_fast);
    }

    #[test]
    fn registrations_keep_the_inserts() {
        let (mut rig, _) = rig_with(Config::default());
        set_insert(&mut rig, KeyboardPart::Right1, InsertKind::Delay);
        store(&mut rig, 0, "Echo");
        assert_eq!(
            rig.snap().banks[0].slots[0].as_ref().unwrap().parts[0]
                .insert
                .kind,
            InsertKind::Delay
        );
        set_insert(&mut rig, KeyboardPart::Right1, InsertKind::Amp);
        act(&mut rig, ControlAction::Registration(0));
        assert_eq!(rig.snap().config.sound.inserts[0].kind, InsertKind::Delay);

        // With Sounds frozen the insert stays as it is.
        set_insert(&mut rig, KeyboardPart::Right1, InsertKind::Amp);
        let mut cfg = (*rig.snap().config).clone();
        cfg.registration.freeze = vec![FreezeGroup::Sounds];
        rig.send(Command::SetConfig(Box::new(cfg)));
        rig.tick(10);
        act(&mut rig, ControlAction::Registration(0));
        assert_eq!(rig.snap().config.sound.inserts[0].kind, InsertKind::Amp);
    }

    #[test]
    fn previews_do_not_save_until_the_gesture_ends() {
        let (mut rig, _) = rig_with(Config::default());
        set_insert(&mut rig, KeyboardPart::Right1, InsertKind::Delay);
        let before = rig.snap().config_revision;
        let mut s = InsertSettings::for_kind(InsertKind::Delay);
        for mix in [0.4, 0.5, 0.6] {
            s.mix = mix;
            rig.send(Command::PreviewInsert {
                part: KeyboardPart::Right1,
                settings: s,
            });
            rig.tick(10);
        }
        let snap = rig.snap();
        assert_eq!(
            snap.config.sound.inserts[0].mix, 0.6,
            "the preview is shown"
        );
        assert_eq!(snap.config_revision, before, "and not saved");
        rig.send(Command::SetInsert {
            part: KeyboardPart::Right1,
            settings: s,
        });
        rig.tick(10);
        assert_eq!(rig.snap().config_revision, before + 1);
    }

    #[test]
    fn a_stale_set_config_keeps_the_inserts() {
        let (mut rig, _) = rig_with(Config::default());
        let stale = (*rig.snap().config).clone();
        set_insert(&mut rig, KeyboardPart::Right1, InsertKind::Delay);
        rig.send(Command::SetConfig(Box::new(stale)));
        rig.tick(10);
        assert_eq!(rig.snap().config.sound.inserts[0].kind, InsertKind::Delay);
    }
}

#[test]
fn auto_fill_toggles_the_fill_on_change_setting() {
    let (mut rig, _) = rig_with(Config::default());
    assert!(!rig.snap().config.arranger.fill_on_change);
    act(&mut rig, ControlAction::AutoFill);
    assert!(rig.snap().config.arranger.fill_on_change);
    act(&mut rig, ControlAction::AutoFill);
    assert!(!rig.snap().config.arranger.fill_on_change);
}

#[test]
fn harmony_toggles_and_is_kept_in_registrations() {
    use fk_model::harmony::HarmonyType;
    let (mut rig, _) = rig_with(Config::default());
    act(&mut rig, ControlAction::Harmony);
    assert!(rig.snap().config.arranger.harmony.enabled);
    let mut cfg = (*rig.snap().config).clone();
    cfg.arranger.harmony.kind = HarmonyType::Block;
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    store(&mut rig, 0, "Harmony");
    act(&mut rig, ControlAction::Harmony);
    let mut cfg = (*rig.snap().config).clone();
    cfg.arranger.harmony.kind = HarmonyType::Echo;
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    assert!(!rig.snap().config.arranger.harmony.enabled);
    act(&mut rig, ControlAction::Registration(0));
    let h = rig.snap().config.arranger.harmony.clone();
    assert!(h.enabled);
    assert_eq!(h.kind, HarmonyType::Block);
}

#[test]
fn registrations_keep_the_pad_files() {
    let (mut rig, _) = rig_with(Config::default());
    let mut cfg = (*rig.snap().config).clone();
    cfg.pads.files[2] = Some("/pads/riff.mid".into());
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    store(&mut rig, 0, "Pads");
    let mut cfg = (*rig.snap().config).clone();
    cfg.pads.files[2] = Some("/pads/other.mid".into());
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    act(&mut rig, ControlAction::Registration(0));
    assert_eq!(
        rig.snap().config.pads.files[2].as_deref(),
        Some("/pads/riff.mid")
    );
}

#[test]
fn r59_r60_registrations_keep_the_organ_and_the_arpeggiator() {
    use fk_model::arpeggio::{ArpPattern, ArpSettings};
    use fk_model::organ::OrganSettings;
    let (mut rig, _) = rig_with(Config::default());
    let organ = OrganSettings {
        drawbars: [8, 8, 8, 8, 0, 0, 0, 0, 3],
        ..OrganSettings::default()
    };
    let arp = ArpSettings {
        on: true,
        pattern: ArpPattern::DownUp,
        ..ArpSettings::default()
    };
    rig.send(Command::SetOrgan {
        part: KeyboardPart::Right2,
        settings: Some(organ),
    });
    rig.send(Command::SetArp {
        part: KeyboardPart::Right1,
        settings: arp,
    });
    // Left has no arpeggiator.
    rig.send(Command::SetArp {
        part: KeyboardPart::Left,
        settings: arp,
    });
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(
        (snap.organs[1], snap.arps[0], snap.arps[3].on),
        (Some(organ), arp, false)
    );
    store(&mut rig, 0, "Organ");
    rig.send(Command::SetOrgan {
        part: KeyboardPart::Right2,
        settings: None,
    });
    rig.send(Command::SetArp {
        part: KeyboardPart::Right1,
        settings: ArpSettings::default(),
    });
    rig.tick(10);
    assert_eq!(rig.snap().organs[1], None);
    act(&mut rig, ControlAction::Registration(0));
    let snap = rig.snap();
    assert_eq!((snap.organs[1], snap.arps[0]), (Some(organ), arp));
}

#[test]
fn r59_a_drawbar_controller_moves_that_drawbar_on_every_organ_part() {
    use fk_model::control::ControlEvent;
    use fk_model::organ::OrganSettings;
    let (mut rig, _) = rig_with(Config::default());
    for part in [KeyboardPart::Right1, KeyboardPart::Left] {
        rig.send(Command::SetOrgan {
            part,
            settings: Some(OrganSettings::default()),
        });
    }
    rig.tick(10);
    for (value, level) in [(127, 8), (0, 0), (64, 4), (72, 5), (16, 1)] {
        assert!(
            rig.h
                .control
                .try_send(ControlEvent::Value(ControlAction::Drawbar(4), value))
                .is_ok()
        );
        rig.tick(10);
        let snap = rig.snap();
        assert_eq!(
            snap.organs[0].map(|o| o.drawbars[4]),
            Some(level),
            "{value}"
        );
        assert_eq!(snap.organs[3].map(|o| o.drawbars[4]), Some(level));
        assert_eq!(snap.organs[1], None);
    }
}

mod mix {
    use super::*;
    use fk_model::mixer::MixTarget;
    use fk_model::registration::Registration;

    fn set(rig: &mut Rig, p: u8, value: Option<u8>) {
        rig.send(Command::SetMixVolume {
            target: MixTarget::Style(p),
            value,
        });
        rig.tick(10);
    }

    /// Lets the faders rest past the save delay, when the memory is
    /// published.
    fn rest(rig: &mut Rig) {
        for _ in 0..12 {
            rig.tick(100);
        }
    }

    #[test]
    fn r71_a_registration_restores_the_mix() {
        let (mut rig, r) = rig_with(Config::default());
        set(&mut rig, 2, Some(40));
        store(&mut rig, 0, "Mix");
        rig.send(Command::ResetMix { song: false });
        rig.tick(10);
        assert_eq!(rig.snap().style_overrides[2], None);
        act(&mut rig, ControlAction::Registration(0));
        assert_eq!(rig.snap().style_overrides[2], Some(40));
        assert_eq!(rig.h.telemetry.style_volume(2), 40);
        rest(&mut rig);
        let snap = rig.snap();
        let e = snap
            .mixes
            .entries()
            .iter()
            .find(|e| e.path == r.to_string_lossy());
        assert_eq!(
            e.map(|e| e.volumes.get(2).copied().flatten()),
            Some(Some(40))
        );
    }

    #[test]
    fn r71_a_registration_brings_its_mix_with_its_style() {
        let (mut rig, _) = rig_with(Config::default());
        set(&mut rig, 2, Some(40));
        store(&mut rig, 0, "Mix");
        set(&mut rig, 2, Some(70));
        let other = rig.file("O.sty", &style_file());
        rig.send(Command::OpenStyle(other));
        rig.tick(10);
        rig.tick(10);
        act(&mut rig, ControlAction::Registration(0));
        rig.tick(10);
        assert_eq!(rig.snap().style_overrides[2], Some(40));
    }

    #[test]
    fn an_old_registration_keeps_the_remembered_mix() {
        let (mut rig, r) = rig_with(Config::default());
        let mut bank = Bank::new("Old");
        bank.slots = vec![Some(Registration {
            name: "Old".into(),
            style: Some(r.to_string_lossy().into_owned()),
            ..Registration::default()
        })];
        rig.send(Command::SetBanks(vec![bank]));
        rig.tick(10);
        set(&mut rig, 2, Some(40));
        act(&mut rig, ControlAction::Registration(0));
        assert_eq!(rig.snap().style_overrides[2], Some(40));
    }

    #[test]
    fn a_registration_stored_without_a_style_leaves_the_mix() {
        let mut rig = Rig::new(Config::default());
        rig.send(Command::SetBanks(Vec::new()));
        rig.send(Command::SetMixes(fk_model::mixer::MixMemory::default()));
        rig.tick(10);
        store(&mut rig, 0, "Piano");
        let r = rig.file("R.sty", &two_mains_file());
        rig.send(Command::OpenStyle(r.clone()));
        rig.tick(10);
        rig.tick(10);
        set(&mut rig, 2, Some(60));
        act(&mut rig, ControlAction::Registration(0));
        assert_eq!(rig.snap().style_overrides[2], Some(60));
        rest(&mut rig);
        let snap = rig.snap();
        assert!(
            snap.mixes
                .entries()
                .iter()
                .any(|e| e.path == r.to_string_lossy())
        );
    }

    #[test]
    fn r71_a_frozen_style_group_leaves_the_mix() {
        let mut cfg = Config::default();
        cfg.registration.freeze = vec![FreezeGroup::Style];
        let (mut rig, _) = rig_with(cfg);
        store(&mut rig, 0, "Plain");
        set(&mut rig, 2, Some(40));
        act(&mut rig, ControlAction::Registration(0));
        assert_eq!(rig.snap().style_overrides[2], Some(40));
    }
}
