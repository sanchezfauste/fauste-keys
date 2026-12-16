//! The style writer (Phase 7 design §7.4, R65): what it writes reads back
//! as the same style.

use fk_style::{Generation, Style, parse_style, write_style};

use crate::support::{BAR, Ev, chunk, cseg, head, style, table};

const MAX: usize = 1 << 24;

/// `s` without its warnings (the writer does not reproduce a file's
/// oddities).
fn plain(mut s: Style) -> Style {
    s.warnings.clear();
    s
}

fn round_trip(bytes: &[u8]) -> Result<Style, fk_style::StyleError> {
    let first = plain(parse_style(bytes, MAX)?);
    let written = write_style(&first);
    let again = plain(parse_style(&written, MAX)?);
    assert_eq!(again, first);
    // Writing again gives the same bytes.
    assert_eq!(write_style(&again), written);
    Ok(first)
}

fn two_sections() -> Vec<(u32, Option<Ev>)> {
    let mut ev = head();
    ev.extend([
        (BAR, Some(Ev::Marker("Main A"))),
        (BAR, Some(Ev::NoteOn(10, 60, 100))),
        (BAR + 480, Some(Ev::NoteOff(10, 60))),
        (BAR + 960, Some(Ev::NoteOn(9, 36, 90))),
        (BAR + 961, Some(Ev::NoteOn(9, 36, 0))),
        (2 * BAR, Some(Ev::Marker("Fill In AB"))),
        (2 * BAR + 10, Some(Ev::SysEx(&[0x43, 0x10, 0xF7]))),
        (3 * BAR, Some(Ev::Marker("Ending C"))),
        (3 * BAR, Some(Ev::Program(11, 33))),
        (5 * BAR, None),
    ]);
    ev
}

#[test]
fn r65_a_generation_2_style_with_setup_and_sections_reads_back_the_same() {
    let s = round_trip(&style(&two_sections(), &[])).unwrap();
    assert_eq!(s.generation, Generation::Sff2);
    assert_eq!(s.sections.len(), 3);
    assert!(!s.setup.is_empty());
}

#[test]
fn r65_chord_tables_cntt_and_other_chunks_are_kept() {
    let cntt = chunk(b"Cntt", &[10, 0x82]);
    let casm = cseg(
        "Main A,Fill In AB",
        &[
            chunk(b"Ctab", &table(27, 10, b"Chord1  ")),
            chunk(b"Ctab", &table(27, 9, b"Bass    ")),
            cntt,
        ],
    );
    let ending = cseg("Ending C", &[chunk(b"Ctb2", &table(40, 11, b"Pad     "))]);
    let mut body = casm;
    body.extend(ending);
    let bytes = style(
        &two_sections(),
        &[
            (*b"CASM", body),
            (*b"OTSc", vec![1, 2, 3]),
            (*b"ZZZZ", vec![9; 5]),
        ],
    );
    let s = round_trip(&bytes).unwrap();
    assert_eq!(s.chord_tables.len(), 2);
    assert!(s.chord_tables[0].tables.iter().any(|t| t.cntt.is_some()));
    assert_eq!(
        s.extra_chunks,
        vec![(*b"OTSc", vec![1, 2, 3]), (*b"ZZZZ", vec![9; 5])]
    );
}

#[test]
fn r65_generation_1_unmarked_and_odd_meters_read_back() {
    for marker in ["SFF1", ""] {
        let mut ev = vec![(0, Some(Ev::Tempo(468_750))), (0, Some(Ev::TimeSig(7, 8)))];
        if !marker.is_empty() {
            ev.push((0, Some(Ev::Marker("SFF1"))));
        }
        let bar = 1920 * 4 * 7 / 8;
        ev.extend([
            (bar, Some(Ev::Marker("Intro A"))),
            (bar + 5, Some(Ev::NoteOn(12, 70, 1))),
            (bar + 6, Some(Ev::NoteOff(12, 70))),
            (2 * bar, Some(Ev::Marker("Main D"))),
            (4 * bar, None),
        ]);
        let s = round_trip(&style(&ev, &[])).unwrap();
        assert_eq!(s.time_signature, (7, 8));
        assert_eq!(s.tempo, 12_800);
    }
}

#[test]
fn r65_an_event_at_the_end_stays_and_one_past_it_is_left_out() {
    let mut s = plain(parse_style(&style(&two_sections(), &[]), MAX).unwrap());
    let len = s.sections[0].length_ticks;
    let mut late = s.sections[0].events[0].clone();
    late.tick = len;
    s.sections[0].events.push(late.clone());
    late.tick = len + 1;
    s.sections[0].events.push(late);
    let back = plain(parse_style(&write_style(&s), MAX).unwrap());
    assert_eq!(
        back.sections[0].events.len(),
        s.sections[0].events.len() - 1
    );
    assert_eq!(back.sections[0].events.last().map(|e| e.tick), Some(len));
    assert_eq!(back.sections[1], s.sections[1]);
}

#[test]
fn r65_setup_restarted_by_a_later_marker_reads_back() {
    let mut ev = vec![
        (0, Some(Ev::Tempo(500_000))),
        (0, Some(Ev::Marker("SFF2"))),
        (0, Some(Ev::Program(8, 1))),
        (40, Some(Ev::Program(9, 2))),
        (60, Some(Ev::Marker("SInt"))),
        (60, Some(Ev::Program(10, 3))),
        (70, Some(Ev::Program(11, 4))),
    ];
    ev.extend([(BAR, Some(Ev::Marker("Main A"))), (2 * BAR, None)]);
    let s = round_trip(&style(&ev, &[])).unwrap();
    let ticks: Vec<u32> = s.setup.iter().map(|e| e.tick).collect();
    assert_eq!(ticks, vec![0, 40, 0, 10]);
}

#[test]
fn r65_presets_found_past_a_damaged_chunk_are_kept() {
    let track = vec![0, 0xC0, 5, 0, 0xFF, 0x2F, 0];
    let otsc = chunk(b"MTrk", &track);
    // A chunk with an unreadable tag stops the walk; the presets follow.
    let bytes = style(
        &two_sections(),
        &[(*b"\x01\x02\x03\x04", vec![0; 3]), (*b"OTSc", otsc)],
    );
    let s = round_trip(&bytes).unwrap();
    assert_eq!(s.presets.len(), 1);
}
