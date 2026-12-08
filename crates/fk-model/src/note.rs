//! Keys, key sets and pitch classes.

use serde::{Deserialize, Serialize};

/// A pitch class, 0..=11 with C = 0.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(from = "u8", into = "u8")]
pub struct PitchClass(u8);

impl From<u8> for PitchClass {
    fn from(value: u8) -> Self {
        Self::new(value)
    }
}

impl From<PitchClass> for u8 {
    fn from(pc: PitchClass) -> Self {
        pc.0
    }
}

impl PitchClass {
    /// The pitch class of `value` modulo 12.
    pub const fn new(value: u8) -> Self {
        Self(value % 12)
    }

    /// The pitch class of a MIDI key.
    pub const fn of_key(key: u8) -> Self {
        Self(key % 12)
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    /// This pitch class moved by `semitones`, wrapping around the octave.
    pub const fn transposed(self, semitones: i8) -> Self {
        let v = (self.0 as i16 + semitones as i16).rem_euclid(12);
        Self(v as u8)
    }
}

/// A set of MIDI keys (0..=127). Copyable and allocation-free; keys above
/// 127 are ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct KeySet([u64; 2]);

impl KeySet {
    fn slot(key: u8) -> Option<(usize, u64)> {
        (key <= 127).then(|| (usize::from(key / 64), 1u64 << (key % 64)))
    }

    fn word(&self, i: usize) -> u64 {
        self.0.get(i).copied().unwrap_or(0)
    }

    pub fn insert(&mut self, key: u8) {
        if let Some((i, bit)) = Self::slot(key)
            && let Some(w) = self.0.get_mut(i)
        {
            *w |= bit;
        }
    }

    pub fn remove(&mut self, key: u8) {
        if let Some((i, bit)) = Self::slot(key)
            && let Some(w) = self.0.get_mut(i)
        {
            *w &= !bit;
        }
    }

    pub fn contains(&self, key: u8) -> bool {
        Self::slot(key).is_some_and(|(i, bit)| self.word(i) & bit != 0)
    }

    pub fn is_empty(&self) -> bool {
        self.word(0) == 0 && self.word(1) == 0
    }

    pub fn len(&self) -> u32 {
        self.word(0).count_ones() + self.word(1).count_ones()
    }

    pub fn lowest(&self) -> Option<u8> {
        if self.word(0) != 0 {
            Some(self.word(0).trailing_zeros() as u8)
        } else if self.word(1) != 0 {
            Some(64 + self.word(1).trailing_zeros() as u8)
        } else {
            None
        }
    }

    pub fn highest(&self) -> Option<u8> {
        if self.word(1) != 0 {
            Some(127 - self.word(1).leading_zeros() as u8)
        } else if self.word(0) != 0 {
            Some(63 - self.word(0).leading_zeros() as u8)
        } else {
            None
        }
    }

    /// Bit *n* is set when a key of pitch class *n* is in the set.
    pub fn pitch_classes(&self) -> u16 {
        self.iter().fold(0u16, |m, key| m | 1 << (key % 12))
    }

    /// The keys below `split`.
    pub fn below(&self, split: u8) -> KeySet {
        let mut out = *self;
        for key in split..=127 {
            out.remove(key);
        }
        out
    }

    /// The keys at or above `split`.
    pub fn at_or_above(&self, split: u8) -> KeySet {
        let mut out = *self;
        for key in 0..split.min(128) {
            out.remove(key);
        }
        out
    }

    /// The keys in ascending order, without allocating.
    pub fn iter(&self) -> impl Iterator<Item = u8> + '_ {
        (0u8..=127).filter(|k| self.contains(*k))
    }
}
