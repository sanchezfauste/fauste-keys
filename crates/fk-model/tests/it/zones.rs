use assert_no_alloc::assert_no_alloc;
use fk_model::touch::VelocityCurve;
use fk_model::zones::{KeyboardPart, KeyboardRouter, PartsMask, ZoneSettings};

fn parts(list: &[KeyboardPart]) -> PartsMask {
    let mut m = PartsMask::default();
    for p in list {
        m.insert(*p);
    }
    m
}

fn zones(split: u8, accompaniment: bool, enabled: &[KeyboardPart]) -> ZoneSettings {
    ZoneSettings {
        split_point: split,
        accompaniment,
        enabled: parts(enabled),
    }
}

use KeyboardPart::{Left, Right1, Right2};

#[test]
fn r5_curves_map_endpoints() {
    let table = VelocityCurve::Table((0..128u8).map(|v| 127 - v.min(126)).collect());
    for curve in [
        VelocityCurve::Soft,
        VelocityCurve::Normal,
        VelocityCurve::Hard,
    ] {
        assert_eq!(curve.apply(0), 0);
        assert_eq!(curve.apply(127), 127);
    }
    assert_eq!(VelocityCurve::Soft.apply(64), 84);
    assert_eq!(VelocityCurve::Hard.apply(64), 42);
    assert_eq!(VelocityCurve::Normal.apply(64), 64);
    assert_eq!(VelocityCurve::Fixed(100).apply(5), 100);
    assert_eq!(VelocityCurve::Fixed(100).apply(0), 0);
    assert_eq!(table.apply(1), 126);
}

#[test]
fn r5_nonzero_never_maps_to_zero() {
    let zeros = VelocityCurve::Table(vec![0; 128]);
    for curve in [
        VelocityCurve::Soft,
        VelocityCurve::Normal,
        VelocityCurve::Hard,
        VelocityCurve::Fixed(1),
        zeros,
    ] {
        for v in 1..=127u8 {
            assert!(curve.apply(v) >= 1, "{curve:?} {v}");
            assert!(curve.apply(v) <= 127);
        }
    }
}

#[test]
fn r1_keys_above_split_play_right_parts() {
    let mut r = KeyboardRouter::default();
    let z = zones(54, true, &[Right1, Right2]);
    assert_eq!(r.note_on(60, &z), parts(&[Right1, Right2]));
    assert!(r.chord_keys().is_empty());
}

#[test]
fn r2_left_zone_feeds_chords_when_accompaniment_on() {
    let mut r = KeyboardRouter::default();
    let z = zones(54, true, &[Right1]);
    assert!(r.note_on(48, &z).is_empty());
    assert!(r.chord_keys().contains(48));
    let z_left = zones(54, true, &[Right1, Left]);
    assert_eq!(r.note_on(50, &z_left), parts(&[Left]));
    assert!(r.chord_keys().contains(50));
    r.note_off(48);
    assert!(!r.chord_keys().contains(48));
}

#[test]
fn r2_without_accompaniment_whole_keyboard_plays_right() {
    let mut r = KeyboardRouter::default();
    assert_eq!(r.note_on(30, &zones(54, false, &[])), parts(&[Right1]));
    assert!(r.chord_keys().is_empty());
    assert_eq!(
        r.note_on(31, &zones(54, false, &[Right1, Left])),
        parts(&[Left])
    );
}

#[test]
fn r3_note_off_follows_note_on_parts_after_split_change() {
    let mut r = KeyboardRouter::default();
    assert_eq!(
        r.note_on(60, &zones(54, true, &[Right1, Left])),
        parts(&[Right1])
    );
    // The split moves above the held key: the note-off still goes to Right 1.
    let _ = zones(70, true, &[Right1, Left]);
    assert_eq!(r.note_off(60), parts(&[Right1]));
    assert!(r.note_off(60).is_empty());
}

#[test]
fn router_never_double_counts_a_retriggered_key() {
    let mut r = KeyboardRouter::default();
    r.note_on(60, &zones(54, true, &[Right1]));
    r.note_on(60, &zones(54, true, &[Right1, Right2]));
    assert_eq!(r.note_off(60), parts(&[Right1, Right2]));
    assert!(r.note_off(60).is_empty());
}

#[test]
fn router_clear_forgets_everything() {
    let mut r = KeyboardRouter::default();
    r.note_on(40, &zones(54, true, &[Right1]));
    r.note_on(70, &zones(54, true, &[Right1]));
    r.clear();
    assert!(r.chord_keys().is_empty());
    assert!(r.note_off(70).is_empty());
}

#[test]
fn router_ignores_keys_above_127() {
    let mut r = KeyboardRouter::default();
    assert!(r.note_on(200, &zones(54, true, &[Right1])).is_empty());
    assert!(r.note_off(200).is_empty());
}

#[test]
fn router_does_not_allocate() {
    let mut r = KeyboardRouter::default();
    let z = zones(54, true, &[Right1, Left]);
    let curve = VelocityCurve::Soft;
    assert_no_alloc(|| {
        let _ = curve.apply(90);
        let _ = r.note_on(40, &z);
        let _ = r.note_on(70, &z);
        let _ = r.note_off(40);
        let _ = r.chord_keys();
        for p in r.note_off(70).iter() {
            let _ = p;
        }
    });
}

#[test]
fn a_part_can_be_switched_off() {
    let mut m = PartsMask::default();
    m.insert(KeyboardPart::Right2);
    m.insert(KeyboardPart::Left);
    m.remove(KeyboardPart::Left);
    assert!(m.contains(KeyboardPart::Right2));
    assert!(!m.contains(KeyboardPart::Left));
}

#[test]
fn r9_full_keyboard_routes_every_key_to_right_and_chords() {
    let z = zones(54, true, &[Right1, Right2, Left]);
    let mut r = KeyboardRouter::default();
    assert_eq!(r.note_on_mode(36, &z, true), parts(&[Right1, Right2]));
    assert_eq!(r.note_on_mode(72, &z, true), parts(&[Right1, Right2]));
    assert_eq!(r.chord_keys().len(), 2);
    assert_eq!(r.note_off(72), parts(&[Right1, Right2]));
    assert_eq!(r.chord_keys().len(), 1);
}

#[test]
fn r9_full_keyboard_without_accompaniment_splits() {
    let z = zones(54, false, &[Right1, Left]);
    let mut r = KeyboardRouter::default();
    assert_eq!(r.note_on_mode(36, &z, true), parts(&[Left]));
    assert_eq!(r.note_on_mode(72, &z, true), parts(&[Right1]));
    assert!(r.chord_keys().is_empty());
}
