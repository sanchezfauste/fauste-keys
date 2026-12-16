//! The style editor screen (Phase 7 design §7.4).

use std::path::PathBuf;
use std::sync::Arc;

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use fk_app::session::ServiceRequest;
use fk_engine::conductor::Command;
use fk_engine::editor::{
    EditorEdit, EditorView, PartSetup, RecordMode, RecordTarget, RecordedNote, SectionView,
    SourceView,
};
use fk_model::section::{Section, Variation};

use egui_kittest::Harness;
use fk_app::ui::app::AppUi;

use crate::fake::{FakeController, harness};

const MAIN_A: Section = Section::Main(Variation::A);
const MAIN_B: Section = Section::Main(Variation::B);

fn view() -> EditorView {
    let section = |s, bars| SectionView {
        section: s,
        bars,
        parts: [false; 8],
        notes: Default::default(),
        chords: [None; 8],
        rules: std::array::from_fn(|p| {
            Some(fk_model::transpose::ChannelRules::default_for_part(p as u8))
        }),
    };
    let mut a = section(MAIN_A, 4);
    a.parts[2] = true;
    a.notes[2] = vec![RecordedNote {
        start: 0,
        end: 480,
        key: 40,
        vel: 100,
    }];
    EditorView {
        name: "Mine".into(),
        path: None,
        dirty: true,
        tempo: 12_000,
        meter: (4, 4),
        sections: vec![a, section(MAIN_B, 2)],
        setups: [PartSetup::default(); 8],
        source: None,
        recording: None,
        playing: None,
        can_undo: false,
        can_redo: false,
    }
}

fn editor_harness(v: Option<EditorView>) -> (Harness<'static, AppUi>, Arc<FakeController>) {
    let (mut h, fake) = harness();
    fake.set(|s| s.editor = v.map(Arc::new));
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Style editor")
        .click();
    h.run_steps(2);
    (h, fake)
}

/// Commands as text (they have no equality of their own).
fn text<'a>(cmds: impl IntoIterator<Item = &'a Command>) -> Vec<String> {
    cmds.into_iter().map(|c| format!("{c:?}")).collect()
}

/// Drags a number field to the right: one gesture, a larger value.
fn drag_up(h: &mut Harness<'static, AppUi>, label: &str) {
    let c = h
        .get_by_role_and_label(Role::SpinButton, label)
        .rect()
        .center();
    h.drag_at(c);
    h.run_steps(1);
    for dx in [10.0, 20.0, 30.0] {
        h.hover_at(c + egui::vec2(dx, 0.0));
        h.run_steps(1);
    }
    h.drop_at(c + egui::vec2(30.0, 0.0));
    h.run_steps(2);
}

fn edits(fake: &FakeController) -> Vec<Command> {
    fake.commands()
        .into_iter()
        .filter(|c| {
            matches!(
                c,
                Command::Editor(_)
                    | Command::EditorNew { .. }
                    | Command::EditorCopy
                    | Command::EditorClose
                    | Command::EditorRecord(_)
                    | Command::EditorSave(_)
            )
        })
        .collect()
}

#[test]
fn r61_the_editor_starts_a_new_style_or_a_copy() {
    let (mut h, fake) = editor_harness(None);
    h.get_by_role_and_label(Role::Button, "New style").click();
    h.run_steps(2);
    assert!(matches!(
        edits(&fake).as_slice(),
        [Command::EditorNew { .. }]
    ));
}

#[test]
fn r65_save_save_as_and_close() {
    let (mut h, fake) = editor_harness(Some(view()));
    h.get_by_role_and_label(Role::Button, "Save as…").click();
    h.run_steps(2);
    assert_eq!(
        fake.requests(),
        vec![ServiceRequest::EditorSaveAs("Mine".into())]
    );
    // Never saved: Save asks where, too.
    h.get_by_role_and_label(Role::Button, "Save").click();
    h.run_steps(2);
    assert_eq!(fake.requests().len(), 2);
    let saved = PathBuf::from("/s/Mine.sty");
    fake.set(|s| {
        let mut v = view();
        v.path = Some(saved.clone());
        s.editor = Some(Arc::new(v));
    });
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Save").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Close editor")
        .click();
    h.run_steps(2);
    assert_eq!(
        text(&edits(&fake)),
        text(&[Command::EditorSave(saved), Command::EditorClose])
    );
}

#[test]
fn r62_a_part_is_recorded_and_the_recording_stopped() {
    let (mut h, fake) = editor_harness(Some(view()));
    h.get_by_label("Add").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Record Bass").click();
    h.run_steps(2);
    let target = RecordTarget {
        section: MAIN_A,
        part: 2,
        mode: RecordMode::Add,
    };
    assert_eq!(
        text(&edits(&fake)),
        text(&[Command::EditorRecord(Some(target))])
    );
    fake.set(|s| {
        let mut v = view();
        v.recording = Some(target);
        s.editor = Some(Arc::new(v));
    });
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Stop recording")
        .click();
    h.run_steps(2);
    assert_eq!(
        text(edits(&fake).last()),
        text(Some(&Command::EditorRecord(None)))
    );
}

#[test]
fn r63_sections_and_parts_are_edited() {
    let (mut h, fake) = editor_harness(Some(view()));
    h.get_by_label("Main B").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Delete Main B")
        .click();
    h.run_steps(2);
    h.get_by_label("Main A").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Clear Bass").click();
    h.run_steps(2);
    drag_up(&mut h, "Bars of Main A");
    let sent = edits(&fake);
    assert_eq!(
        text(sent.get(..2).unwrap_or_default()),
        text(&[
            Command::Editor(EditorEdit::DeleteSection(MAIN_B)),
            Command::Editor(EditorEdit::DeletePart {
                section: MAIN_A,
                part: 2
            }),
        ])
    );
    assert_eq!(sent.len(), 3, "{:?}", text(&sent));
    assert!(matches!(
        sent.get(2),
        Some(Command::Editor(EditorEdit::SetBars { section: MAIN_A, bars })) if *bars > 4
    ));
}

#[test]
fn r63_a_part_is_copied_from_the_source_style() {
    let mut v = view();
    v.source = Some(SourceView {
        name: "Other".into(),
        path: PathBuf::from("/s/Other.sty"),
        sections: vec![MAIN_B],
    });
    let (mut h, fake) = editor_harness(Some(v));
    h.get_by_role_and_label(Role::Button, "Open a style to copy from…")
        .click();
    h.run_steps(2);
    assert_eq!(fake.requests(), vec![ServiceRequest::EditorOpenSource]);
    h.get_by_role_and_label(Role::Button, "Copy Bass from Main B")
        .click();
    h.run_steps(2);
    assert_eq!(
        text(&edits(&fake)),
        text(&[Command::Editor(EditorEdit::CopyPart {
            section: MAIN_A,
            part: 2,
            from_section: MAIN_B
        })])
    );
}

#[test]
fn r64_a_parts_sound_is_set() {
    let (mut h, fake) = editor_harness(Some(view()));
    drag_up(&mut h, "Program of Bass");
    let sent = edits(&fake);
    assert_eq!(sent.len(), 1, "{:?}", text(&sent));
    let Some(Command::Editor(EditorEdit::SetPartSetup { part: 2, setup })) = sent.first() else {
        panic!("{:?}", text(&sent));
    };
    assert!(setup.program > 0);
    assert_eq!(
        PartSetup {
            program: 0,
            ..*setup
        },
        PartSetup::default()
    );
}
