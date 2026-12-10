//! Keyboard zones and parts (spec §3.2, rules R1–R3). Allocation-free: the
//! render routes every live note through [`KeyboardRouter`].

use crate::note::KeySet;

/// A part the player plays live.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyboardPart {
    Right1,
    Right2,
    Right3,
    Left,
}

impl KeyboardPart {
    pub const ALL: [KeyboardPart; 4] = [Self::Right1, Self::Right2, Self::Right3, Self::Left];

    const fn bit(self) -> u8 {
        match self {
            Self::Right1 => 1,
            Self::Right2 => 2,
            Self::Right3 => 4,
            Self::Left => 8,
        }
    }
}

/// A set of keyboard parts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PartsMask(u8);

impl PartsMask {
    pub fn insert(&mut self, part: KeyboardPart) {
        self.0 |= part.bit();
    }

    pub fn remove(&mut self, part: KeyboardPart) {
        self.0 &= !part.bit();
    }

    pub fn contains(self, part: KeyboardPart) -> bool {
        self.0 & part.bit() != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn iter(self) -> impl Iterator<Item = KeyboardPart> {
        KeyboardPart::ALL
            .into_iter()
            .filter(move |p| self.contains(*p))
    }

    fn union(self, other: PartsMask) -> PartsMask {
        PartsMask(self.0 | other.0)
    }

    /// The right-hand parts of this set, with Right 1 always included.
    fn right(self) -> PartsMask {
        let mut m = PartsMask(self.0 & !KeyboardPart::Left.bit());
        m.insert(KeyboardPart::Right1);
        m
    }
}

/// The zone settings in force when a key goes down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneSettings {
    /// Lowest key of the right-hand zone.
    pub split_point: u8,
    /// The left zone feeds chord recognition.
    pub accompaniment: bool,
    /// The parts switched on; Right 1 is always treated as on.
    pub enabled: PartsMask,
}

impl ZoneSettings {
    /// Split at `split_point`, accompaniment on, Right 1 alone.
    pub fn new(split_point: u8) -> ZoneSettings {
        let mut enabled = PartsMask::default();
        enabled.insert(KeyboardPart::Right1);
        ZoneSettings {
            split_point,
            accompaniment: true,
            enabled,
        }
    }

    /// R1, R2: the parts a key sounds, and whether it feeds chords. In
    /// full-keyboard mode with the accompaniment on, the split is ignored:
    /// every key sounds the right parts and feeds chords (R9).
    fn route(&self, key: u8, full_keyboard: bool) -> (PartsMask, bool) {
        if full_keyboard && self.accompaniment {
            return (self.enabled.right(), true);
        }
        if key >= self.split_point {
            return (self.enabled.right(), false);
        }
        let mut parts = PartsMask::default();
        if self.enabled.contains(KeyboardPart::Left) {
            parts.insert(KeyboardPart::Left);
        } else if !self.accompaniment {
            parts = self.enabled.right();
        }
        (parts, self.accompaniment)
    }
}

/// Remembers, for every held key, the parts its note-on reached, so the
/// note-off reaches the same parts whatever changed in between (R3).
#[derive(Clone, Debug)]
pub struct KeyboardRouter {
    held: [PartsMask; 128],
    chord_keys: KeySet,
}

impl Default for KeyboardRouter {
    fn default() -> Self {
        Self {
            held: [PartsMask::default(); 128],
            chord_keys: KeySet::default(),
        }
    }
}

impl KeyboardRouter {
    /// Routes a key press; returns the parts that sound it. A key pressed
    /// again while held adds to the parts it already reached.
    pub fn note_on(&mut self, key: u8, zones: &ZoneSettings) -> PartsMask {
        self.note_on_mode(key, zones, false)
    }

    /// [`note_on`](Self::note_on), in full-keyboard mode when
    /// `full_keyboard` (R9).
    pub fn note_on_mode(
        &mut self,
        key: u8,
        zones: &ZoneSettings,
        full_keyboard: bool,
    ) -> PartsMask {
        let Some(slot) = self.held.get_mut(usize::from(key)) else {
            return PartsMask::default();
        };
        let (parts, chord) = zones.route(key, full_keyboard);
        *slot = slot.union(parts);
        if chord {
            self.chord_keys.insert(key);
        }
        parts
    }

    /// Routes a key release to every part its note-on reached, and forgets
    /// the key.
    pub fn note_off(&mut self, key: u8) -> PartsMask {
        self.chord_keys.remove(key);
        self.held
            .get_mut(usize::from(key))
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// The keys held in the chord zone.
    pub fn chord_keys(&self) -> KeySet {
        self.chord_keys
    }

    /// Forgets every held key (panic, R27).
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}
