//! Harmony and echo on Right 1's melody (Phase 5 design §5.3, R35–R37).
//! Pure and allocation-free: the render calls these per key.

use serde::{Deserialize, Serialize};

use crate::chord::Chord;

/// What the harmony adds to each melody note (R35).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HarmonyType {
    /// The nearest chord tone below.
    #[default]
    Duet,
    /// The two nearest chord tones below, neither the melody's.
    Trio,
    /// Every chord tone within the octave below, at most three.
    Block,
    /// The melody an octave down.
    Octave,
    /// No added notes: each melody note repeats (R36).
    Echo,
}

impl HarmonyType {
    pub const ALL: [HarmonyType; 5] = [
        HarmonyType::Duet,
        HarmonyType::Trio,
        HarmonyType::Block,
        HarmonyType::Octave,
        HarmonyType::Echo,
    ];
}

/// How far apart echo repeats are (R36).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EchoValue {
    Quarter,
    #[default]
    Eighth,
    TripletEighth,
    Sixteenth,
}

impl EchoValue {
    pub const ALL: [EchoValue; 4] = [
        EchoValue::Quarter,
        EchoValue::Eighth,
        EchoValue::TripletEighth,
        EchoValue::Sixteenth,
    ];

    /// Repeats per beat.
    pub const fn per_beat(self) -> u32 {
        match self {
            EchoValue::Quarter => 1,
            EchoValue::Eighth => 2,
            EchoValue::TripletEighth => 3,
            EchoValue::Sixteenth => 4,
        }
    }
}

/// The keys a harmony adds, nearest first: at most three.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HarmonyNotes {
    keys: [u8; 3],
    len: u8,
}

impl HarmonyNotes {
    fn push(&mut self, key: u8) {
        if let Some(slot) = self.keys.get_mut(usize::from(self.len)) {
            *slot = key;
            self.len += 1;
        }
    }

    fn full(&self) -> bool {
        usize::from(self.len) >= self.keys.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = u8> + '_ {
        self.keys.iter().take(usize::from(self.len)).copied()
    }
}

fn is_tone(key: u8, chord: Chord) -> bool {
    let interval = (key % 12 + 12 - chord.root.get()) % 12;
    chord.kind.intervals() & (1 << interval) != 0
}

/// The keys `kind` adds under `melody` over `chord` (R35).
pub fn harmony_notes(melody: u8, chord: Chord, kind: HarmonyType) -> HarmonyNotes {
    let mut out = HarmonyNotes::default();
    let below = (1..=11u8).filter_map(|d| melody.checked_sub(d));
    match kind {
        HarmonyType::Duet => {
            if let Some(k) = below.clone().find(|k| is_tone(*k, chord)) {
                out.push(k);
            }
        }
        HarmonyType::Trio => {
            // Two octaves down at most: the second tone can lie below the
            // octave when the chord has few tones.
            let mut seen = 1u16 << (melody % 12);
            for k in (1..=23u8).filter_map(|d| melody.checked_sub(d)) {
                let pc = 1u16 << (k % 12);
                if is_tone(k, chord) && seen & pc == 0 {
                    seen |= pc;
                    out.push(k);
                    if usize::from(out.len) == 2 {
                        break;
                    }
                }
            }
        }
        HarmonyType::Block => {
            for k in below.filter(|k| is_tone(*k, chord)) {
                if out.full() {
                    break;
                }
                out.push(k);
            }
        }
        HarmonyType::Octave => {
            if let Some(k) = melody.checked_sub(12) {
                out.push(k);
            }
        }
        HarmonyType::Echo => {}
    }
    out
}

/// A harmony note's velocity: `volume` percent of the melody's, at least 1.
pub fn harmony_velocity(vel: u8, volume: u8) -> u8 {
    (u16::from(vel) * u16::from(volume.min(100)) / 100).clamp(1, 127) as u8
}

/// An echo repeat's velocity: 70 % of the one before, at least 1 (R36).
pub fn echo_velocity(vel: u8) -> u8 {
    (u16::from(vel) * 70 / 100).clamp(1, 127) as u8
}

/// Frames between echo repeats at `tempo` (BPM × 100), never zero (R36).
pub fn echo_frames(rate: u32, tempo: u32, value: EchoValue) -> u32 {
    let per_minute = u64::from(tempo.max(100)) * u64::from(value.per_beat());
    (u64::from(rate) * 6_000 / per_minute).clamp(1, u64::from(u32::MAX)) as u32
}
