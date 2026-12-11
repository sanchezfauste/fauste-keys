//! Phrase pads (Phase 5 design §5.4): how a phrase written in C major
//! follows the held chord (R38). Pure and allocation-free.

use crate::chord::Chord;

/// `key` of a phrase written in C major, played over `chord` (R38): moved
/// by the chord root (up to F# upwards, from G downwards), with the major
/// third (E) and the sixth (A) lowered a semitone for a minor chord.
/// Without a chord the phrase plays as written.
pub fn pad_key(key: u8, chord: Option<Chord>) -> u8 {
    let Some(chord) = chord else {
        return key;
    };
    let intervals = chord.kind.intervals();
    let minor = intervals & (1 << 3) != 0 && intervals & (1 << 4) == 0;
    let mut k = i16::from(key);
    if minor && matches!(key % 12, 4 | 9) {
        k -= 1;
    }
    let root = i16::from(chord.root.get());
    let shift = if root <= 6 { root } else { root - 12 };
    (k + shift).clamp(0, 127) as u8
}
