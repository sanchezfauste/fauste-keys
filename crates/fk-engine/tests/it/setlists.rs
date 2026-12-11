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
        ..SetlistEntry::default()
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
fn add_and_select_setlists() {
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
    assert_eq!(rig.snap().config.setlists.active, "Gig");
}

fn file() -> String {
    "Gig.json".to_owned()
}

#[test]
fn edits_go_to_their_file_not_the_active_setlist() {
    let mut rig = rig();
    rig.send(Command::AddSetlist);
    rig.send(Command::SetSetlistNote {
        file: file(),
        index: 0,
        note: "Opener".to_owned(),
    });
    rig.send(Command::RenameSetlist {
        file: file(),
        name: "Friday".to_owned(),
    });
    rig.tick(10);
    let snap = rig.snap();
    let gig = snap.setlists.iter().find(|l| l.file == "Gig.json").unwrap();
    assert_eq!(gig.name, "Friday");
    assert_eq!(gig.entries[0].note, "Opener");
    assert_eq!(gig.revision, 2);
    let new = snap.setlists.iter().find(|l| l.file != "Gig.json").unwrap();
    assert!(new.entries.is_empty());
    assert_eq!(new.name, "Setlist 1");
    assert_eq!(snap.config.setlists.active, "Setlist 1");
}

#[test]
fn removing_and_moving_keep_the_current_song() {
    let mut rig = rig();
    act(&mut rig, ControlAction::SetlistSelect(4));
    rig.send(Command::RemoveSetlistEntry {
        file: file(),
        index: 1,
    });
    rig.tick(10);
    assert_eq!(rig.snap().setlist_entry, Some(3));
    rig.send(Command::MoveSetlistEntry {
        file: file(),
        from: 3,
        to: 2,
    });
    rig.tick(10);
    assert_eq!(rig.snap().setlist_entry, Some(2));
    rig.send(Command::MoveSetlistEntry {
        file: file(),
        from: 1,
        to: 2,
    });
    rig.tick(10);
    assert_eq!(rig.snap().setlist_entry, Some(1));
    rig.send(Command::RemoveSetlistEntry {
        file: file(),
        index: 1,
    });
    rig.tick(10);
    assert_eq!(rig.snap().setlist_entry, None);
    rig.send(Command::AddSetlistEntry {
        file: file(),
        entry: entry("B", 0),
    });
    rig.tick(10);
    assert_eq!(rig.snap().setlists[0].entries.len(), 4);
}

#[test]
fn renaming_to_a_taken_name_gets_a_name_of_its_own() {
    let mut rig = rig();
    rig.send(Command::AddSetlist);
    rig.send(Command::RenameSetlist {
        file: "Setlist 1.json".to_owned(),
        name: "gig".to_owned(),
    });
    rig.send(Command::RenameSetlist {
        file: file(),
        name: "  ".to_owned(),
    });
    rig.tick(10);
    let snap = rig.snap();
    let names: Vec<&str> = snap.setlists.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Gig", "gig (2)"]);
    assert_eq!(snap.config.setlists.active, "gig (2)");
}

#[test]
fn settings_keep_the_active_setlist() {
    let mut rig = rig();
    rig.send(Command::AddSetlist);
    rig.tick(10);
    let mut cfg = Config::default();
    cfg.setlists.active = "Gig".to_owned();
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    assert_eq!(rig.snap().config.setlists.active, "Setlist 1");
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

mod songs {
    use fk_engine::SongState;
    use fk_engine::conductor::Command;
    use fk_engine::snapshot::Front;
    use fk_model::control::ControlAction;
    use fk_model::setlist::{Setlist, SetlistEntry};

    use super::{act, entry, rig};
    use crate::conductor::Rig;
    use crate::support::{off, on, song_bytes};

    fn song_entry(path: &std::path::Path) -> SetlistEntry {
        SetlistEntry {
            song: Some(path.to_string_lossy().into_owned()),
            ..SetlistEntry::default()
        }
    }

    /// Entries: registration A/0, a song, a song whose file is gone,
    /// registration B/0.
    fn with_songs() -> (Rig, std::path::PathBuf) {
        let mut rig = rig();
        let song = rig.file(
            "Ballad.mid",
            &song_bytes(&[(0, on(0, 60)), (96_000, off(0, 60))]),
        );
        let gone = song.with_file_name("Gone.mid");
        let mut s = Setlist::new("Gig");
        s.entries = vec![
            entry("A", 0),
            song_entry(&song),
            song_entry(&gone),
            entry("B", 0),
        ];
        rig.send(Command::SetSetlists(vec![s]));
        rig.tick(10);
        (rig, song)
    }

    #[test]
    fn a_song_entry_loads_the_song() {
        let (mut rig, _) = with_songs();
        act(&mut rig, ControlAction::SetlistNext);
        act(&mut rig, ControlAction::SetlistNext);
        rig.tick(10);
        let snap = rig.snap();
        assert_eq!(snap.setlist_entry, Some(1));
        assert_eq!(snap.song.as_ref().map(|s| s.name.as_str()), Some("Ballad"));
        assert_eq!(snap.front, Front::Song);
        assert_eq!(
            SongState::from_u32(rig.h.telemetry.song_state()),
            SongState::Stopped
        );
    }

    #[test]
    fn a_missing_song_entry_is_skipped() {
        let (mut rig, _) = with_songs();
        act(&mut rig, ControlAction::SetlistSelect(1));
        act(&mut rig, ControlAction::SetlistNext);
        assert_eq!(rig.snap().setlist_entry, Some(3));
        act(&mut rig, ControlAction::SetlistSelect(2));
        assert_eq!(rig.snap().setlist_entry, Some(3));
    }
}

#[test]
fn an_entry_keeps_its_text() {
    let mut rig = rig();
    rig.send(Command::SetSetlistText {
        file: file(),
        index: 0,
        text: "Verse: C G\nChorus: F".to_owned(),
    });
    rig.tick(10);
    let snap = rig.snap();
    let gig = snap.setlists.iter().find(|l| l.file == "Gig.json").unwrap();
    assert_eq!(gig.entries[0].text, "Verse: C G\nChorus: F");
    assert_eq!(gig.revision, 1);
}
