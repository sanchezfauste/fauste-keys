//! The style editor in the engine (Phase 7 design §7.4, R61–R65).

use fk_engine::ACCOMPANIMENT;
use fk_engine::conductor::Command;
use fk_engine::editor::{EditorEdit, RecordTarget};
use fk_midi::MidiMessage;
use fk_model::config::{Config, Grid};
use fk_model::section::{Section, Variation};
use fk_style::edit::{PartSetup, RecordMode};

use crate::conductor::Rig;
use crate::support::style_file;

const MAIN_A: Section = Section::Main(Variation::A);
const MAIN_B: Section = Section::Main(Variation::B);

fn rig() -> Rig {
    let mut cfg = Config::default();
    cfg.editor.count_in_bars = 0;
    cfg.editor.quantise = Grid::Sixteenth;
    Rig::new(cfg)
}

fn steps(rig: &mut Rig, n: usize) {
    for _ in 0..n {
        rig.tick(3);
    }
}

fn new(rig: &mut Rig) {
    rig.send(Command::EditorNew {
        tempo: 12_000,
        meter: (4, 4),
        sections: vec![(MAIN_A, 1), (MAIN_B, 2)],
    });
    steps(rig, 2);
}

fn key(rig: &mut Rig, key: u8, on: bool) {
    let message = if on {
        MidiMessage::NoteOn {
            ch: 0,
            key,
            vel: 100,
        }
    } else {
        MidiMessage::NoteOff { ch: 0, key, vel: 0 }
    };
    assert!(
        rig.input
            .push(fk_engine::InputEvent {
                message,
                arrival_us: 0
            })
            .is_ok()
    );
}

#[test]
fn r61_a_new_style_opens_in_the_editor_and_plays() {
    let mut rig = rig();
    new(&mut rig);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    let bars: Vec<(Section, u32)> = e.sections.iter().map(|s| (s.section, s.bars)).collect();
    assert_eq!(bars, vec![(MAIN_A, 1), (MAIN_B, 2)]);
    assert_eq!(e.path, None);
    assert!(snap.style.is_some());
}

#[test]
fn r61_r65_a_copy_is_saved_elsewhere_and_the_original_is_untouched() {
    let mut rig = rig();
    let bytes = style_file();
    let original = rig.file("A.sty", &bytes);
    rig.send(Command::OpenStyle(original.clone()));
    steps(&mut rig, 2);
    rig.send(Command::EditorCopy);
    steps(&mut rig, 2);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    assert_eq!(e.path, None);
    rig.send(Command::Editor(EditorEdit::SetBars {
        section: e.sections[0].section,
        bars: 3,
    }));
    let target = original.with_file_name("Copy.sty");
    rig.send(Command::EditorSave(target.clone()));
    steps(&mut rig, 3);
    assert_eq!(std::fs::read(&original).ok(), Some(bytes));
    let saved = std::fs::read(&target).unwrap_or_default();
    let back = fk_style::parse_style(&saved, 1 << 24).expect("saved style parses");
    let first = &back.sections[0];
    assert_eq!(
        first.length_ticks,
        3 * 4 * u32::from(back.ticks_per_quarter)
    );
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    assert_eq!(e.path.as_deref(), Some(target.as_path()));
    assert!(!e.dirty);
}

#[test]
fn r62_recording_plays_the_parts_sound_and_writes_quantised_notes() {
    let mut rig = rig();
    new(&mut rig);
    rig.r.clear_event_log();
    rig.send(Command::EditorRecord(Some(RecordTarget {
        section: MAIN_A,
        part: 2,
        mode: RecordMode::Replace,
    })));
    steps(&mut rig, 2);
    // A key struck near the start and held about an eighth.
    key(&mut rig, 40, true);
    steps(&mut rig, 92);
    key(&mut rig, 40, false);
    steps(&mut rig, 3);
    // It sounded on the bass part's channel of the accompaniment.
    assert!(
        rig.r
            .event_log()
            .iter()
            .any(|e| usize::from(e.group) == ACCOMPANIMENT
                && matches!(e.msg, MidiMessage::NoteOn { ch: 10, key: 40, vel } if vel > 0))
    );
    rig.send(Command::EditorRecord(None));
    steps(&mut rig, 2);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    assert!(e.recording.is_none());
    assert!(e.dirty);
    let notes = &e.sections[0].notes[2];
    assert_eq!(notes.len(), 1, "{notes:?}");
    let n = notes[0];
    assert_eq!(n.key, 40);
    assert_eq!(n.start % 480, 0);
    assert_eq!(n.end % 480, 0);
    assert!(n.end > n.start);
    assert!(e.sections[0].parts[2]);
}

#[test]
fn r63_r64_edits_show_in_the_editor() {
    let mut rig = rig();
    new(&mut rig);
    let setup = PartSetup {
        program: 33,
        ..PartSetup::default()
    };
    rig.send(Command::Editor(EditorEdit::SetPartSetup { part: 2, setup }));
    rig.send(Command::Editor(EditorEdit::DeleteSection(MAIN_B)));
    rig.send(Command::Editor(EditorEdit::AddSection {
        section: Section::Ending(Variation::A),
        bars: 2,
    }));
    steps(&mut rig, 2);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    assert_eq!(e.setups[2], setup);
    let names: Vec<Section> = e.sections.iter().map(|s| s.section).collect();
    assert_eq!(names, vec![MAIN_A, Section::Ending(Variation::A)]);
}

#[test]
fn r63_a_part_is_copied_from_another_style() {
    let mut rig = rig();
    new(&mut rig);
    let other = rig.file("B.sty", &style_file());
    rig.send(Command::EditorOpenSource(other));
    steps(&mut rig, 3);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    let from = e.source.as_ref().expect("source loaded");
    let from_section = from.sections[0];
    rig.send(Command::Editor(EditorEdit::CopyPart {
        section: MAIN_A,
        part: 0,
        from_section,
    }));
    steps(&mut rig, 2);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    assert!(e.dirty);
}

#[test]
fn r61_closing_the_editor_brings_the_library_style_back() {
    let mut rig = rig();
    let a = rig.file("A.sty", &style_file());
    rig.send(Command::OpenStyle(a.clone()));
    steps(&mut rig, 2);
    new(&mut rig);
    rig.send(Command::EditorClose);
    steps(&mut rig, 3);
    let snap = rig.snap();
    assert!(snap.editor.is_none());
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(a));
}

#[test]
fn r62_the_count_in_is_heard_but_not_recorded() {
    let mut cfg = Config::default();
    cfg.editor.count_in_bars = 1;
    cfg.editor.quantise = Grid::Quarter;
    let mut rig = Rig::new(cfg);
    new(&mut rig);
    rig.send(Command::EditorRecord(Some(RecordTarget {
        section: MAIN_A,
        part: 5,
        mode: RecordMode::Replace,
    })));
    steps(&mut rig, 2);
    // During the count-in bar (two seconds at 120 BPM).
    key(&mut rig, 60, true);
    steps(&mut rig, 20);
    key(&mut rig, 60, false);
    steps(&mut rig, 20);
    assert_eq!(
        rig.h.telemetry.section(),
        Section::Intro(Variation::A).index() as u32
    );
    // Into the recorded bar.
    while rig.h.telemetry.section() != MAIN_A.index() as u32 {
        steps(&mut rig, 1);
    }
    steps(&mut rig, 5);
    key(&mut rig, 64, true);
    steps(&mut rig, 30);
    key(&mut rig, 64, false);
    steps(&mut rig, 3);
    rig.send(Command::EditorRecord(None));
    steps(&mut rig, 2);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    let notes = &e.sections[0].notes[5];
    assert_eq!(
        notes.iter().map(|n| (n.key, n.start)).collect::<Vec<_>>(),
        vec![(64, 0)]
    );
}

#[test]
fn r62_a_note_held_over_the_loops_end_ends_with_the_section() {
    let mut rig = rig();
    new(&mut rig);
    rig.send(Command::EditorRecord(Some(RecordTarget {
        section: MAIN_A,
        part: 3,
        mode: RecordMode::Replace,
    })));
    steps(&mut rig, 2);
    // One bar of 120 BPM lasts two seconds: about 750 steps.
    steps(&mut rig, 600);
    key(&mut rig, 67, true);
    steps(&mut rig, 300);
    key(&mut rig, 67, false);
    steps(&mut rig, 3);
    rig.send(Command::EditorRecord(None));
    steps(&mut rig, 2);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    let n = e.sections[0].notes[3].clone();
    assert_eq!(n.len(), 1, "{n:?}");
    assert_eq!(n[0].end, 4 * 1920);
    assert!(n[0].start > 6 * 1920 / 2);
}

#[test]
fn r62_the_click_goes_on_while_the_section_loops() {
    let mut rig = rig();
    new(&mut rig);
    rig.r.clear_event_log();
    rig.send(Command::EditorRecord(Some(RecordTarget {
        section: MAIN_A,
        part: 1,
        mode: RecordMode::Replace,
    })));
    // A bar and a half: the loop came round once.
    steps(&mut rig, 1100);
    let clicks: Vec<u8> = rig
        .r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT)
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOn { ch, key, vel } if vel > 0 && (key == 76 || key == 77) => Some(ch),
            _ => None,
        })
        .collect();
    // Six beats, on Rhythm 1: Rhythm 2 is being recorded.
    assert!(clicks.len() >= 6, "{clicks:?}");
    assert!(clicks.iter().all(|ch| *ch == 8), "{clicks:?}");
}

#[test]
fn r62_a_key_held_when_recording_starts_is_released_on_the_keyboard() {
    let mut rig = rig();
    new(&mut rig);
    key(&mut rig, 60, true);
    steps(&mut rig, 3);
    rig.r.clear_event_log();
    rig.send(Command::EditorRecord(Some(RecordTarget {
        section: MAIN_A,
        part: 2,
        mode: RecordMode::Replace,
    })));
    steps(&mut rig, 3);
    key(&mut rig, 60, false);
    steps(&mut rig, 3);
    let log = rig.r.event_log();
    assert!(
        log.iter()
            .any(|e| usize::from(e.group) == fk_engine::KEYBOARD
                && matches!(
                    e.msg,
                    MidiMessage::NoteOff { key: 60, .. }
                        | MidiMessage::NoteOn {
                            key: 60,
                            vel: 0,
                            ..
                        }
                ))
    );
    assert!(!log.iter().any(|e| usize::from(e.group) == ACCOMPANIMENT
        && matches!(
            e.msg,
            MidiMessage::NoteOff {
                ch: 10,
                key: 60,
                ..
            }
        )));
}

#[test]
fn r62_a_key_held_at_stop_ends_where_playing_stopped() {
    let mut rig = rig();
    new(&mut rig);
    rig.send(Command::EditorRecord(Some(RecordTarget {
        section: MAIN_A,
        part: 5,
        mode: RecordMode::Replace,
    })));
    steps(&mut rig, 3);
    key(&mut rig, 60, true);
    // About 4,000 ticks (two quarters a second, 1920 ticks a quarter).
    steps(&mut rig, 400);
    rig.send(Command::EditorRecord(None));
    steps(&mut rig, 3);
    key(&mut rig, 60, false);
    steps(&mut rig, 2);
    let snap = rig.snap();
    let e = snap.editor.as_ref().expect("editor open");
    assert!(e.recording.is_none());
    let n = e.sections[0].notes[5].clone();
    assert_eq!(n.len(), 1, "{n:?}");
    assert!(n[0].end > 3500 && n[0].end < 4800, "{n:?}");
}

fn edited_style_plays(rig: &Rig) -> bool {
    let snap = rig.snap();
    snap.editor.is_some()
        && snap.style.as_ref().is_some_and(|s| {
            s.name
                == snap
                    .editor
                    .as_ref()
                    .map(|e| e.name.clone())
                    .unwrap_or_default()
        })
}

#[test]
fn r61_a_library_style_loading_when_the_editor_opens_does_not_replace_it() {
    let mut rig = rig();
    let a = rig.file("A.sty", &style_file());
    rig.send(Command::OpenStyle(a));
    new(&mut rig);
    steps(&mut rig, 3);
    assert!(edited_style_plays(&rig));
}

#[test]
fn r61_library_styles_and_previews_wait_for_the_editor_to_close() {
    let mut rig = rig();
    new(&mut rig);
    let b = rig.file("B.sty", &style_file());
    rig.send(Command::OpenStyle(b.clone()));
    steps(&mut rig, 3);
    assert!(edited_style_plays(&rig));
    rig.send(Command::Preview(Some(b)));
    steps(&mut rig, 3);
    assert!(edited_style_plays(&rig));
    assert_eq!(rig.snap().preview, None);
}

#[test]
fn r62_no_song_opens_while_recording() {
    let mut rig = rig();
    new(&mut rig);
    rig.send(Command::EditorRecord(Some(RecordTarget {
        section: MAIN_A,
        part: 2,
        mode: RecordMode::Replace,
    })));
    steps(&mut rig, 2);
    let song = rig.file(
        "S.mid",
        &crate::support::song_bytes(&[(0, vec![0x90, 60, 100]), (480, vec![0x80, 60, 0])]),
    );
    rig.send(Command::OpenSong(song));
    steps(&mut rig, 3);
    assert!(rig.snap().song.is_none());
    assert!(
        rig.snap()
            .editor
            .as_ref()
            .is_some_and(|e| e.recording.is_some())
    );
}

fn bars_of(rig: &Rig) -> Vec<(Section, u32)> {
    rig.snap()
        .editor
        .as_ref()
        .map(|e| e.sections.iter().map(|s| (s.section, s.bars)).collect())
        .unwrap_or_default()
}

fn flags(rig: &Rig) -> (bool, bool) {
    rig.snap()
        .editor
        .as_ref()
        .map_or((false, false), |e| (e.can_undo, e.can_redo))
}

#[test]
fn r68_undo_and_redo_walk_every_change() {
    let mut rig = rig();
    new(&mut rig);
    assert_eq!(flags(&rig), (false, false));
    rig.send(Command::Editor(EditorEdit::SetBars {
        section: MAIN_A,
        bars: 3,
    }));
    rig.send(Command::Editor(EditorEdit::DeleteSection(MAIN_B)));
    steps(&mut rig, 2);
    assert_eq!(bars_of(&rig), vec![(MAIN_A, 3)]);
    rig.send(Command::EditorUndo);
    steps(&mut rig, 2);
    assert_eq!(bars_of(&rig), vec![(MAIN_A, 3), (MAIN_B, 2)]);
    rig.send(Command::EditorUndo);
    steps(&mut rig, 2);
    assert_eq!(bars_of(&rig), vec![(MAIN_A, 1), (MAIN_B, 2)]);
    assert_eq!(flags(&rig), (false, true));
    rig.send(Command::EditorRedo);
    steps(&mut rig, 2);
    assert_eq!(bars_of(&rig), vec![(MAIN_A, 3), (MAIN_B, 2)]);
    assert_eq!(flags(&rig), (true, true));
    // A new change drops what could be redone.
    rig.send(Command::Editor(EditorEdit::SetBars {
        section: MAIN_B,
        bars: 4,
    }));
    steps(&mut rig, 2);
    assert_eq!(flags(&rig), (true, false));
}

#[test]
fn r68_a_recording_is_undone() {
    let mut rig = rig();
    new(&mut rig);
    rig.send(Command::EditorRecord(Some(RecordTarget {
        section: MAIN_A,
        part: 2,
        mode: RecordMode::Replace,
    })));
    steps(&mut rig, 2);
    key(&mut rig, 40, true);
    steps(&mut rig, 50);
    key(&mut rig, 40, false);
    steps(&mut rig, 2);
    rig.send(Command::EditorRecord(None));
    steps(&mut rig, 3);
    let has = |rig: &Rig| {
        rig.snap()
            .editor
            .as_ref()
            .is_some_and(|e| !e.sections[0].notes[2].is_empty())
    };
    assert!(has(&rig));
    rig.send(Command::EditorUndo);
    steps(&mut rig, 2);
    assert!(!has(&rig));
}

#[test]
fn r68_the_history_is_bounded() {
    let mut cfg = Config::default();
    cfg.editor.count_in_bars = 0;
    cfg.editor.undo_steps = 10;
    let mut rig = Rig::new(cfg);
    new(&mut rig);
    for i in 0..15 {
        rig.send(Command::Editor(EditorEdit::SetBars {
            section: MAIN_A,
            bars: 2 + i,
        }));
    }
    steps(&mut rig, 2);
    for _ in 0..20 {
        rig.send(Command::EditorUndo);
    }
    steps(&mut rig, 2);
    assert_eq!(flags(&rig), (false, true));
    // Ten steps back from 16 bars.
    assert_eq!(bars_of(&rig)[0], (MAIN_A, 6));
}

fn note_ons(rig: &Rig, ch: u8) -> Vec<u8> {
    rig.r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT)
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOn { ch: c, key, vel } if c == ch && vel > 0 => Some(key),
            _ => None,
        })
        .collect()
}

fn four_beats(key: u8) -> Vec<fk_engine::editor::RecordedNote> {
    (0..4)
        .map(|b| fk_engine::editor::RecordedNote {
            start: b * 1920,
            end: b * 1920 + 960,
            key,
            vel: 100,
        })
        .collect()
}

#[test]
fn r66_an_edit_is_heard_while_the_section_plays() {
    let mut rig = rig();
    new(&mut rig);
    rig.send(Command::Editor(EditorEdit::SetNotes {
        section: MAIN_A,
        part: 3,
        notes: four_beats(64),
    }));
    rig.send(Command::EditorPlay(Some(MAIN_A)));
    steps(&mut rig, 400);
    assert!(
        rig.snap()
            .editor
            .as_ref()
            .is_some_and(|e| e.playing == Some(MAIN_A))
    );
    assert!(note_ons(&rig, 11).contains(&64));
    rig.send(Command::Editor(EditorEdit::SetNotes {
        section: MAIN_A,
        part: 3,
        notes: four_beats(67),
    }));
    steps(&mut rig, 2);
    rig.r.clear_event_log();
    steps(&mut rig, 400);
    let heard = note_ons(&rig, 11);
    assert!(heard.contains(&67), "{heard:?}");
    assert!(!heard.contains(&64), "{heard:?}");
    rig.send(Command::EditorPlay(None));
    steps(&mut rig, 3);
    assert!(
        rig.snap()
            .editor
            .as_ref()
            .is_some_and(|e| e.playing.is_none())
    );
    assert!(!crate::conductor::running(&rig));
}

#[test]
fn r67_edited_rules_play_at_once() {
    let mut rig = rig();
    new(&mut rig);
    rig.send(Command::Editor(EditorEdit::SetNotes {
        section: MAIN_A,
        part: 3,
        notes: four_beats(64),
    }));
    rig.send(Command::EditorPlay(Some(MAIN_A)));
    steps(&mut rig, 400);
    assert!(note_ons(&rig, 11).contains(&64));
    let snap = rig.snap();
    let mut rules = snap
        .editor
        .as_ref()
        .and_then(|e| e.sections[0].rules[3])
        .expect("rules");
    // Written in D: played over the C major seventh held, it moves.
    rules.source_chord.root = fk_model::note::PitchClass::new(2);
    rig.send(Command::Editor(EditorEdit::SetRules {
        section: MAIN_A,
        part: 3,
        rules,
    }));
    steps(&mut rig, 2);
    rig.r.clear_event_log();
    steps(&mut rig, 400);
    let heard = note_ons(&rig, 11);
    assert!(!heard.is_empty() && !heard.contains(&64), "{heard:?}");
}

/// A note on each beat of the bar, each lasting almost the beat.
fn beat_notes(keys: [u8; 4]) -> Vec<fk_engine::editor::RecordedNote> {
    (0..4u32)
        .zip(keys)
        .map(|(b, key)| fk_engine::editor::RecordedNote {
            start: b * 1920,
            end: b * 1920 + 1900,
            key,
            vel: 100,
        })
        .collect()
}

#[test]
fn r66_an_edit_while_playing_goes_on_from_the_position_and_ends_sounding_notes() {
    let mut rig = rig();
    new(&mut rig);
    rig.send(Command::Editor(EditorEdit::SetNotes {
        section: MAIN_A,
        part: 3,
        notes: beat_notes([60, 62, 64, 65]),
    }));
    rig.send(Command::EditorPlay(Some(MAIN_A)));
    // Into the third beat (a bar is about 750 steps): 64 sounds.
    steps(&mut rig, 470);
    rig.r.clear_event_log();
    rig.send(Command::Editor(EditorEdit::SetNotes {
        section: MAIN_A,
        part: 3,
        notes: beat_notes([72, 74, 76, 77]),
    }));
    steps(&mut rig, 40);
    let log = rig.r.event_log();
    assert!(log.iter().any(|e| usize::from(e.group) == ACCOMPANIMENT
        && matches!(
            e.msg,
            MidiMessage::NoteOff {
                ch: 11,
                key: 64,
                ..
            } | MidiMessage::NoteOn {
                ch: 11,
                key: 64,
                vel: 0
            }
        )));
    let early = note_ons(&rig, 11);
    assert!(
        early.is_empty(),
        "notes before the position replayed: {early:?}"
    );
    steps(&mut rig, 200);
    assert!(note_ons(&rig, 11).contains(&77));
}

#[test]
fn r66_play_stopped_from_the_main_transport_ends_and_edits_reach_the_whole_style() {
    let mut rig = rig();
    new(&mut rig);
    rig.send(Command::EditorPlay(Some(MAIN_B)));
    steps(&mut rig, 50);
    assert!(crate::conductor::running(&rig));
    rig.send(Command::Transport(fk_model::transport::Request::StopNow));
    steps(&mut rig, 5);
    let snap = rig.snap();
    assert!(snap.editor.as_ref().is_some_and(|e| e.playing.is_none()));
    // The whole edited style is loaded again, both sections.
    assert_eq!(snap.style.as_ref().map(|s| s.sections.len()), Some(2));
    assert_eq!(rig.h.telemetry.chord(), 0);
}
