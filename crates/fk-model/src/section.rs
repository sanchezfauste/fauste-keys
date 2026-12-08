//! Style sections and their availability (spec §3.4). Allocation-free: the
//! render asks these questions while a style plays.

use serde::{Deserialize, Serialize};

/// A main variation letter, also used for intros, endings and fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Variation {
    A,
    B,
    C,
    D,
}

impl Variation {
    pub const ALL: [Variation; 4] = [Self::A, Self::B, Self::C, Self::D];

    pub const fn index(self) -> u8 {
        self as u8
    }

    pub const fn from_index(i: u8) -> Option<Variation> {
        match i {
            0 => Some(Self::A),
            1 => Some(Self::B),
            2 => Some(Self::C),
            3 => Some(Self::D),
            _ => None,
        }
    }

    /// The next variation, D wrapping to A.
    pub const fn next(self) -> Variation {
        match self {
            Self::A => Self::B,
            Self::B => Self::C,
            Self::C => Self::D,
            Self::D => Self::A,
        }
    }

    pub const fn letter(self) -> char {
        match self {
            Self::A => 'A',
            Self::B => 'B',
            Self::C => 'C',
            Self::D => 'D',
        }
    }

    fn from_letter(b: u8) -> Option<Variation> {
        match b {
            b'A' => Some(Self::A),
            b'B' => Some(Self::B),
            b'C' => Some(Self::C),
            b'D' => Some(Self::D),
            _ => None,
        }
    }
}

/// A section of a style, named as the format's markers name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Section {
    Intro(Variation),
    Main(Variation),
    /// `Fill In <from><to>`: `from == to` is the variation's fill; `BA` is
    /// the break (R21); `AB` is the fill from A to B of older styles.
    Fill {
        from: Variation,
        to: Variation,
    },
    Ending(Variation),
}

/// The break section (R21): `Fill In BA`.
pub const BREAK: Section = Section::Fill {
    from: Variation::B,
    to: Variation::A,
};

impl Section {
    /// Number of distinct sections (`index` is below this).
    pub const COUNT: u8 = 28;

    /// Intro 0–3, Main 4–7, Fill 8 + from·4 + to, Ending 24–27.
    pub const fn index(self) -> u8 {
        match self {
            Self::Intro(v) => v.index(),
            Self::Main(v) => 4 + v.index(),
            Self::Fill { from, to } => 8 + from.index() * 4 + to.index(),
            Self::Ending(v) => 24 + v.index(),
        }
    }

    pub const fn from_index(i: u8) -> Option<Section> {
        let Some(v) = Variation::from_index(i % 4) else {
            return None;
        };
        match i {
            0..=3 => Some(Self::Intro(v)),
            4..=7 => Some(Self::Main(v)),
            8..=23 => match Variation::from_index((i - 8) / 4) {
                Some(from) => Some(Self::Fill { from, to: v }),
                None => None,
            },
            24..=27 => Some(Self::Ending(v)),
            _ => None,
        }
    }

    /// The section a marker names, exactly as the format writes it.
    pub fn from_marker(name: &[u8]) -> Option<Section> {
        match name {
            [b'I', b'n', b't', b'r', b'o', b' ', l] => Variation::from_letter(*l).map(Self::Intro),
            [b'M', b'a', b'i', b'n', b' ', l] => Variation::from_letter(*l).map(Self::Main),
            [b'E', b'n', b'd', b'i', b'n', b'g', b' ', l] => {
                Variation::from_letter(*l).map(Self::Ending)
            }
            [b'F', b'i', b'l', b'l', b' ', b'I', b'n', b' ', f, t] => {
                match (Variation::from_letter(*f), Variation::from_letter(*t)) {
                    (Some(from), Some(to)) => Some(Self::Fill { from, to }),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The marker name of this section.
    pub fn name(self) -> SectionName {
        let mut n = SectionName::default();
        match self {
            Self::Intro(v) => {
                n.push(b"Intro ");
                n.push(&[v.letter() as u8]);
            }
            Self::Main(v) => {
                n.push(b"Main ");
                n.push(&[v.letter() as u8]);
            }
            Self::Fill { from, to } => {
                n.push(b"Fill In ");
                n.push(&[from.letter() as u8, to.letter() as u8]);
            }
            Self::Ending(v) => {
                n.push(b"Ending ");
                n.push(&[v.letter() as u8]);
            }
        }
        n
    }

    pub const fn is_fill(self) -> bool {
        matches!(self, Self::Fill { .. })
    }
}

/// A section's marker name without allocation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SectionName {
    bytes: [u8; 10],
    len: u8,
}

impl SectionName {
    fn push(&mut self, part: &[u8]) {
        for b in part {
            if let Some(slot) = self.bytes.get_mut(usize::from(self.len)) {
                *slot = *b;
                self.len += 1;
            }
        }
    }

    pub fn as_str(&self) -> &str {
        let bytes = self.bytes.get(..usize::from(self.len)).unwrap_or_default();
        std::str::from_utf8(bytes).unwrap_or_default()
    }
}

/// Which sections a style has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SectionSet(u32);

impl SectionSet {
    pub fn insert(&mut self, s: Section) {
        self.0 |= 1 << s.index();
    }

    pub fn contains(self, s: Section) -> bool {
        self.0 & (1 << s.index()) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The main variation that plays when `v` is asked for (R22): `v`, else
    /// the nearest letter below, else the nearest letter above.
    pub fn main_for(self, v: Variation) -> Option<Variation> {
        let has = |x: Variation| self.contains(Section::Main(x));
        if has(v) {
            return Some(v);
        }
        let below = Variation::ALL.into_iter().rev().find(|x| *x < v && has(*x));
        below.or_else(|| Variation::ALL.into_iter().find(|x| *x > v && has(*x)))
    }

    /// The fill that leads to `v` (R20): its own fill, else the first
    /// available of A, B, C, D. The break is never used as a fill.
    pub fn fill_toward(self, v: Variation) -> Option<Section> {
        std::iter::once(v)
            .chain(Variation::ALL)
            .map(|x| Section::Fill { from: x, to: x })
            .find(|s| self.contains(*s))
    }
}
