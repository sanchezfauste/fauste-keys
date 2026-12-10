//! Harmony and echo (Phase 5 design §5.3, R35–R37).

use assert_no_alloc::assert_no_alloc;
use fk_model::chord::{Chord, ChordType};
use fk_model::config::Config;
use fk_model::harmony::{
    EchoValue, HarmonyType, echo_frames, echo_velocity, harmony_notes, harmony_velocity,
};
use fk_model::note::PitchClass;

fn c_major() -> Chord {
    Chord {
        root: PitchClass::new(0),
        kind: ChordType::Major,
        bass: None,
    }
}

fn notes(melody: u8, chord: Chord, kind: HarmonyType) -> Vec<u8> {
    harmony_notes(melody, chord, kind).iter().collect()
}

#[test]
fn r35_duet_adds_the_nearest_chord_tone_below() {
    // E5 over C: C5 below it (not E, the melody's own).
    assert_eq!(notes(76, c_major(), HarmonyType::Duet), vec![72]);
    // D5, not a chord tone: C5.
    assert_eq!(notes(74, c_major(), HarmonyType::Duet), vec![72]);
    // C5 over C: G4.
    assert_eq!(notes(72, c_major(), HarmonyType::Duet), vec![67]);
}

#[test]
fn r35_trio_adds_two_other_chord_tones_below() {
    // E5 over C: C5 and G4.
    assert_eq!(notes(76, c_major(), HarmonyType::Trio), vec![72, 67]);
    // G5 over C7: the two nearest below are E5 and C5.
    let c7 = Chord {
        kind: ChordType::Seventh,
        ..c_major()
    };
    assert_eq!(notes(79, c7, HarmonyType::Trio), vec![76, 72]);
    // C5 over C5 (root and fifth): G4 only, never C4, the melody's.
    let power = Chord {
        kind: ChordType::OnePlusFive,
        ..c_major()
    };
    assert_eq!(notes(72, power, HarmonyType::Trio), vec![67]);
}

#[test]
fn r35_block_closes_the_chord_under_the_melody() {
    // G5 over C7: Bb is above; E5, C5 and Bb4 within the octave below.
    let c7 = Chord {
        kind: ChordType::Seventh,
        ..c_major()
    };
    assert_eq!(notes(79, c7, HarmonyType::Block), vec![76, 72, 70]);
    assert_eq!(notes(76, c_major(), HarmonyType::Block), vec![72, 67]);
}

#[test]
fn r35_octave_doubles_below() {
    assert_eq!(notes(76, c_major(), HarmonyType::Octave), vec![64]);
    assert!(notes(5, c_major(), HarmonyType::Octave).is_empty());
}

#[test]
fn r35_echo_adds_no_notes() {
    assert!(notes(76, c_major(), HarmonyType::Echo).is_empty());
}

#[test]
fn r35_nothing_below_the_lowest_key() {
    assert!(notes(0, c_major(), HarmonyType::Duet).is_empty());
    assert_eq!(notes(4, c_major(), HarmonyType::Block), vec![0]);
}

#[test]
fn r35_harmony_is_allocation_free_and_softer() {
    assert_no_alloc(|| {
        let n = harmony_notes(76, c_major(), HarmonyType::Block);
        assert_eq!(n.iter().count(), 2);
    });
    assert_eq!(harmony_velocity(100, 80), 80);
    assert_eq!(harmony_velocity(100, 0), 1);
    assert_eq!(harmony_velocity(127, 100), 127);
}

#[test]
fn r36_echo_repeats_softer_one_value_apart() {
    assert_eq!(echo_velocity(100), 70);
    assert_eq!(echo_velocity(1), 1);
    // 120 BPM at 48 kHz: a beat is 24,000 frames.
    assert_eq!(echo_frames(48_000, 12_000, EchoValue::Quarter), 24_000);
    assert_eq!(echo_frames(48_000, 12_000, EchoValue::Eighth), 12_000);
    assert_eq!(echo_frames(48_000, 12_000, EchoValue::TripletEighth), 8_000);
    assert_eq!(echo_frames(48_000, 12_000, EchoValue::Sixteenth), 6_000);
    assert!(echo_frames(48_000, 0, EchoValue::Eighth) > 0);
}

#[test]
fn harmony_settings_default_and_clamp() {
    let mut c = Config::default();
    let h = &c.arranger.harmony;
    assert!(!h.enabled);
    assert_eq!(h.kind, HarmonyType::Duet);
    assert_eq!((h.volume, h.echo_repeats), (80, 3));
    assert_eq!(h.echo_value, EchoValue::Eighth);
    c.arranger.harmony.volume = 200;
    c.arranger.harmony.echo_repeats = 0;
    let w = c.validate();
    assert_eq!(c.arranger.harmony.volume, 100);
    assert_eq!(c.arranger.harmony.echo_repeats, 1);
    assert_eq!(w.len(), 2);
}
