//! Phrase pads (Phase 5 design §5.4, R38).

use fk_model::chord::{Chord, ChordType};
use fk_model::note::PitchClass;
use fk_model::pads::pad_key;

fn chord(root: u8, kind: ChordType) -> Option<Chord> {
    Some(Chord {
        root: PitchClass::new(root),
        kind,
        bass: None,
    })
}

#[test]
fn r38_a_phrase_moves_by_the_chord_root() {
    // C E G over F: up a fourth.
    assert_eq!(
        [60, 64, 67].map(|k| pad_key(k, chord(5, ChordType::Major))),
        [65, 69, 72]
    );
    // Up to F# upwards, from G downwards.
    assert_eq!(pad_key(60, chord(6, ChordType::Major)), 66);
    assert_eq!(pad_key(60, chord(7, ChordType::Major)), 55);
    assert_eq!(pad_key(60, chord(11, ChordType::Seventh)), 59);
}

#[test]
fn r38_a_minor_chord_lowers_the_third_and_sixth() {
    // C E G A over A minor: the third and sixth lowered (C Eb G Ab),
    // then moved down to A: A C E F.
    assert_eq!(
        [60, 64, 67, 69].map(|k| pad_key(k, chord(9, ChordType::Minor))),
        [57, 60, 64, 65]
    );
    assert_eq!(pad_key(64, chord(0, ChordType::Minor7)), 63);
    // A major chord with an added note is not minor.
    assert_eq!(pad_key(64, chord(0, ChordType::Seventh)), 64);
}

#[test]
fn r38_no_chord_plays_as_written() {
    assert_eq!(pad_key(64, None), 64);
    assert_eq!(pad_key(127, chord(6, ChordType::Major)), 127);
}
