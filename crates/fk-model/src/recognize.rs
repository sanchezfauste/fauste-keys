//! Chord recognition (spec §3.3, rules R6–R8 and R10). Pure and
//! allocation-free: the render calls it on the audio thread.

use crate::chord::{Chord, ChordType};
use crate::config::ChordMode;
use crate::note::{KeySet, PitchClass};

/// A perfect fifth above the root, as an interval bit.
const FIFTH: u16 = 1 << 7;
const ALL_PITCH_CLASSES: u16 = 0x0FFF;

/// The outcome of reading the chord-zone keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recognition {
    Chord(Chord),
    /// No chord matches (or no key is held): the previous chord stays.
    NoChange,
}

/// Reads a chord from the held chord-zone keys.
///
/// `FullKeyboard` behaves as `Fingered` until Phase 5. An empty set gives
/// `NoChange`; left hold and sync stop are the caller's (R11).
pub fn recognize(keys: KeySet, mode: ChordMode, bass_inversion: bool) -> Recognition {
    let chord = match mode {
        ChordMode::SingleFinger if keys.len() <= 3 => single_finger(keys),
        _ => fingered(keys),
    };
    match chord {
        Some(mut c) => {
            if bass_inversion && mode != ChordMode::SingleFinger {
                c.bass = keys
                    .lowest()
                    .map(PitchClass::of_key)
                    .filter(|bass| *bass != c.root);
            }
            Recognition::Chord(c)
        }
        None => Recognition::NoChange,
    }
}

fn major(root: PitchClass, kind: ChordType) -> Chord {
    Chord {
        root,
        kind,
        bass: None,
    }
}

/// R8: the highest key is the root; a white key below adds the seventh, a
/// black key below makes it minor, both make it minor seventh.
fn single_finger(keys: KeySet) -> Option<Chord> {
    let root_key = keys.highest()?;
    let root = PitchClass::of_key(root_key);
    let (mut white, mut black) = (false, false);
    for key in keys.iter().filter(|k| *k < root_key) {
        if matches!(key % 12, 1 | 3 | 6 | 8 | 10) {
            black = true;
        } else {
            white = true;
        }
    }
    let kind = match (white, black) {
        (false, false) => ChordType::Major,
        (true, false) => ChordType::Seventh,
        (false, true) => ChordType::Minor,
        (true, true) => ChordType::Minor7,
    };
    Some(major(root, kind))
}

/// `pcs` (bit n = pitch class n) seen from `root`: bit 0 is the root.
fn relative(pcs: u16, root: u8) -> u16 {
    ((pcs >> root) | (pcs << (12 - root))) & ALL_PITCH_CLASSES
}

fn without_fifth(rel: u16, kind: ChordType) -> bool {
    let full = kind.intervals();
    kind.optional_fifth() && full & FIFTH != 0 && rel == full & !FIFTH
}

/// The chord type `pcs` forms on `root`: an exact match first (so 7aug is
/// not read as 7(b13) without its fifth), else the first type, in
/// dictionary order, that matches with its optional fifth left out.
fn type_on(pcs: u16, root: u8) -> Option<ChordType> {
    if pcs & (1 << root) == 0 {
        return None;
    }
    let rel = relative(pcs, root);
    ChordType::ALL
        .into_iter()
        .find(|kind| kind.intervals() == rel)
        .or_else(|| {
            ChordType::ALL
                .into_iter()
                .find(|kind| without_fifth(rel, *kind))
        })
}

/// R7: a single key is major; one pitch class in several octaves is 1+8;
/// otherwise the match whose root is the lowest key wins, else the earliest
/// type in dictionary order, ties broken by the lowest root. An exact match
/// always beats one that needs the fifth left out (`type_on`).
fn fingered(keys: KeySet) -> Option<Chord> {
    let lowest = keys.lowest()?;
    let pcs = keys.pitch_classes();
    if keys.len() == 1 {
        return Some(major(PitchClass::of_key(lowest), ChordType::Major));
    }
    if pcs.count_ones() == 1 {
        return Some(major(PitchClass::of_key(lowest), ChordType::OnePlusEight));
    }
    let bass_root = lowest % 12;
    if let Some(kind) = type_on(pcs, bass_root) {
        return Some(major(PitchClass::new(bass_root), kind));
    }
    let mut best: Option<(usize, u8, ChordType)> = None;
    for root in 0..12u8 {
        if let Some(kind) = type_on(pcs, root) {
            let rank = ChordType::ALL
                .iter()
                .position(|k| *k == kind)
                .unwrap_or(usize::MAX);
            if best.is_none_or(|(r, _, _)| rank < r) {
                best = Some((rank, root, kind));
            }
        }
    }
    best.map(|(_, root, kind)| major(PitchClass::new(root), kind))
}
