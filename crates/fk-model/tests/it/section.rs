use assert_no_alloc::assert_no_alloc;
use fk_model::section::{BREAK, Section, SectionSet, Variation};

use Variation::{A, B, C, D};

fn set(list: &[Section]) -> SectionSet {
    let mut s = SectionSet::default();
    for x in list {
        s.insert(*x);
    }
    s
}

#[test]
fn section_index_round_trips() {
    for i in 0..Section::COUNT {
        let s = Section::from_index(i).unwrap();
        assert_eq!(s.index(), i);
    }
    assert_eq!(Section::from_index(Section::COUNT), None);
}

#[test]
fn markers_parse_exactly() {
    assert_eq!(Section::from_marker(b"Main A"), Some(Section::Main(A)));
    assert_eq!(
        Section::from_marker(b"Fill In BA"),
        Some(Section::Fill { from: B, to: A })
    );
    assert_eq!(Section::from_marker(b"Ending C"), Some(Section::Ending(C)));
    assert_eq!(Section::from_marker(b"Intro D"), Some(Section::Intro(D)));
    for bad in [
        &b"MAIN A"[..],
        b"Break AA",
        b"Triplet",
        b"Main E",
        b"",
        b"Fill In A",
        b"Main A ",
    ] {
        assert_eq!(Section::from_marker(bad), None, "{bad:?}");
    }
    for i in 0..Section::COUNT {
        let s = Section::from_index(i).unwrap();
        let name = s.name();
        assert_eq!(Section::from_marker(name.as_str().as_bytes()), Some(s));
    }
}

#[test]
fn variation_next_cycles() {
    assert_eq!(A.next(), B);
    assert_eq!(D.next(), A);
    assert_eq!(Variation::from_index(2), Some(C));
    assert_eq!(Variation::from_index(4), None);
    assert_eq!(C.letter(), 'C');
}

#[test]
fn r22_missing_main_falls_back_down() {
    let s = set(&[Section::Main(A), Section::Main(B)]);
    assert_eq!(s.main_for(D), Some(B));
    assert_eq!(s.main_for(C), Some(B));
    assert_eq!(s.main_for(A), Some(A));
}

#[test]
fn r22_missing_main_a_falls_back_upward() {
    let s = set(&[Section::Main(C), Section::Main(D)]);
    assert_eq!(s.main_for(A), Some(C));
    assert_eq!(s.main_for(B), Some(C));
    assert_eq!(SectionSet::default().main_for(A), None);
}

#[test]
fn r20_fill_fallback_order() {
    let s = set(&[
        Section::Fill { from: A, to: A },
        Section::Fill { from: C, to: C },
    ]);
    assert_eq!(s.fill_toward(C), Some(Section::Fill { from: C, to: C }));
    assert_eq!(s.fill_toward(D), Some(Section::Fill { from: A, to: A }));
    assert_eq!(s.fill_toward(B), Some(Section::Fill { from: A, to: A }));
    let only_break = set(&[BREAK]);
    assert_eq!(only_break.fill_toward(A), None);
    assert!(SectionSet::default().is_empty());
    assert!(only_break.contains(BREAK));
}

#[test]
fn section_helpers_do_not_allocate() {
    let s = set(&[Section::Main(B), Section::Fill { from: B, to: B }]);
    assert_no_alloc(|| {
        assert_eq!(s.main_for(D), Some(B));
        assert!(s.fill_toward(A).is_some());
        assert_eq!(Section::from_marker(b"Main B"), Some(Section::Main(B)));
        assert_eq!(Section::Main(B).name().as_str(), "Main B");
    });
}
