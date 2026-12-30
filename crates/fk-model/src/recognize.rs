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
/// `FullKeyboard` reads as `Fingered` but needs three pitch classes, so
/// melody notes and intervals never change the chord (R9). An empty set
/// gives `NoChange`; left hold and sync stop are the caller's (R11).
pub fn recognize(keys: KeySet, mode: ChordMode, bass_inversion: bool) -> Recognition {
    let chord = match mode {
        // Three keys that form a full triad are that chord (R8), as on
        // common arrangers; other shapes are one-finger shapes.
        ChordMode::SingleFinger if keys.len() <= 3 => {
            full_triad(keys).or_else(|| single_finger(keys))
        }
        ChordMode::FullKeyboard if keys.pitch_classes().count_ones() < 3 => None,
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

/// R8: three pitch classes forming a major, minor, augmented or
/// diminished triad exactly (no fifth left out, no added note), so the
/// one-finger shapes for seventh and minor seventh keep their meaning.
fn full_triad(keys: KeySet) -> Option<Chord> {
    let pcs = keys.pitch_classes();
    if pcs.count_ones() != 3 {
        return None;
    }
    let lowest = PitchClass::of_key(keys.lowest()?).get();
    let triads = [
        ChordType::Major,
        ChordType::Minor,
        ChordType::Aug,
        ChordType::Dim,
    ];
    let fits = |root: u8| {
        triads
            .into_iter()
            .find(|t| t.intervals() == relative(pcs, root) && pcs & (1 << root) != 0)
    };
    // The lowest key's pitch class first (an augmented triad fits three
    // roots), then the lowest root.
    std::iter::once(lowest)
        .chain(0..12)
        .find_map(|root| fits(root).map(|t| major(PitchClass::new(root), t)))
}

/// Whether `keys` make a chord there is nothing to wait for (R81).
pub fn is_full_triad(keys: KeySet) -> bool {
    full_triad(keys).is_some()
}

/// `pcs` (bit n = pitch class n) seen from `root`: bit 0 is the root.
fn relative(pcs: u16, root: u8) -> u16 {
    ((pcs >> root) | (pcs << (12 - root))) & ALL_PITCH_CLASSES
}

fn without_fifth(rel: u16, kind: ChordType) -> bool {
    let full = kind.intervals();
    kind.optional_fifth() && full & FIFTH != 0 && rel == full & !FIFTH
}

/// How a chord type must match the held pitch classes.
#[derive(Clone, Copy)]
enum Fit {
    Exact,
    FifthOmitted,
}

/// The first chord type, in dictionary order, that `pcs` forms on `root`
/// with the given fit.
fn type_on(pcs: u16, root: u8, fit: Fit) -> Option<ChordType> {
    if pcs & (1 << root) == 0 {
        return None;
    }
    let rel = relative(pcs, root);
    ChordType::ALL.into_iter().find(|kind| match fit {
        Fit::Exact => kind.intervals() == rel,
        Fit::FifthOmitted => without_fifth(rel, *kind),
    })
}

/// The best root for `fit`: the lowest key's pitch class when it works,
/// else the earliest type in dictionary order, ties by the lowest root.
fn best(pcs: u16, bass_root: u8, fit: Fit) -> Option<Chord> {
    if let Some(kind) = type_on(pcs, bass_root, fit) {
        return Some(major(PitchClass::new(bass_root), kind));
    }
    let mut best: Option<(usize, u8, ChordType)> = None;
    for root in 0..12u8 {
        if let Some(kind) = type_on(pcs, root, fit) {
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

/// R7: a single key is major; one pitch class in several octaves is 1+8.
/// Otherwise an exact match always beats one that needs the optional fifth
/// left out (so F-A-D is D minor, not F6 without its fifth, and 7aug is not
/// 7(b13) without its fifth); within each fit the lowest key's pitch class
/// is preferred as root, then dictionary order, then the lowest root.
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
    best(pcs, bass_root, Fit::Exact).or_else(|| best(pcs, bass_root, Fit::FifthOmitted))
}

/// Full-keyboard recognition (R9) when a window ends: `held` are every
/// held key, `fresh` the keys that went down in the window. Fewer than
/// three new pitch classes keep the chord, so a melody note over a held
/// chord never turns it into an added-note chord.
pub fn recognize_full(held: KeySet, fresh: KeySet, bass_inversion: bool) -> Recognition {
    if fresh.pitch_classes().count_ones() < 3 {
        return Recognition::NoChange;
    }
    recognize(held, ChordMode::FullKeyboard, bass_inversion)
}

/// The full-keyboard recognition window (R9), counted in frames: each
/// key-down restarts it and adds its key; it fires once, with the keys
/// that went down, when no key has gone down for its length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChordWindow {
    remaining: Option<u32>,
    fresh: KeySet,
    age: u32,
    /// Its keys were read already (R81).
    settled: bool,
}

impl ChordWindow {
    /// `key` went down: the window ends `frames` from now.
    pub fn key_down(&mut self, key: u8, frames: u32) {
        self.remaining = Some(frames);
        self.settled = false;
        self.fresh.insert(key);
    }

    /// Ends a pending window now: the keys that went down in it, if one
    /// was pending.
    pub fn flush(&mut self) -> Option<KeySet> {
        let fresh = self.unread().then_some(self.fresh);
        self.cancel();
        fresh
    }

    /// Forgets a pending window (every key released, R11).
    pub fn cancel(&mut self) {
        *self = Self::default();
    }

    /// The keys so far were read before the window ended: unless another key
    /// comes, there is nothing left to read.
    pub fn settle(&mut self) {
        self.settled = true;
    }

    /// Whether keys wait to be read.
    pub fn unread(&self) -> bool {
        self.pending() && !self.settled
    }

    /// Frames since the first key of the pending window went down.
    pub fn age(&self) -> u32 {
        self.age
    }

    /// The keys that went down in the pending window.
    pub fn fresh(&self) -> KeySet {
        self.fresh
    }

    pub fn pending(&self) -> bool {
        self.remaining.is_some()
    }

    /// Counts `frames` of time; the keys that went down, once, when the
    /// window has elapsed.
    pub fn advance(&mut self, frames: u32) -> Option<KeySet> {
        match self.remaining {
            Some(left) if left <= frames => self.flush(),
            Some(left) => {
                self.remaining = Some(left - frames);
                self.age = self.age.saturating_add(frames);
                None
            }
            None => None,
        }
    }
}
