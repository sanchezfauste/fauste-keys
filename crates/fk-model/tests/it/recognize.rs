use assert_no_alloc::assert_no_alloc;
use fk_model::chord::{Chord, ChordType};
use fk_model::config::ChordMode;
use fk_model::note::{KeySet, PitchClass};
use fk_model::recognize::{Recognition, recognize};

fn keys(list: &[u8]) -> KeySet {
    let mut k = KeySet::default();
    for key in list {
        k.insert(*key);
    }
    k
}

fn chord(root: u8, kind: ChordType) -> Recognition {
    Recognition::Chord(Chord {
        root: PitchClass::new(root),
        kind,
        bass: None,
    })
}

fn fingered(list: &[u8]) -> Recognition {
    recognize(keys(list), ChordMode::Fingered, false)
}

const C: u8 = 48; // C3

#[test]
fn r7_every_type_in_every_root_root_position() {
    for root in 0..12u8 {
        for kind in ChordType::ALL {
            let base = C + root;
            let k = if kind == ChordType::OnePlusEight {
                keys(&[base, base + 12])
            } else {
                let mut k = KeySet::default();
                for i in 0..12u8 {
                    if kind.intervals() & (1 << i) != 0 {
                        k.insert(base + i);
                    }
                }
                k
            };
            assert_eq!(
                recognize(k, ChordMode::Fingered, false),
                chord(root, kind),
                "{kind:?} on {root}"
            );
        }
    }
}

#[test]
fn r7_inversions_recognised_with_root_preferred() {
    assert_eq!(
        fingered(&[C + 4, C + 7, C + 12]),
        chord(0, ChordType::Major)
    );
    assert_eq!(
        fingered(&[C - 2, C, C + 4, C + 7]),
        chord(0, ChordType::Seventh)
    );
}

#[test]
fn fingered_ambiguous_shapes_prefer_lowest_key_root() {
    assert_eq!(
        fingered(&[C, C + 4, C + 7, C + 9]),
        chord(0, ChordType::Sixth)
    );
    assert_eq!(
        fingered(&[C + 9, C + 12, C + 16, C + 19]),
        chord(9, ChordType::Minor7)
    );
    assert_eq!(
        fingered(&[C, C + 3, C + 6, C + 9]),
        chord(0, ChordType::Dim7)
    );
    assert_eq!(
        fingered(&[C + 3, C + 6, C + 9, C + 12]),
        chord(3, ChordType::Dim7)
    );
}

#[test]
fn r7_fifth_may_be_omitted() {
    assert_eq!(fingered(&[C, C + 4, C + 10]), chord(0, ChordType::Seventh));
}

#[test]
fn r6_unknown_set_is_no_change() {
    assert_eq!(fingered(&[C, C + 1, C + 2]), Recognition::NoChange);
    assert_eq!(fingered(&[]), Recognition::NoChange);
}

#[test]
fn r8_single_finger_shapes() {
    let sf = |list: &[u8]| recognize(keys(list), ChordMode::SingleFinger, false);
    assert_eq!(sf(&[C]), chord(0, ChordType::Major));
    assert_eq!(sf(&[C - 3, C]), chord(0, ChordType::Seventh)); // A below
    assert_eq!(sf(&[C - 2, C]), chord(0, ChordType::Minor)); // Bb below
    assert_eq!(sf(&[C - 3, C - 2, C]), chord(0, ChordType::Minor7));
    // More than three keys: read as fingered.
    assert_eq!(sf(&[C, C + 4, C + 7, C + 10]), chord(0, ChordType::Seventh));
}

#[test]
fn r10_bass_inversion_reports_lowest_key() {
    let k = keys(&[C + 4, C + 7, C + 12]);
    assert_eq!(
        recognize(k, ChordMode::Fingered, true),
        Recognition::Chord(Chord {
            root: PitchClass::new(0),
            kind: ChordType::Major,
            bass: Some(PitchClass::new(4))
        })
    );
    assert_eq!(
        recognize(k, ChordMode::Fingered, false),
        chord(0, ChordType::Major)
    );
    // Root position: no separate bass.
    assert_eq!(
        recognize(keys(&[C, C + 4, C + 7]), ChordMode::Fingered, true),
        chord(0, ChordType::Major)
    );
}

#[test]
fn recognize_does_not_allocate() {
    let k = keys(&[C, C + 4, C + 7, C + 10]);
    assert_no_alloc(|| {
        let _ = recognize(k, ChordMode::Fingered, true);
        let _ = recognize(k, ChordMode::SingleFinger, false);
    });
}

#[test]
fn r7_minor_first_inversion_beats_fifthless_sixth() {
    // F-A-D: an exact D minor beats F6 without its fifth.
    assert_eq!(
        fingered(&[C + 5, C + 9, C + 14]),
        chord(2, ChordType::Minor)
    );
    assert_eq!(fingered(&[C, C + 4, C + 9]), chord(9, ChordType::Minor));
    assert_eq!(
        fingered(&[C + 7, C + 11, C + 16]),
        chord(4, ChordType::Minor)
    );
    // With the fifth present the lowest-key reading still wins.
    assert_eq!(
        fingered(&[C, C + 4, C + 7, C + 9]),
        chord(0, ChordType::Sixth)
    );
}
