//! The style editor's edits (Phase 7 design §7.4, R61–R64): each keeps a
//! style the writer and the parser agree on.

use fk_midi::MidiMessage;
use fk_model::chord::{Chord, ChordType};
use fk_model::note::PitchClass;
use fk_model::section::{Section, Variation};
use fk_model::transpose::{ChannelRules, Ntt};
use fk_style::edit::{
    PartSetup, RecordMode, RecordedNote, copy_part, copy_section, delete_part, delete_section,
    new_style, part_setup, quantise, record, set_bars, set_part_setup, set_source_chord,
};
use fk_style::{RawChordTable, Style, StyleEventKind, parse_style, write_style};

const MAIN_A: Section = Section::Main(Variation::A);
const MAIN_B: Section = Section::Main(Variation::B);
const FILL_AA: Section = Section::Fill {
    from: Variation::A,
    to: Variation::A,
};

/// `s` written and read back equals `s` (but warnings).
fn kept(s: &Style) -> Result<(), fk_style::StyleError> {
    let mut back = parse_style(&write_style(s), 1 << 24)?;
    back.warnings.clear();
    let mut s = s.clone();
    s.warnings.clear();
    assert_eq!(back, s);
    Ok(())
}

fn fresh() -> Style {
    new_style(12_000, (4, 4), &[(MAIN_A, 2), (FILL_AA, 1)])
}

/// The (tick, key, on) of a section's notes on `channel`.
fn notes(s: &Style, section: Section, channel: u8) -> Vec<(u32, u8, bool)> {
    s.section(section)
        .map(|d| {
            d.events
                .iter()
                .filter_map(|e| match e.kind {
                    StyleEventKind::Channel(MidiMessage::NoteOn { ch, key, vel })
                        if ch == channel =>
                    {
                        Some((e.tick, key, vel > 0))
                    }
                    StyleEventKind::Channel(MidiMessage::NoteOff { ch, key, .. })
                        if ch == channel =>
                    {
                        Some((e.tick, key, false))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn note(start: u32, end: u32, key: u8) -> RecordedNote {
    RecordedNote {
        start,
        end,
        key,
        vel: 100,
    }
}

#[test]
fn r61_a_new_style_has_its_sections_meter_tempo_and_default_tables() {
    let s = new_style(9_000, (3, 4), &[(MAIN_A, 4), (MAIN_B, 2)]);
    assert_eq!((s.tempo, s.time_signature), (9_000, (3, 4)));
    let bar = u32::from(s.ticks_per_quarter) * 3;
    let lengths: Vec<u32> = s.sections.iter().map(|d| d.length_ticks).collect();
    assert_eq!(lengths, vec![4 * bar, 2 * bar]);
    for part in 0..8u8 {
        assert_eq!(
            s.sections[0].channels[usize::from(8 + part)],
            Some(ChannelRules::default_for_part(part))
        );
    }
    kept(&s).unwrap();
}

#[test]
fn r61_chord_table_records_encode_what_they_decode() {
    for part in 0..8 {
        let mut r = ChannelRules::default_for_part(part);
        r.source_chord = Chord {
            root: PitchClass::new(9),
            kind: ChordType::Minor7,
            bass: None,
        };
        r.rules[2].ntt = Ntt::HarmonicMinor5;
        r.middle = (40, 90);
        let t = RawChordTable::encode(8 + part, *b"Part    ", &r);
        assert_eq!(t.decode(&mut Vec::new()), Some(r));
    }
}

#[test]
fn r62_recording_replaces_or_adds_and_ends_notes_inside_the_section() {
    let mut s = fresh();
    let len = s.section(MAIN_A).unwrap().length_ticks;
    record(
        &mut s,
        MAIN_A,
        2,
        &[note(0, 480, 40), note(len - 100, len + 900, 43)],
        RecordMode::Replace,
    );
    assert_eq!(
        notes(&s, MAIN_A, 10),
        vec![
            (0, 40, true),
            (480, 40, false),
            (len - 100, 43, true),
            (len, 43, false)
        ]
    );
    record(&mut s, MAIN_A, 2, &[note(960, 1200, 45)], RecordMode::Add);
    assert_eq!(notes(&s, MAIN_A, 10).len(), 6);
    record(
        &mut s,
        MAIN_A,
        2,
        &[note(960, 1200, 47)],
        RecordMode::Replace,
    );
    assert_eq!(
        notes(&s, MAIN_A, 10),
        vec![(960, 47, true), (1200, 47, false)]
    );
    // Other parts and sections are untouched.
    assert!(notes(&s, FILL_AA, 10).is_empty());
    kept(&s).unwrap();
}

#[test]
fn r62_a_note_ending_where_another_starts_ends_first() {
    let mut s = fresh();
    record(
        &mut s,
        MAIN_A,
        0,
        &[note(0, 480, 36), note(480, 960, 36)],
        RecordMode::Replace,
    );
    assert_eq!(
        notes(&s, MAIN_A, 8),
        vec![
            (0, 36, true),
            (480, 36, false),
            (480, 36, true),
            (960, 36, false)
        ]
    );
}

#[test]
fn r62_quantise_rounds_to_the_grid_or_leaves_the_tick() {
    assert_eq!(quantise(470, 480), 480);
    assert_eq!(quantise(239, 480), 0);
    assert_eq!(quantise(240, 480), 480);
    assert_eq!(quantise(123, 0), 123);
}

#[test]
fn r62_the_source_chord_is_set_for_one_sections_part() {
    let mut s = fresh();
    let am7 = Chord {
        root: PitchClass::new(9),
        kind: ChordType::Minor7,
        bass: None,
    };
    set_source_chord(&mut s, MAIN_A, 3, am7);
    assert_eq!(
        s.section(MAIN_A).unwrap().channels[11].map(|r| r.source_chord),
        Some(am7)
    );
    assert_eq!(
        s.section(FILL_AA).unwrap().channels[11].map(|r| r.source_chord.kind),
        Some(ChordType::Maj7)
    );
    kept(&s).unwrap();
}

#[test]
fn r63_a_part_or_a_section_is_copied_from_another_style() {
    let mut from = new_style(12_000, (4, 4), &[(MAIN_B, 1)]);
    record(
        &mut from,
        MAIN_B,
        6,
        &[note(0, 900, 72)],
        RecordMode::Replace,
    );
    let am = Chord {
        root: PitchClass::new(9),
        kind: ChordType::Minor,
        bass: None,
    };
    set_source_chord(&mut from, MAIN_B, 6, am);
    let mut s = fresh();
    record(&mut s, MAIN_A, 6, &[note(0, 100, 60)], RecordMode::Replace);
    assert!(copy_part(&mut s, MAIN_A, 6, &from, MAIN_B));
    assert_eq!(notes(&s, MAIN_A, 14), vec![(0, 72, true), (900, 72, false)]);
    assert_eq!(
        s.section(MAIN_A).unwrap().channels[14].map(|r| r.source_chord),
        Some(am)
    );
    // A whole section, under another name.
    assert!(copy_section(
        &mut s,
        &from,
        MAIN_B,
        Section::Ending(Variation::A)
    ));
    let ending = s.section(Section::Ending(Variation::A)).unwrap();
    assert_eq!(ending.length_ticks, from.sections[0].length_ticks);
    assert!(s.available.contains(Section::Ending(Variation::A)));
    // Missing source: nothing changes.
    assert!(!copy_part(&mut s, MAIN_A, 1, &from, FILL_AA));
    kept(&s).unwrap();
}

#[test]
fn r63_parts_and_sections_are_deleted_and_lengths_set() {
    let mut s = fresh();
    record(
        &mut s,
        MAIN_A,
        4,
        &[note(0, 9000, 64), note(8000, 9000, 65)],
        RecordMode::Replace,
    );
    let bar = s.section(MAIN_A).unwrap().length_ticks / 2;
    set_bars(&mut s, MAIN_A, 1);
    assert_eq!(s.section(MAIN_A).unwrap().length_ticks, bar);
    // A note held past the new end ends there; one after it goes.
    assert_eq!(notes(&s, MAIN_A, 12), vec![(0, 64, true), (bar, 64, false)]);
    set_bars(&mut s, MAIN_A, 3);
    assert_eq!(s.section(MAIN_A).unwrap().length_ticks, 3 * bar);
    delete_part(&mut s, MAIN_A, 4);
    assert!(notes(&s, MAIN_A, 12).is_empty());
    delete_section(&mut s, FILL_AA);
    assert!(s.section(FILL_AA).is_none());
    assert!(!s.available.contains(FILL_AA));
    kept(&s).unwrap();
}

#[test]
fn r64_a_parts_setup_is_set_and_read() {
    let mut s = fresh();
    let setup = PartSetup {
        bank_msb: 0,
        bank_lsb: 112,
        program: 33,
        volume: 90,
        pan: 40,
        reverb: 50,
        chorus: 10,
    };
    set_part_setup(&mut s, 2, setup);
    assert_eq!(part_setup(&s, 2), setup);
    // Set again: replaced, not added.
    let louder = PartSetup {
        volume: 120,
        ..setup
    };
    set_part_setup(&mut s, 2, louder);
    assert_eq!(part_setup(&s, 2), louder);
    let on_bass = s
        .setup
        .iter()
        .filter(|e| matches!(e.kind, StyleEventKind::Channel(m) if m.channel() == 10))
        .count();
    assert_eq!(on_bass, 7);
    kept(&s).unwrap();
}

#[test]
fn r62_a_parts_notes_are_read_back_as_recorded() {
    let mut s = fresh();
    let played = [note(0, 480, 40), note(960, 1440, 43)];
    record(&mut s, MAIN_A, 2, &played, RecordMode::Replace);
    assert_eq!(fk_style::edit::part_notes(&s, MAIN_A, 2), played.to_vec());
    assert!(fk_style::edit::part_notes(&s, MAIN_A, 3).is_empty());
}

#[test]
fn r64_a_new_style_starts_with_drum_kits_on_the_rhythm_parts() {
    let s = fresh();
    for part in 0..2 {
        assert_eq!(part_setup(&s, part).bank_msb, 127);
    }
    for part in 2..8 {
        assert_eq!(part_setup(&s, part).bank_msb, 0);
    }
    assert_eq!(part_setup(&s, 2).program, 33);
    kept(&s).unwrap();
}

/// A one-bar Main B style at 480 ticks a quarter, with one quarter note
/// on part 6.
fn at_480() -> Style {
    let mut from = new_style(12_000, (4, 4), &[(MAIN_B, 1)]);
    from.ticks_per_quarter = 480;
    for d in &mut from.sections {
        d.length_ticks = 4 * 480;
    }
    record(
        &mut from,
        MAIN_B,
        6,
        &[note(480, 960, 72)],
        RecordMode::Replace,
    );
    from
}

#[test]
fn r63_a_part_copied_from_another_division_keeps_its_timing() {
    let from = at_480();
    let mut s = fresh();
    assert!(copy_part(&mut s, MAIN_A, 6, &from, MAIN_B));
    assert_eq!(
        notes(&s, MAIN_A, 14),
        vec![(1920, 72, true), (3840, 72, false)]
    );
    kept(&s).unwrap();
}

#[test]
fn r63_a_section_copied_from_another_division_keeps_its_bars() {
    let from = at_480();
    let mut s = fresh();
    assert!(copy_section(&mut s, &from, MAIN_B, MAIN_B));
    let d = s.section(MAIN_B).unwrap();
    assert_eq!(d.length_ticks, 4 * 1920);
    assert_eq!(
        notes(&s, MAIN_B, 14),
        vec![(1920, 72, true), (3840, 72, false)]
    );
    kept(&s).unwrap();
}

#[test]
fn r66_notes_set_on_a_part_replace_its_notes_only() {
    let mut s = fresh();
    record(&mut s, MAIN_A, 2, &[note(0, 480, 40)], RecordMode::Replace);
    record(&mut s, MAIN_A, 3, &[note(0, 480, 60)], RecordMode::Replace);
    set_part_setup(&mut s, 2, PartSetup::default());
    let new = [note(960, 1440, 43), note(0, 240, 41)];
    fk_style::edit::set_part_notes(&mut s, MAIN_A, 2, &new);
    assert_eq!(
        fk_style::edit::part_notes(&s, MAIN_A, 2),
        vec![note(0, 240, 41), note(960, 1440, 43)]
    );
    assert_eq!(notes(&s, MAIN_A, 11), vec![(0, 60, true), (480, 60, false)]);
    kept(&s).unwrap();
}

#[test]
fn r66_notes_are_kept_inside_the_section() {
    let mut s = fresh();
    let len = s.section(MAIN_A).unwrap().length_ticks;
    fk_style::edit::set_part_notes(
        &mut s,
        MAIN_A,
        2,
        &[
            note(len - 10, len + 500, 40),
            note(len + 10, len + 20, 41),
            note(100, 100, 42),
        ],
    );
    assert_eq!(
        fk_style::edit::part_notes(&s, MAIN_A, 2),
        vec![note(100, 101, 42), note(len - 10, len, 40)]
    );
}

#[test]
fn r67_rules_set_on_one_section_leave_the_others() {
    let mut s = fresh();
    let mut r = fk_style::edit::part_rules(&s, MAIN_A, 3).unwrap();
    r.rules[1].ntt = Ntt::Melody;
    r.rules[1].low = 48;
    r.middle = (50, 80);
    fk_style::edit::set_rules(&mut s, MAIN_A, 3, r);
    assert_eq!(fk_style::edit::part_rules(&s, MAIN_A, 3), Some(r));
    assert_eq!(
        fk_style::edit::part_rules(&s, FILL_AA, 3),
        Some(ChannelRules::default_for_part(3))
    );
    kept(&s).unwrap();
}
