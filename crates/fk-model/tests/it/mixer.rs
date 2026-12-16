//! The part mixer (R69, R70).

use fk_model::mixer::{ChannelMix, MixEntry, MixMemory};

fn paths(m: &MixMemory) -> Vec<&str> {
    m.entries().iter().map(|e| e.path.as_str()).collect()
}

#[test]
fn r69_file_volume_passes_without_override() {
    let mut m = ChannelMix::default();
    assert_eq!(m.file_volume(8, 90), 90);
    assert_eq!(m.shown(8), 90);
}

#[test]
fn r69_file_volume_after_override_is_replaced() {
    let mut m = ChannelMix::default();
    assert_eq!(m.set_override(8, Some(40)), 40);
    assert_eq!(m.file_volume(8, 110), 40);
    assert_eq!(m.shown(8), 40);
    assert_eq!(m.set_override(8, None), 110);
    assert_eq!(m.shown(8), 110);
}

#[test]
fn r69_shown_starts_at_the_general_midi_default() {
    let mut m = ChannelMix::default();
    assert_eq!(m.shown(3), 100);
    m.file_volume(3, 70);
    m.set_override(4, Some(20));
    m.new_file();
    assert_eq!(m.shown(3), 100);
    assert_eq!(m.shown(4), 20, "overrides are the conductor's to change");
}

#[test]
fn r69_out_of_range_is_harmless() {
    let mut m = ChannelMix::default();
    assert_eq!(m.set_override(16, Some(5)), 100);
    assert_eq!(m.file_volume(16, 5), 5);
    assert_eq!(m.shown(16), 100);
    assert_eq!(m.set_override(2, Some(200)), 127);
}

#[test]
fn r69_no_allocation() {
    let mut m = ChannelMix::default();
    assert_no_alloc::assert_no_alloc(|| {
        m.set_override(1, Some(3));
        m.file_volume(1, 9);
        m.new_file();
        m.shown(1);
    });
}

#[test]
fn r70_a_file_with_no_override_is_forgotten() {
    let mut m = MixMemory::default();
    m.remember("a", &[None; 8], 10);
    assert!(m.entries().is_empty());
    m.remember("a", &[Some(1)], 10);
    assert_eq!(paths(&m), ["a"]);
    m.remember("a", &[None], 10);
    assert!(m.entries().is_empty());
}

#[test]
fn r70_the_least_recent_goes_first() {
    let mut m = MixMemory::default();
    for p in ["a", "b", "c"] {
        m.remember(p, &[Some(1)], 2);
    }
    assert_eq!(paths(&m), ["b", "c"]);
    assert_eq!(m.recall("b"), Some(vec![Some(1)]));
    assert_eq!(paths(&m), ["c", "b"]);
    assert_eq!(m.recall("a"), None);
}

#[test]
fn r70_limit_zero_keeps_nothing() {
    let mut m = MixMemory::default();
    m.remember("a", &[Some(1)], 0);
    assert!(m.entries().is_empty());
}

#[test]
fn from_entries_keeps_the_later_duplicate_and_the_limit() {
    let e = |p: &str, v: u8| MixEntry {
        path: p.into(),
        volumes: vec![Some(v)],
    };
    let m = MixMemory::from_entries(vec![e("a", 1), e("b", 2), e("a", 3), e("c", 4)], 2);
    assert_eq!(paths(&m), ["a", "c"]);
    assert_eq!(m.entries()[0].volumes, vec![Some(3)]);
}
