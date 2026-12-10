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

fn full(list: &[u8], inversion: bool) -> Recognition {
    recognize(keys(list), ChordMode::FullKeyboard, inversion)
}

#[test]
fn r9_full_keyboard_needs_three_pitch_classes() {
    assert_no_alloc(|| {
        assert_eq!(full(&[36, 64], false), Recognition::NoChange);
        assert_eq!(full(&[60], false), Recognition::NoChange);
        // Two pitch classes over several octaves are still two.
        assert_eq!(full(&[36, 48, 64, 76], false), Recognition::NoChange);
        assert_eq!(full(&[36, 64, 79], false), chord(0, ChordType::Major));
        assert_eq!(full(&[36, 64, 79, 82], false), chord(0, ChordType::Seventh));
        // No chord among the held keys keeps the chord.
        assert_eq!(full(&[60, 61, 62], false), Recognition::NoChange);
    });
}

#[test]
fn r9_full_keyboard_bass_inversion() {
    let r = full(&[40, 60, 67, 72], true);
    assert_eq!(
        r,
        Recognition::Chord(Chord {
            root: PitchClass::new(0),
            kind: ChordType::Major,
            bass: Some(PitchClass::new(4)),
        })
    );
}

mod window {
    use assert_no_alloc::assert_no_alloc;
    use fk_model::chord::{Chord, ChordType};
    use fk_model::note::{KeySet, PitchClass};
    use fk_model::recognize::{ChordWindow, Recognition, recognize_full};

    fn keys(list: &[u8]) -> KeySet {
        let mut k = KeySet::default();
        for key in list {
            k.insert(*key);
        }
        k
    }

    #[test]
    fn r9_window_counts_frames() {
        assert_no_alloc(|| {
            let mut w = ChordWindow::default();
            assert!(!w.pending());
            assert_eq!(w.advance(1000), None);
            w.key_down(60, 100);
            assert!(w.pending());
            assert_eq!(w.advance(60), None);
            assert_eq!(w.advance(40), Some(keys(&[60])));
            assert!(!w.pending());
            assert_eq!(w.advance(10), None);
        });
    }

    #[test]
    fn r9_window_restarts_on_key_down_and_gathers_the_keys() {
        let mut w = ChordWindow::default();
        w.key_down(60, 100);
        assert_eq!(w.advance(80), None);
        w.key_down(64, 100);
        assert_eq!(w.advance(80), None);
        assert_eq!(w.advance(20), Some(keys(&[60, 64])));
        // The next window starts with no keys.
        w.key_down(67, 0);
        assert_eq!(w.advance(0), Some(keys(&[67])));
    }

    #[test]
    fn r9_window_cancel() {
        let mut w = ChordWindow::default();
        w.key_down(60, 10);
        w.cancel();
        assert!(!w.pending());
        assert_eq!(w.advance(100), None);
    }

    #[test]
    fn r9_window_zero_fires_on_next_advance() {
        let mut w = ChordWindow::default();
        w.key_down(60, 0);
        assert!(w.advance(0).is_some());
    }

    #[test]
    fn r9_a_chord_needs_three_new_pitch_classes() {
        assert_no_alloc(|| {
            let held = keys(&[48, 52, 55, 62]);
            // A melody note over a held C triad: C stays, not Cadd9.
            assert_eq!(
                recognize_full(held, keys(&[62]), false),
                Recognition::NoChange
            );
            let held = keys(&[48, 52, 55, 69]);
            assert_eq!(
                recognize_full(held, keys(&[69]), false),
                Recognition::NoChange
            );
            // A whole new chord struck reads with every held key.
            let held = keys(&[36, 53, 57, 60]);
            assert_eq!(
                recognize_full(held, keys(&[53, 57, 60]), false),
                Recognition::Chord(Chord {
                    root: PitchClass::new(5),
                    kind: ChordType::Major,
                    bass: None,
                })
            );
        });
    }
}

#[test]
fn r8_single_finger_reads_a_full_triad() {
    let sf = |list: &[u8]| recognize(keys(list), ChordMode::SingleFinger, false);
    // Three keys forming a chord are that chord, not a one-finger shape
    // on the highest key (C-E-G is C, not G7).
    assert_eq!(sf(&[C, C + 4, C + 7]), chord(0, ChordType::Major));
    assert_eq!(sf(&[C, C + 3, C + 7]), chord(0, ChordType::Minor));
    assert_eq!(sf(&[C + 4, C + 7, C + 12]), chord(0, ChordType::Major));
    // Only full triads: C-E-Bb is the one-finger shape on Bb (Bb7).
    assert_eq!(sf(&[C, C + 4, C + 10]), chord(10, ChordType::Seventh));
    // Shapes that form no chord stay one-finger shapes.
    assert_eq!(sf(&[C - 3, C - 2, C]), chord(0, ChordType::Minor7));
}

#[test]
fn single_finger_is_the_default_mode() {
    assert_eq!(
        fk_model::config::ArrangerConfig::default().chord_mode,
        ChordMode::SingleFinger
    );
}

#[test]
fn r8_single_finger_keeps_its_minor_seventh_shapes() {
    let sf = |list: &[u8]| recognize(keys(list), ChordMode::SingleFinger, false);
    // Root + nearest white + nearest black below, on every root.
    for root in 0..12u8 {
        let k = C + root;
        let white = (1..12)
            .map(|d| k - d)
            .find(|n| !matches!(n % 12, 1 | 3 | 6 | 8 | 10))
            .unwrap();
        let black = (1..12)
            .map(|d| k - d)
            .find(|n| matches!(n % 12, 1 | 3 | 6 | 8 | 10))
            .unwrap();
        assert_eq!(
            sf(&[white, black, k]),
            chord(root, ChordType::Minor7),
            "root {root}"
        );
    }
    // Only full triads take the chord reading: G-A-C is still C7.
    assert_eq!(sf(&[C - 5, C - 3, C]), chord(0, ChordType::Seventh));
    assert_eq!(sf(&[C - 10, C - 5, C]), chord(0, ChordType::Seventh)); // D-G-C
}
