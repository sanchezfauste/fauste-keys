use fk_midi::MidiMessage;
use fk_model::section::{Section, Variation};
use fk_style::{Generation, StyleError, StyleEventKind, StyleWarning, parse_style};
use proptest::prelude::*;

use crate::support::{BAR, Ev, head, style};

const MAX: usize = 1 << 20;

fn two_sections() -> Vec<u8> {
    let mut ev = head();
    ev.extend([
        (BAR, Some(Ev::Marker("Main A"))),
        (BAR, Some(Ev::NoteOn(9, 36, 100))),
        (BAR + 480, Some(Ev::NoteOff(9, 36))),
        (2 * BAR, Some(Ev::Marker("Fill In AA"))),
        (2 * BAR + 10, Some(Ev::NoteOn(10, 40, 90))),
        (3 * BAR, None),
    ]);
    style(&ev, &[])
}

#[test]
fn sections_split_at_markers() {
    let s = parse_style(&two_sections(), MAX).unwrap();
    assert_eq!(s.generation, Generation::Sff2);
    assert_eq!(s.ticks_per_quarter, 1920);
    let main = Section::Main(Variation::A);
    let fill = Section::Fill {
        from: Variation::A,
        to: Variation::A,
    };
    assert!(s.available.contains(main) && s.available.contains(fill));
    assert!(!s.available.contains(Section::Main(Variation::B)));
    let m = s.section(main).unwrap();
    assert_eq!(m.length_ticks, BAR);
    assert_eq!(m.events.len(), 2);
    assert_eq!(m.events[0].tick, 0);
    assert_eq!(
        m.events[0].kind,
        StyleEventKind::Channel(MidiMessage::NoteOn {
            ch: 9,
            key: 36,
            vel: 100
        })
    );
    assert_eq!(m.events[1].tick, 480);
    let f = s.section(fill).unwrap();
    assert_eq!(f.length_ticks, BAR);
    assert_eq!(f.events[0].tick, 10);
}

#[test]
fn setup_bar_events_are_kept() {
    let s = parse_style(&two_sections(), MAX).unwrap();
    assert_eq!(s.setup.len(), 2);
    assert_eq!(
        s.setup[0].kind,
        StyleEventKind::Channel(MidiMessage::ProgramChange { ch: 8, program: 0 })
    );
    assert!(matches!(&s.setup[1].kind, StyleEventKind::SysEx(b) if b.starts_with(&[0x7E])));
}

#[test]
fn tempo_and_time_signature_come_from_the_track() {
    let s = parse_style(&two_sections(), MAX).unwrap();
    assert_eq!(s.tempo, 12000);
    assert_eq!(s.time_signature, (4, 4));

    let ev = vec![
        (0, Some(Ev::TimeSig(3, 4))),
        (0, Some(Ev::Marker("SFF1"))),
        (0, Some(Ev::Marker("Main B"))),
        (5760, None),
    ];
    let s = parse_style(&style(&ev, &[]), MAX).unwrap();
    assert_eq!(s.tempo, 12000, "no tempo event: 120 BPM");
    assert_eq!(s.time_signature, (3, 4));
    assert_eq!(s.generation, Generation::Sff1);
    assert!(
        !s.warnings
            .iter()
            .any(|w| matches!(w, StyleWarning::NotWholeBars(_))),
        "{:?}",
        s.warnings
    );
}

#[test]
fn unknown_marker_drops_its_events_and_warns() {
    let mut ev = head();
    ev.extend([
        (BAR, Some(Ev::Marker("Main A"))),
        (2 * BAR, Some(Ev::Marker("Triplet"))),
        (2 * BAR, Some(Ev::NoteOn(9, 36, 100))),
        (3 * BAR, None),
    ]);
    let s = parse_style(&style(&ev, &[]), MAX).unwrap();
    let main = s.section(Section::Main(Variation::A)).unwrap();
    assert_eq!(main.length_ticks, BAR);
    assert!(main.events.is_empty());
    assert!(
        s.warnings
            .contains(&StyleWarning::UnknownSection("Triplet".into()))
    );
}

#[test]
fn repeated_marker_keeps_first_and_warns() {
    let mut ev = head();
    ev.extend([
        (BAR, Some(Ev::Marker("Main A"))),
        (BAR, Some(Ev::NoteOn(9, 36, 100))),
        (2 * BAR, Some(Ev::Marker("Main A"))),
        (2 * BAR, Some(Ev::NoteOn(9, 38, 100))),
        (3 * BAR, None),
    ]);
    let s = parse_style(&style(&ev, &[]), MAX).unwrap();
    let main = s.section(Section::Main(Variation::A)).unwrap();
    assert_eq!(main.length_ticks, BAR);
    assert_eq!(main.events.len(), 1);
    assert!(
        s.warnings
            .contains(&StyleWarning::RepeatedSection(Section::Main(Variation::A)))
    );
    assert_eq!(s.sections.len(), 1);
}

#[test]
fn section_not_whole_bars_warns() {
    let mut ev = head();
    ev.extend([(BAR, Some(Ev::Marker("Main A"))), (BAR + 7000, None)]);
    let s = parse_style(&style(&ev, &[]), MAX).unwrap();
    assert_eq!(
        s.section(Section::Main(Variation::A)).unwrap().length_ticks,
        7000
    );
    assert!(
        s.warnings
            .contains(&StyleWarning::NotWholeBars(Section::Main(Variation::A)))
    );
}

#[test]
fn no_sections_is_an_error() {
    let s = style(&head(), &[]);
    assert!(matches!(parse_style(&s, MAX), Err(StyleError::NoSections)));
    assert!(matches!(
        parse_style(b"garbage bytes", MAX),
        Err(StyleError::Smf(_))
    ));
    let mut smpte = two_sections();
    // Division field of MThd: bytes 12–13; a negative high byte is SMPTE.
    smpte[12] = 0xE7;
    smpte[13] = 40;
    assert!(matches!(
        parse_style(&smpte, MAX),
        Err(StyleError::SmpteDivision)
    ));
    assert!(matches!(
        parse_style(&two_sections(), 10),
        Err(StyleError::Smf(_))
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn parser_is_total(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = parse_style(&bytes, MAX);
    }

    #[test]
    fn mutated_styles_never_panic(edits in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..16)) {
        let mut b = two_sections();
        for (i, v) in edits {
            let n = b.len();
            b[i % n] = v;
        }
        let _ = parse_style(&b, MAX);
    }
}
