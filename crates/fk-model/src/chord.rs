//! The chord dictionary (spec §3.3.1) and chords.
//!
//! The variant order is this program's own. The mapping to the bit order of
//! a style file's chord mute masks is a separate table in the style crate.

use serde::{Deserialize, Serialize};

use crate::note::PitchClass;

/// A chord type. Each variant's doc lists its intervals in semitones above
/// the root; `(7)` is a perfect fifth that recognition treats as optional.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChordType {
    /// 0 4 (7)
    Major,
    /// 0 4 (7) 9
    Sixth,
    /// 0 4 (7) 11
    Maj7,
    /// 0 4 6 (7) 11
    Maj7Sharp11,
    /// 0 2 4 (7)
    Add9,
    /// 0 2 4 (7) 11
    Maj7Nine,
    /// 0 2 4 (7) 9
    SixNine,
    /// 0 4 8
    Aug,
    /// 0 3 (7)
    Minor,
    /// 0 3 (7) 9
    Minor6,
    /// 0 3 (7) 10
    Minor7,
    /// 0 3 6 10
    Minor7Flat5,
    /// 0 2 3 (7)
    MinorAdd9,
    /// 0 2 3 (7) 10
    Minor7Nine,
    /// 0 3 5 (7) 10
    Minor7Eleven,
    /// 0 3 (7) 11
    MinorMaj7,
    /// 0 2 3 (7) 11
    MinorMaj7Nine,
    /// 0 3 6
    Dim,
    /// 0 3 6 9
    Dim7,
    /// 0 4 (7) 10
    Seventh,
    /// 0 5 (7) 10
    SevenSus4,
    /// 0 4 6 10
    SevenFlat5,
    /// 0 2 4 (7) 10
    SevenNine,
    /// 0 4 6 (7) 10
    SevenSharp11,
    /// 0 4 (7) 9 10
    SevenThirteen,
    /// 0 1 4 (7) 10
    SevenFlat9,
    /// 0 4 (7) 8 10
    SevenFlat13,
    /// 0 3 4 (7) 10
    SevenSharp9,
    /// 0 4 8 11
    Maj7Aug,
    /// 0 4 8 10
    SevenAug,
    /// 0 (root and its octave)
    OnePlusEight,
    /// 0 7
    OnePlusFive,
    /// 0 5 7
    Sus4,
    /// 0 2 7
    OnePlusTwoFive,
}

const fn mask(intervals: &[u8]) -> u16 {
    let mut m = 0u16;
    let mut rest = intervals;
    while let [first, tail @ ..] = rest {
        m |= 1 << *first;
        rest = tail;
    }
    m
}

impl ChordType {
    /// Every chord type, in declaration order.
    pub const ALL: [ChordType; 34] = [
        Self::Major,
        Self::Sixth,
        Self::Maj7,
        Self::Maj7Sharp11,
        Self::Add9,
        Self::Maj7Nine,
        Self::SixNine,
        Self::Aug,
        Self::Minor,
        Self::Minor6,
        Self::Minor7,
        Self::Minor7Flat5,
        Self::MinorAdd9,
        Self::Minor7Nine,
        Self::Minor7Eleven,
        Self::MinorMaj7,
        Self::MinorMaj7Nine,
        Self::Dim,
        Self::Dim7,
        Self::Seventh,
        Self::SevenSus4,
        Self::SevenFlat5,
        Self::SevenNine,
        Self::SevenSharp11,
        Self::SevenThirteen,
        Self::SevenFlat9,
        Self::SevenFlat13,
        Self::SevenSharp9,
        Self::Maj7Aug,
        Self::SevenAug,
        Self::OnePlusEight,
        Self::OnePlusFive,
        Self::Sus4,
        Self::OnePlusTwoFive,
    ];

    /// The pitch classes of the chord relative to its root (bit 0 = root),
    /// optional fifth included.
    pub const fn intervals(self) -> u16 {
        match self {
            Self::Major => mask(&[0, 4, 7]),
            Self::Sixth => mask(&[0, 4, 7, 9]),
            Self::Maj7 => mask(&[0, 4, 7, 11]),
            Self::Maj7Sharp11 => mask(&[0, 4, 6, 7, 11]),
            Self::Add9 => mask(&[0, 2, 4, 7]),
            Self::Maj7Nine => mask(&[0, 2, 4, 7, 11]),
            Self::SixNine => mask(&[0, 2, 4, 7, 9]),
            Self::Aug => mask(&[0, 4, 8]),
            Self::Minor => mask(&[0, 3, 7]),
            Self::Minor6 => mask(&[0, 3, 7, 9]),
            Self::Minor7 => mask(&[0, 3, 7, 10]),
            Self::Minor7Flat5 => mask(&[0, 3, 6, 10]),
            Self::MinorAdd9 => mask(&[0, 2, 3, 7]),
            Self::Minor7Nine => mask(&[0, 2, 3, 7, 10]),
            Self::Minor7Eleven => mask(&[0, 3, 5, 7, 10]),
            Self::MinorMaj7 => mask(&[0, 3, 7, 11]),
            Self::MinorMaj7Nine => mask(&[0, 2, 3, 7, 11]),
            Self::Dim => mask(&[0, 3, 6]),
            Self::Dim7 => mask(&[0, 3, 6, 9]),
            Self::Seventh => mask(&[0, 4, 7, 10]),
            Self::SevenSus4 => mask(&[0, 5, 7, 10]),
            Self::SevenFlat5 => mask(&[0, 4, 6, 10]),
            Self::SevenNine => mask(&[0, 2, 4, 7, 10]),
            Self::SevenSharp11 => mask(&[0, 4, 6, 7, 10]),
            Self::SevenThirteen => mask(&[0, 4, 7, 9, 10]),
            Self::SevenFlat9 => mask(&[0, 1, 4, 7, 10]),
            Self::SevenFlat13 => mask(&[0, 4, 7, 8, 10]),
            Self::SevenSharp9 => mask(&[0, 3, 4, 7, 10]),
            Self::Maj7Aug => mask(&[0, 4, 8, 11]),
            Self::SevenAug => mask(&[0, 4, 8, 10]),
            Self::OnePlusEight => mask(&[0]),
            Self::OnePlusFive => mask(&[0, 7]),
            Self::Sus4 => mask(&[0, 5, 7]),
            Self::OnePlusTwoFive => mask(&[0, 2, 7]),
        }
    }

    /// Whether recognition accepts this chord without its perfect fifth.
    pub const fn optional_fifth(self) -> bool {
        !matches!(
            self,
            Self::Aug
                | Self::Minor7Flat5
                | Self::Dim
                | Self::Dim7
                | Self::SevenFlat5
                | Self::Maj7Aug
                | Self::SevenAug
                | Self::OnePlusEight
                | Self::OnePlusFive
                | Self::Sus4
                | Self::OnePlusTwoFive
        )
    }
}

/// A recognised chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Chord {
    pub root: PitchClass,
    pub kind: ChordType,
    /// A bass note other than the root (inversion, R10).
    pub bass: Option<PitchClass>,
}

impl Chord {
    /// The chord moved by `semitones`; root and bass wrap around the octave.
    pub fn transposed(self, semitones: i8) -> Chord {
        Chord {
            root: self.root.transposed(semitones),
            kind: self.kind,
            bass: self.bass.map(|b| b.transposed(semitones)),
        }
    }
}
