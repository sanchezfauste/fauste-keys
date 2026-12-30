//! Chord changes in time (R81–R83).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use fk_model::chord::{Chord, ChordType};
use fk_model::config::Config;
use fk_model::note::{KeySet, PitchClass};
use fk_model::recognize::{ChordWindow, is_full_triad};
use fk_model::transpose::{ChannelRules, Retrigger, Rtr, correct};

fn keys(list: &[u8]) -> KeySet {
    let mut s = KeySet::default();
    for k in list {
        s.insert(*k);
    }
    s
}

#[test]
fn r81_only_three_names_that_make_a_triad_are_one() {
    for full in [
        &[36, 40, 43][..],
        &[40, 43, 48],
        &[36, 39, 43],
        &[36, 40, 43, 48],
    ] {
        assert!(is_full_triad(keys(full)), "{full:?}");
    }
    for not in [&[36][..], &[36, 40], &[46, 48, 49], &[36, 40, 43, 46]] {
        assert!(!is_full_triad(keys(not)), "{not:?}");
    }
}

#[test]
fn r83_the_window_knows_how_long_ago_its_first_key_came() {
    let mut w = ChordWindow::default();
    assert_eq!(w.age(), 0);
    w.key_down(36, 100);
    assert!(w.advance(60).is_none());
    w.key_down(40, 100);
    assert!(w.advance(60).is_none());
    assert_eq!((w.age(), w.fresh()), (120, keys(&[36, 40])));
    assert!(w.advance(60).is_some());
    assert_eq!(w.age(), 0);
}

#[test]
fn r83_a_late_note_attacks_again_whatever_its_rule() {
    let chord = |root, kind| Chord {
        root: PitchClass::new(root),
        kind,
        bass: None,
    };
    let rules = ChannelRules::default_for_part(2);
    let to = |rtr, c| {
        let mut n = *rules.rules_for(36);
        n.rtr = rtr;
        correct(36, 36, rules.source_chord, c, &n)
    };
    for rtr in [
        Rtr::Stop,
        Rtr::PitchShift,
        Rtr::PitchShiftToRoot,
        Rtr::Retrigger,
        Rtr::RetriggerToRoot,
        Rtr::NoteGenerator,
    ] {
        assert_eq!(to(rtr, chord(5, ChordType::Major)), Retrigger::Restrike(41));
        assert_eq!(to(rtr, chord(0, ChordType::Minor)), Retrigger::Keep);
    }
}

#[test]
fn late_chord_is_clamped() {
    let mut c = Config::default();
    assert_eq!(c.arranger.late_chord_ms, 80);
    c.arranger.late_chord_ms = 9000;
    let w = c.validate();
    assert_eq!(c.arranger.late_chord_ms, 500);
    assert!(w.iter().any(|w| w.field == "arranger.late_chord_ms"));
}
