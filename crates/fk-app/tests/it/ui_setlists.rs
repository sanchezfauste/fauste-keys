#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use egui_kittest::kittest::Queryable;
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;
use fk_model::registration::{Bank, Registration};
use fk_model::setlist::{Setlist, SetlistEntry};

use crate::fake::{FakeController, harness};

fn entry(bank: &str, slot: u8, note: &str) -> SetlistEntry {
    SetlistEntry {
        bank: bank.to_owned(),
        slot,
        note: note.to_owned(),
        ..SetlistEntry::default()
    }
}

/// Bank Gig (slots 0 "Ballad", 1 "Rock"); setlist Friday: Gig 1 "Opener",
/// Gig 2, a missing bank; at the first entry.
pub fn with_setlist(fake: &FakeController) {
    let mut b = Bank::new("Gig");
    let reg = |n: &str| {
        Some(Registration {
            name: n.to_owned(),
            ..Registration::default()
        })
    };
    b.slots = vec![reg("Ballad"), reg("Rock")];
    let mut s = Setlist::new("Friday");
    s.entries = vec![
        entry("Gig", 0, "Opener"),
        entry("Gig", 1, ""),
        entry("Gone", 0, ""),
    ];
    fake.set(|snap| {
        snap.banks = Arc::new(vec![b]);
        snap.setlists = Arc::new(vec![s]);
        snap.setlist_entry = Some(0);
        snap.recalled = Some(("Gig".to_owned(), 1));
    });
}

/// The setlist edits sent, in order.
fn edits(fake: &FakeController) -> Vec<Command> {
    fake.commands()
        .into_iter()
        .filter(|c| {
            matches!(
                c,
                Command::RenameSetlist { .. }
                    | Command::SetSetlistNote { .. }
                    | Command::MoveSetlistEntry { .. }
                    | Command::RemoveSetlistEntry { .. }
                    | Command::AddSetlistEntry { .. }
            )
        })
        .collect()
}

pub fn open_editor(h: &mut egui_kittest::Harness<'static, fk_app::ui::app::AppUi>) {
    h.get_by_label("Setlists…").click();
    // The table finds its columns' widths in its first frames, and the
    // window its centre after it.
    let mut last = egui::Rect::NOTHING;
    for frame in 0.. {
        h.run_steps(1);
        let now = h
            .query_by_label("Note for entry 1")
            .map_or(last, |n| n.rect());
        if frame > 1 && now == last {
            break;
        }
        last = now;
        assert!(frame < 6, "the window never settles");
    }
}

#[test]
fn setlist_arrows_send_actions() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    assert!(h.query_by_label_contains("Opener").is_some());
    h.get_by_label("Next setlist song").click();
    h.get_by_label("Previous setlist song").click();
    h.run_steps(2);
    let cmds = fake.commands();
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::Control(ControlAction::SetlistNext)))
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::Control(ControlAction::SetlistPrevious)))
    );
}

#[test]
fn add_current_registration_sends_edit() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    h.get_by_label("Add the current registration").click();
    h.run_steps(2);
    let e = edits(&fake);
    assert!(
        matches!(&e[..], [Command::AddSetlistEntry { file, entry: x }]
            if file == "Friday.json" && *x == entry("Gig", 1, "")),
        "{e:?}"
    );
}

#[test]
fn reorder_and_remove_send_edits() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    h.get_by_label("Move entry 2 up").click();
    h.run_steps(2);
    h.get_by_label("Remove entry 3").click();
    h.run_steps(2);
    let e = edits(&fake);
    assert!(
        matches!(
            &e[..],
            [
                Command::MoveSetlistEntry { from: 1, to: 0, .. },
                Command::RemoveSetlistEntry { index: 2, .. }
            ]
        ),
        "{e:?}"
    );
}

#[test]
fn a_typed_note_is_sent_before_a_button_in_the_same_frame() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    h.get_by_label("Note for entry 3").click();
    h.run_steps(1);
    h.get_by_label("Note for entry 3").type_text("Encore");
    h.run_steps(1);
    h.get_by_label("Remove entry 1").click();
    h.run_steps(2);
    let e = edits(&fake);
    assert!(
        matches!(&e[..], [
            Command::SetSetlistNote { index: 2, note, .. },
            Command::RemoveSetlistEntry { index: 0, .. }
        ] if note == "Encore"),
        "{e:?}"
    );
}

#[test]
fn entering_stage_closes_windows_and_keeps_escape_for_panic() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = true;
        s.config = Arc::new(c);
    });
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::Panic))),
        "{:?}",
        fake.commands()
    );
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = false;
        s.config = Arc::new(c);
    });
    h.run_steps(2);
    assert!(h.query_by_label("Setlist name").is_none());
}

#[test]
fn new_setlist_and_choose() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    h.get_by_label("New setlist").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::AddSetlist))
    );
}

#[test]
fn stage_screen_shows_song_next_and_large_buttons() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = true;
        s.config = Arc::new(c);
    });
    h.run_steps(3);
    assert!(h.query_by_label("Opener").is_some());
    assert!(h.query_by_label_contains("Next: Rock").is_some());
    let main_a = h.get_by_label_contains("Main A").rect();
    assert!(main_a.height() >= 64.0, "{main_a:?}");
    assert!(h.query_by_label_contains("Style:").is_none());
}

#[test]
fn leave_stage_mode_button() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = true;
        s.config = Arc::new(c);
    });
    h.run_steps(3);
    h.get_by_label("Leave stage mode").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::StageMode)))
    );
}

#[test]
fn add_the_current_song_sends_a_song_entry() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    fake.set(|s| {
        s.song = Some(fk_engine::snapshot::SongInfo {
            path: std::path::PathBuf::from("/songs/Ballad.mid"),
            name: "Ballad".to_owned(),
            ..Default::default()
        });
    });
    h.run_steps(2);
    h.get_by_label("Add the current song").click();
    h.run_steps(2);
    let e = edits(&fake);
    assert!(
        matches!(&e[..], [Command::AddSetlistEntry { file, entry: x }]
            if file == "Friday.json" && x.song.as_deref() == Some("/songs/Ballad.mid")),
        "{e:?}"
    );
}

#[test]
fn an_entrys_text_is_typed_in_the_editor() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    h.get_by_label("Text for entry 2").click();
    h.run_steps(2);
    h.get_by_label("Text of entry 2").click();
    h.run_steps(1);
    h.get_by_label("Text of entry 2").type_text("Intro x2");
    h.run_steps(1);
    h.get_by_label("Remove entry 1").click();
    h.run_steps(2);
    assert!(fake.commands().iter().any(|c| matches!(
        c,
        Command::SetSetlistText { index: 1, text, .. } if text == "Intro x2"
    )));
}

#[test]
fn stage_mode_shows_the_current_entrys_text() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    fake.set(|snap| {
        let mut lists = (*snap.setlists).clone();
        lists[0].entries[0].text = "Verse: C G Am F".to_owned();
        snap.setlists = Arc::new(lists);
        let mut c = (*snap.config).clone();
        c.ui.stage_mode = true;
        snap.config = Arc::new(c);
    });
    h.run_steps(2);
    assert!(h.query_by_label_contains("Verse: C G Am F").is_some());
}

#[test]
fn closing_the_text_with_its_button_keeps_what_was_typed() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    h.get_by_label("Text for entry 2").click();
    h.run_steps(2);
    h.get_by_label("Text of entry 2").click();
    h.run_steps(1);
    h.get_by_label("Text of entry 2").type_text("Bridge");
    h.run_steps(1);
    h.get_by_label("Text for entry 2").click();
    h.run_steps(3);
    assert!(fake.commands().iter().any(|c| matches!(
        c,
        Command::SetSetlistText { index: 1, text, .. } if text == "Bridge"
    )));
}

#[test]
fn the_text_field_is_closed_when_the_editor_closes_for_stage() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    h.get_by_label("Text for entry 2").click();
    h.run_steps(2);
    let set_stage = |on: bool| {
        fake.set(|snap| {
            let mut c = (*snap.config).clone();
            c.ui.stage_mode = on;
            snap.config = Arc::new(c);
        })
    };
    set_stage(true);
    h.run_steps(2);
    set_stage(false);
    h.run_steps(2);
    open_editor(&mut h);
    assert!(h.query_by_label("Text of entry 2").is_none());
}

/// The table must not squeeze a note down to a few letters.
#[test]
fn a_note_field_shows_its_note() {
    let (mut h, fake) = harness();
    with_setlist(&fake);
    h.run_steps(2);
    open_editor(&mut h);
    h.run_steps(4);
    let field = h.get_by_label("Note for entry 1").rect();
    assert!(field.width() >= 200.0, "{field:?}");
}
