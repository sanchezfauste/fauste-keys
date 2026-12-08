use assert_no_alloc::assert_no_alloc;
use fk_model::chord::{Chord, ChordType};
use fk_model::note::{KeySet, PitchClass};

#[test]
fn keyset_insert_remove_lowest_highest() {
    let mut k = KeySet::default();
    assert!(k.is_empty());
    k.insert(60);
    k.insert(48);
    k.insert(100);
    assert_eq!(k.len(), 3);
    assert_eq!(k.lowest(), Some(48));
    assert_eq!(k.highest(), Some(100));
    k.remove(48);
    assert!(!k.contains(48));
    assert_eq!(k.lowest(), Some(60));
}

#[test]
fn keyset_ignores_keys_above_127() {
    let mut k = KeySet::default();
    k.insert(128);
    k.insert(255);
    assert!(k.is_empty());
    assert!(!k.contains(200));
}

#[test]
fn keyset_pitch_classes_folds_octaves() {
    let mut k = KeySet::default();
    for key in [60, 72, 64] {
        k.insert(key);
    }
    assert_eq!(k.pitch_classes(), 0b1_0001);
}

#[test]
fn keyset_split_halves() {
    let mut k = KeySet::default();
    for key in [40, 53, 54, 70] {
        k.insert(key);
    }
    let low: Vec<u8> = k.below(54).iter().collect();
    let high: Vec<u8> = k.at_or_above(54).iter().collect();
    assert_eq!(low, vec![40, 53]);
    assert_eq!(high, vec![54, 70]);
}

#[test]
fn chord_types_have_34_entries_in_spec_order() {
    assert_eq!(ChordType::ALL.len(), 34);
    assert_eq!(ChordType::ALL[0], ChordType::Major);
    assert_eq!(ChordType::ALL[18], ChordType::Dim7);
    assert_eq!(ChordType::ALL[33], ChordType::OnePlusTwoFive);
}

#[test]
fn every_chord_type_contains_its_root() {
    for kind in ChordType::ALL {
        assert_eq!(kind.intervals() & 1, 1, "{kind:?}");
    }
    assert_eq!(ChordType::Seventh.intervals(), 0b100_1001_0001);
    assert!(ChordType::Seventh.optional_fifth());
    assert!(!ChordType::Dim.optional_fifth());
}

#[test]
fn chord_transposed_wraps() {
    let b = Chord {
        root: PitchClass::new(11),
        kind: ChordType::Major,
        bass: Some(PitchClass::new(4)),
    };
    let t = b.transposed(2);
    assert_eq!(t.root, PitchClass::new(1));
    assert_eq!(t.kind, ChordType::Major);
    assert_eq!(t.bass, Some(PitchClass::new(6)));
    let d = Chord {
        root: PitchClass::new(0),
        kind: ChordType::Minor,
        bass: Some(PitchClass::new(4)),
    }
    .transposed(10);
    assert_eq!(d.bass, Some(PitchClass::new(2)));
    assert_eq!(b.transposed(-12), b);
}

#[test]
fn keyset_ops_do_not_allocate() {
    let mut k = KeySet::default();
    assert_no_alloc(|| {
        k.insert(60);
        k.insert(67);
        let mut sum = 0u32;
        for key in k.iter() {
            sum += u32::from(key);
        }
        assert_eq!(sum, 127);
        assert_eq!(k.pitch_classes(), 0b1000_0001);
        let _ = k.below(64).lowest();
    });
}
