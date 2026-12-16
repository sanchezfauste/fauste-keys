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

use crate::fake::FakeController;

const MAIN_A: Section = Section::Main(Variation::A);
const MAIN_B: Section = Section::Main(Variation::B);

fn view() -> EditorView {
    let section = |s, bars| SectionView {
        section: s,
        bars,
        length_ticks: bars * 1920,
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
        ticks_per_quarter: 480,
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
    let (mut h, fake) = crate::fake::harness_sized("en-US", egui::vec2(1280.0, 1600.0));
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
                    | Command::EditorUndo
                    | Command::EditorRedo
                    | Command::EditorPlay(_)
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

// The grid's geometry (ui/grid.rs): a 110-point key column, rows 14
// points high, 25 rows from the lowest shown key up, 48 points a quarter.
const LABEL_W: f32 = 110.0;
const ROW_H: f32 = 14.0;
const ROWS: u8 = 25;
const QUARTER: f32 = 48.0;
/// The fixture's Bass note is key 40: the grid starts four keys below.
const LOW: u8 = 36;

fn grid_at(h: &Harness<'static, AppUi>, tick: u32, key: u8) -> egui::Pos2 {
    let r = h.get_by_label("Note grid of Bass").rect();
    let row = f32::from(LOW + ROWS - 1 - key);
    egui::pos2(
        r.left() + LABEL_W + tick as f32 / 480.0 * QUARTER,
        r.top() + row * ROW_H + ROW_H / 2.0,
    )
}

fn bass_grid() -> (Harness<'static, AppUi>, Arc<FakeController>) {
    let (mut h, fake) = editor_harness(Some(view()));
    h.get_by_label("Bass").click();
    h.run_steps(2);
    (h, fake)
}

fn notes_sent(fake: &FakeController) -> Vec<Vec<RecordedNote>> {
    edits(fake)
        .into_iter()
        .filter_map(|c| match c {
            Command::Editor(EditorEdit::SetNotes {
                section: MAIN_A,
                part: 2,
                notes,
            }) => Some(notes),
            _ => None,
        })
        .collect()
}

fn n(start: u32, end: u32, key: u8, vel: u8) -> RecordedNote {
    RecordedNote {
        start,
        end,
        key,
        vel,
    }
}

/// A press and release at one point.
fn click_at(h: &mut Harness<'static, AppUi>, at: egui::Pos2) {
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(1);
}

fn drag(h: &mut Harness<'static, AppUi>, from: egui::Pos2, by: egui::Vec2) {
    h.drag_at(from);
    h.run_steps(1);
    for k in 1..=3 {
        h.hover_at(from + by * (k as f32 / 3.0));
        h.run_steps(1);
    }
    h.drop_at(from + by);
    h.run_steps(2);
}

#[test]
fn r66_a_click_on_the_grid_adds_a_note_one_grid_step_long() {
    let (mut h, fake) = bass_grid();
    let at = grid_at(&h, 960, 43) + egui::vec2(2.0, 0.0);
    click_at(&mut h, at);
    h.run_steps(2);
    assert_eq!(
        notes_sent(&fake),
        vec![vec![n(0, 480, 40, 100), n(960, 1080, 43, 100)]]
    );
}

#[test]
fn r66_a_selected_note_is_deleted() {
    let (mut h, fake) = bass_grid();
    let at = grid_at(&h, 100, 40);
    click_at(&mut h, at);
    h.run_steps(2);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(notes_sent(&fake), vec![Vec::<RecordedNote>::new()]);
}

#[test]
fn r66_a_note_is_moved_and_lengthened_by_dragging() {
    let (mut h, fake) = bass_grid();
    let body = grid_at(&h, 240, 40);
    drag(&mut h, body, egui::vec2(QUARTER, -2.0 * ROW_H));
    assert_eq!(notes_sent(&fake), vec![vec![n(480, 960, 42, 100)]]);
    let edge = grid_at(&h, 470, 40);
    drag(&mut h, edge, egui::vec2(QUARTER, 0.0));
    assert_eq!(notes_sent(&fake).get(1), Some(&vec![n(0, 960, 40, 100)]));
}

#[test]
fn r66_the_selections_velocity_is_set() {
    let (mut h, fake) = bass_grid();
    let at = grid_at(&h, 100, 40);
    click_at(&mut h, at);
    h.run_steps(2);
    drag_up(&mut h, "Velocity of the selected notes");
    let sent = notes_sent(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0][0].vel > 100);
}

#[test]
fn r66_a_section_plays_on_its_own_and_stops() {
    let (mut h, fake) = editor_harness(Some(view()));
    h.get_by_role_and_label(Role::Button, "Play Main A").click();
    h.run_steps(2);
    fake.set(|s| {
        let mut v = view();
        v.playing = Some(MAIN_A);
        s.editor = Some(Arc::new(v));
    });
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Stop playing")
        .click();
    h.run_steps(2);
    let sent: Vec<String> = text(
        fake.commands()
            .iter()
            .filter(|c| matches!(c, Command::EditorPlay(_))),
    );
    assert_eq!(
        sent,
        text(&[Command::EditorPlay(Some(MAIN_A)), Command::EditorPlay(None)])
    );
}

#[test]
fn r68_undo_and_redo_by_button_and_key() {
    let mut v = view();
    v.can_undo = true;
    v.can_redo = true;
    let (mut h, fake) = editor_harness(Some(v));
    h.get_by_role_and_label(Role::Button, "Undo").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Redo").click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::Z,
    );
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
    h.run_steps(2);
    let sent: Vec<String> = text(
        fake.commands()
            .iter()
            .filter(|c| matches!(c, Command::EditorUndo | Command::EditorRedo)),
    );
    assert_eq!(
        sent,
        text(&[
            Command::EditorUndo,
            Command::EditorRedo,
            Command::EditorUndo,
            Command::EditorRedo,
            Command::EditorRedo
        ])
    );
}

#[test]
fn r67_a_parts_rules_are_edited() {
    let (mut h, fake) = bass_grid();
    h.get_by_label("Transposition rules of Bass").click();
    h.run_steps(2);
    h.get_by_label("Middle range: note table").click();
    h.run_steps(2);
    h.get_by_label("Bypass").click();
    h.run_steps(2);
    let rules: Vec<_> = edits(&fake)
        .into_iter()
        .filter_map(|c| match c {
            Command::Editor(EditorEdit::SetRules {
                section: MAIN_A,
                part: 2,
                rules,
            }) => Some(rules),
            _ => None,
        })
        .collect();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].rules[1].ntt, fk_model::transpose::Ntt::Bypass);
    assert_eq!(
        rules[0].rules[0],
        fk_model::transpose::ChannelRules::default_for_part(2).rules[0]
    );
}

fn grid_with(
    notes: Vec<RecordedNote>,
    length_ticks: u32,
) -> (Harness<'static, AppUi>, Arc<FakeController>) {
    let mut v = view();
    if let Some(a) = v.sections.get_mut(0) {
        a.notes[2] = notes;
        a.length_ticks = length_ticks;
    }
    let (mut h, fake) = editor_harness(Some(v));
    h.get_by_label("Bass").click();
    h.run_steps(2);
    (h, fake)
}

#[test]
fn r66_a_selection_dragged_past_the_start_keeps_its_spacing() {
    let (mut h, fake) = grid_with(vec![n(480, 960, 40, 100), n(1440, 1920, 40, 100)], 7680);
    let first = grid_at(&h, 600, 40);
    click_at(&mut h, first);
    let second = grid_at(&h, 1560, 40);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    click_at(&mut h, second);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(2);
    drag(&mut h, first, egui::vec2(-2.0 * QUARTER, 0.0));
    assert_eq!(
        notes_sent(&fake).last(),
        Some(&vec![n(0, 480, 40, 100), n(960, 1440, 40, 100)])
    );
}

#[test]
fn r66_a_note_stays_inside_a_section_shorter_than_its_bars() {
    let (mut h, fake) = grid_with(vec![n(0, 480, 40, 100)], 1000);
    let body = grid_at(&h, 240, 40);
    drag(&mut h, body, egui::vec2(2.0 * QUARTER, 0.0));
    assert_eq!(notes_sent(&fake).last(), Some(&vec![n(520, 1000, 40, 100)]));
}
