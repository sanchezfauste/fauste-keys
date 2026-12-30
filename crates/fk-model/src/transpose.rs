//! Note transposition of the accompaniment (spec §3.5, R29–R31).
//!
//! A style's patterns are written in a source chord (usually CM7). Each
//! source channel's chord table says how its notes follow the chord the
//! player holds:
//!
//! - the note transposition rule (NTR) says how the root moves;
//! - the note transposition table (NTT) says how the chord type changes
//!   the notes;
//! - the limits fold the result into the instrument's range;
//! - the retrigger rule (RTR) says what a held note does on a chord change.
//!
//! The format documentation describes the values in words and gives a few
//! worked examples but no note tables. The scales, voice slots and
//! placements below are this program's reading of those words; the tests
//! pin both the examples and a golden table. Pure and allocation-free: the
//! render calls these.

use crate::chord::{Chord, ChordType};
use crate::note::PitchClass;

/// How the root of the source chord moves to the played root.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ntr {
    /// Every note moves by the root interval: the voicing is kept. The
    /// high key decides whether the move goes up or down.
    RootTransposition,
    /// Each note stays as close as it can to where it was written: the
    /// inversion changes.
    RootFixed,
    /// Source notes choose guitar strings; the result is the chord as a
    /// guitar would play it.
    Guitar,
}

/// How the source chord's notes become the played chord's notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ntt {
    /// No transposition (drums, sound effects, patterns that already carry
    /// their chords).
    Bypass,
    /// Scale degrees map to scale degrees (melodic lines, bass lines).
    Melody,
    /// Chord tones map to chord tones (chordal parts).
    Chord,
    /// Only the third follows a major/minor change.
    MelodicMinor,
    /// The third, and the fifth to the played chord's fifth.
    MelodicMinor5,
    /// The third and the sixth follow a major/minor change.
    HarmonicMinor,
    /// The third and the sixth, and the fifth to the played chord's fifth.
    HarmonicMinor5,
    /// The third, the sixth and the seventh follow a major/minor change.
    NaturalMinor,
    /// As `NaturalMinor`, and the fifth to the played chord's fifth.
    NaturalMinor5,
    /// The third and the seventh follow a major/minor change.
    Dorian,
    /// As `Dorian`, and the fifth to the played chord's fifth.
    Dorian5,
    /// Guitar rule: strummed and picked patterns mixed.
    GuitarAllPurpose,
    /// Guitar rule: strummed patterns.
    GuitarStroke,
    /// Guitar rule: picked patterns.
    GuitarArpeggio,
}

/// What a note held through a chord change does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rtr {
    /// It stops.
    Stop,
    /// It moves to its new pitch without a new attack.
    PitchShift,
    /// It moves to the new chord's root without a new attack.
    PitchShiftToRoot,
    /// It stops and plays again at its new pitch.
    Retrigger,
    /// It stops and plays again at the new chord's root.
    RetriggerToRoot,
    /// A generated note in the original style; acts as `Retrigger` here.
    NoteGenerator,
}

/// The transposition settings of one source channel (or one of its note
/// ranges).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoteRules {
    pub ntr: Ntr,
    pub ntt: Ntt,
    /// Source roots play the chord's bass note when it has one (R10).
    pub bass_on: bool,
    /// Roots above this key move down instead of up (root transposition).
    pub high_key: PitchClass,
    /// The lowest note the part plays.
    pub low: u8,
    /// The highest note the part plays.
    pub high: u8,
    pub rtr: Rtr,
}

/// One seven-note chord scale per chord type, in `ChordType::ALL` order:
/// the notes a melodic line uses over that chord, relative to its root.
const SCALES: [[u8; 7]; 34] = [
    [0, 2, 4, 5, 7, 9, 11], // Major: ionian
    [0, 2, 4, 5, 7, 9, 11], // Sixth: ionian
    [0, 2, 4, 5, 7, 9, 11], // Maj7: ionian
    [0, 2, 4, 6, 7, 9, 11], // Maj7Sharp11: lydian
    [0, 2, 4, 5, 7, 9, 11], // Add9: ionian
    [0, 2, 4, 5, 7, 9, 11], // Maj7Nine: ionian
    [0, 2, 4, 5, 7, 9, 11], // SixNine: ionian
    [0, 2, 4, 5, 8, 9, 11], // Aug: ionian with a raised fifth
    [0, 2, 3, 5, 7, 9, 10], // Minor: dorian
    [0, 2, 3, 5, 7, 9, 10], // Minor6: dorian
    [0, 2, 3, 5, 7, 9, 10], // Minor7: dorian
    [0, 1, 3, 5, 6, 8, 10], // Minor7Flat5: locrian
    [0, 2, 3, 5, 7, 9, 10], // MinorAdd9: dorian
    [0, 2, 3, 5, 7, 9, 10], // Minor7Nine: dorian
    [0, 2, 3, 5, 7, 9, 10], // Minor7Eleven: dorian
    [0, 2, 3, 5, 7, 9, 11], // MinorMaj7: melodic minor
    [0, 2, 3, 5, 7, 9, 11], // MinorMaj7Nine: melodic minor
    [0, 2, 3, 5, 6, 8, 9],  // Dim: diminished (whole-half)
    [0, 2, 3, 5, 6, 8, 9],  // Dim7: diminished (whole-half)
    [0, 2, 4, 5, 7, 9, 10], // Seventh: mixolydian
    [0, 2, 5, 5, 7, 9, 10], // SevenSus4: mixolydian, fourth for the third
    [0, 2, 4, 5, 6, 9, 10], // SevenFlat5: mixolydian with a lowered fifth
    [0, 2, 4, 5, 7, 9, 10], // SevenNine: mixolydian
    [0, 2, 4, 6, 7, 9, 10], // SevenSharp11: lydian dominant
    [0, 2, 4, 5, 7, 9, 10], // SevenThirteen: mixolydian
    [0, 1, 4, 5, 7, 8, 10], // SevenFlat9: phrygian dominant
    [0, 2, 4, 5, 7, 8, 10], // SevenFlat13: mixolydian with a lowered sixth
    [0, 3, 4, 5, 7, 8, 10], // SevenSharp9: raised ninth, lowered sixth
    [0, 2, 4, 6, 8, 9, 11], // Maj7Aug: lydian augmented
    [0, 2, 4, 5, 8, 9, 10], // SevenAug: mixolydian with a raised fifth
    [0, 2, 4, 5, 7, 9, 11], // OnePlusEight: ionian
    [0, 2, 4, 5, 7, 9, 11], // OnePlusFive: ionian
    [0, 2, 5, 5, 7, 9, 11], // Sus4: ionian, fourth for the third
    [0, 2, 2, 5, 7, 9, 11], // OnePlusTwoFive: ionian, second for the third
];

/// Slot indices in [`VOICES`].
const FIFTH: usize = 2;

/// One row per chord type, in `ChordType::ALL` order: the interval playing
/// each chord function [root, third, fifth, seventh, ninth, eleventh,
/// thirteenth]. A function the type lacks takes a substitute that is one of
/// its tones: the sus note or the fifth for the third, the sixth or the
/// root for the seventh, the root for the ninth, the fifth for the
/// eleventh and the thirteenth.
const VOICES: [[u8; 7]; 34] = [
    [0, 4, 7, 0, 0, 7, 7],  // Major
    [0, 4, 7, 9, 0, 7, 9],  // Sixth
    [0, 4, 7, 11, 0, 7, 7], // Maj7
    [0, 4, 7, 11, 0, 6, 7], // Maj7Sharp11
    [0, 4, 7, 0, 2, 7, 7],  // Add9
    [0, 4, 7, 11, 2, 7, 7], // Maj7Nine
    [0, 4, 7, 9, 2, 7, 9],  // SixNine
    [0, 4, 8, 0, 0, 8, 8],  // Aug
    [0, 3, 7, 0, 0, 7, 7],  // Minor
    [0, 3, 7, 9, 0, 7, 9],  // Minor6
    [0, 3, 7, 10, 0, 7, 7], // Minor7
    [0, 3, 6, 10, 0, 6, 6], // Minor7Flat5
    [0, 3, 7, 0, 2, 7, 7],  // MinorAdd9
    [0, 3, 7, 10, 2, 7, 7], // Minor7Nine
    [0, 3, 7, 10, 0, 5, 7], // Minor7Eleven
    [0, 3, 7, 11, 0, 7, 7], // MinorMaj7
    [0, 3, 7, 11, 2, 7, 7], // MinorMaj7Nine
    [0, 3, 6, 0, 0, 6, 6],  // Dim
    [0, 3, 6, 9, 0, 6, 9],  // Dim7
    [0, 4, 7, 10, 0, 7, 7], // Seventh
    [0, 5, 7, 10, 0, 7, 7], // SevenSus4
    [0, 4, 6, 10, 0, 6, 6], // SevenFlat5
    [0, 4, 7, 10, 2, 7, 7], // SevenNine
    [0, 4, 7, 10, 0, 6, 7], // SevenSharp11
    [0, 4, 7, 10, 0, 7, 9], // SevenThirteen
    [0, 4, 7, 10, 1, 7, 7], // SevenFlat9
    [0, 4, 7, 10, 0, 7, 8], // SevenFlat13
    [0, 4, 7, 10, 3, 7, 7], // SevenSharp9
    [0, 4, 8, 11, 0, 8, 8], // Maj7Aug
    [0, 4, 8, 10, 0, 8, 8], // SevenAug
    [0, 0, 0, 0, 0, 0, 0],  // OnePlusEight
    [0, 7, 7, 0, 0, 7, 7],  // OnePlusFive
    [0, 5, 7, 0, 0, 7, 7],  // Sus4
    [0, 2, 7, 0, 2, 7, 7],  // OnePlusTwoFive
];

fn scale(kind: ChordType) -> [u8; 7] {
    SCALES.get(kind as usize).copied().unwrap_or(SCALES[0])
}

fn voices(kind: ChordType) -> [u8; 7] {
    VOICES.get(kind as usize).copied().unwrap_or(VOICES[0])
}

fn slot(kind: ChordType, i: usize) -> u8 {
    voices(kind).get(i).copied().unwrap_or(0)
}

/// `x` mod 12, in 0..12.
fn pc(x: i16) -> i16 {
    x.rem_euclid(12)
}

/// A pitch-class difference as the smaller move, in -6..=5.
fn wrap(x: i16) -> i16 {
    pc(x + 6) - 6
}

/// Melody: the source scale degree `d` becomes the target's degree.
fn by_scale(d: u8, from: ChordType, to: ChordType) -> u8 {
    let (s, t) = (scale(from), scale(to));
    // The degree `d` names (the first equal entry, as scales repeat a
    // degree a chord replaces); a note between two degrees keeps its
    // distance above the lower one.
    let k = s
        .iter()
        .position(|&x| x == d)
        .or_else(|| s.iter().rposition(|&x| x < d))
        .unwrap_or(0);
    let (sk, tk) = (
        s.get(k).copied().unwrap_or(0),
        t.get(k).copied().unwrap_or(0),
    );
    (tk + (d - sk.min(d))) % 12
}

/// Chord: the source chord function of `d` becomes the target's tone for
/// it; a note outside the chord follows its scale degree.
fn by_voice(d: u8, from: ChordType, to: ChordType) -> u8 {
    match voices(from).iter().position(|&x| x == d) {
        Some(i) => slot(to, i),
        None => by_scale(d, from, to),
    }
}

fn has(kind: ChordType, interval: u8) -> bool {
    kind.intervals() & (1 << interval) != 0
}

fn is_major(kind: ChordType) -> bool {
    has(kind, 4)
}

fn is_minor(kind: ChordType) -> bool {
    has(kind, 3) && !has(kind, 4)
}

/// The minor tables: `d` unchanged unless it is one of the degrees the
/// table moves between major and minor.
fn by_minor(d: u8, ntt: Ntt, from: ChordType, to: ChordType) -> u8 {
    let (sixth, seventh, fifth) = match ntt {
        Ntt::MelodicMinor => (false, false, false),
        Ntt::MelodicMinor5 => (false, false, true),
        Ntt::HarmonicMinor => (true, false, false),
        Ntt::HarmonicMinor5 => (true, false, true),
        Ntt::NaturalMinor => (true, true, false),
        Ntt::NaturalMinor5 => (true, true, true),
        Ntt::Dorian => (false, true, false),
        Ntt::Dorian5 => (false, true, true),
        _ => (false, false, false),
    };
    if fifth && d == 7 {
        return slot(to, FIFTH);
    }
    let pairs = [(4, 3, true), (9, 8, sixth), (11, 10, seventh)];
    let down = is_major(from) && is_minor(to);
    let up = is_minor(from) && is_major(to);
    for (major, minor, used) in pairs {
        if used && down && d == major {
            return minor;
        }
        if used && up && d == minor {
            return major;
        }
    }
    d
}

/// The tones that matter most in a chord (format guide §5.2.5.4): all of a
/// triad, all but the root of a four-note chord, all but the root and the
/// fifth of a five-note chord. Absolute pitch classes, sorted; the count
/// in the second field.
fn important(c: Chord) -> ([u8; 5], usize) {
    let m = c.kind.intervals();
    let count = m.count_ones();
    let mut out = [0u8; 5];
    let mut n = 0;
    for i in 0u8..12 {
        if m & (1 << i) == 0 {
            continue;
        }
        let skip = (count == 4 && i == 0) || (count >= 5 && (i == 0 || i == 7));
        if skip {
            continue;
        }
        if let Some(slot) = out.get_mut(n) {
            *slot = (c.root.get() + i) % 12;
            n += 1;
        }
    }
    let used = out.get_mut(..n).unwrap_or(&mut []);
    used.sort_unstable();
    (out, n)
}

/// Root fixed with the chord table: the source's important tones map onto
/// the target's in the cyclic order that moves them least. `None` when the
/// note is not an important tone.
fn by_rotation(note_pc: u8, from: Chord, to: Chord) -> Option<u8> {
    let (a, na) = important(from);
    let (b, nb) = important(to);
    let (a, b) = (a.get(..na)?, b.get(..nb)?);
    let i = a.iter().position(|&x| x == note_pc)?;
    let cost = |k: usize| -> i16 {
        a.iter()
            .enumerate()
            .map(|(j, &x)| {
                let y = b.get((j + k) % nb).copied().unwrap_or(0);
                wrap(i16::from(y) - i16::from(x)).abs()
            })
            .sum()
    };
    let k = (0..nb).min_by_key(|&k| (cost(k), k))?;
    b.get((i + k) % nb).copied()
}

/// The root's position for root transposition: roots above the high key
/// sit an octave down.
fn root_position(root: PitchClass, high_key: PitchClass) -> i16 {
    let r = i16::from(root.get());
    if root.get() > high_key.get() {
        r - 12
    } else {
        r
    }
}

/// The pitch of class `class` nearest to `near`; a tie goes down.
fn nearest(near: i16, class: u8) -> i16 {
    near + wrap(i16::from(class) - near)
}

/// Folds `x` into the limits by octaves; `None` when no octave fits.
fn fold(x: i16, r: &NoteRules) -> Option<u8> {
    let (low, high) = if r.low > r.high {
        (0, 127)
    } else {
        (i16::from(r.low), i16::from(r.high))
    };
    let mut x = x;
    while x < low {
        x += 12;
    }
    while x > high {
        x -= 12;
    }
    (low..=high).contains(&x).then_some(x as u8)
}

/// The guitar's open strings, high E first.
const STRINGS: [i16; 6] = [64, 59, 55, 50, 45, 40];

/// The guitar rule: the source note picks a string (B, A, G, F, E, D for
/// the strings from high to low; a sharp picks its natural's string), C
/// the root and C# the fifth; its octave picks the first fret.
fn guitar(n: u8, chord: Chord, rules: &NoteRules) -> Option<u8> {
    let start: i16 = match n {
        0..60 => 0,
        60..72 => 2,
        72..84 => 5,
        _ => 7,
    };
    let root = chord.root.get();
    let bass = chord.bass.filter(|_| rules.bass_on).map(PitchClass::get);
    let lowest_of = |class: u8| -> i16 {
        let from = 40 + start;
        from + pc(i16::from(class) - from)
    };
    let x = match n % 12 {
        0 => lowest_of(bass.unwrap_or(root)),
        1 => lowest_of(bass.unwrap_or((root + slot(chord.kind, FIFTH)) % 12)),
        d => {
            let string = match d {
                11 => 0,
                9 | 10 => 1,
                7 | 8 => 2,
                5 | 6 => 3,
                4 => 4,
                _ => 5,
            };
            let open = STRINGS.get(string).copied().unwrap_or(40);
            let tones = chord.kind.intervals();
            let fret = (start..start + 12)
                .find(|f| {
                    let i = pc(open + f - i16::from(root));
                    tones & (1 << i) != 0
                })
                .unwrap_or(start);
            open + fret
        }
    };
    fold(x, rules)
}

/// The key `source_note`, written over `source_chord`, plays under `chord`
/// (R30); `None` when the limits leave it no octave. `source_chord.bass`
/// is ignored.
pub fn transpose_note(
    source_note: u8,
    source_chord: Chord,
    chord: Chord,
    rules: &NoteRules,
) -> Option<u8> {
    if rules.ntr == Ntr::Guitar {
        return guitar(source_note, chord, rules);
    }
    let n = i16::from(source_note);
    if rules.ntt == Ntt::Bypass {
        return fold(n, rules);
    }
    let (rs, rt) = (source_chord.root.get(), chord.root.get());
    let d = pc(n - i16::from(rs)) as u8;
    let (from, to) = (source_chord.kind, chord.kind);
    let fixed = rules.ntr == Ntr::RootFixed;
    // The target as an absolute pitch class, or as an interval above the
    // target root.
    let mut absolute: Option<u8> = None;
    let mut e = match rules.ntt {
        Ntt::Melody => by_scale(d, from, to),
        Ntt::Chord => {
            if fixed {
                absolute = by_rotation(d.wrapping_add(rs) % 12, source_chord, chord);
            }
            if absolute.is_none() && fixed && d != 0 && d == slot(from, FIFTH) {
                slot(to, FIFTH)
            } else {
                by_voice(d, from, to)
            }
        }
        Ntt::Bypass | Ntt::GuitarAllPurpose | Ntt::GuitarStroke | Ntt::GuitarArpeggio => {
            by_scale(d, from, to)
        }
        minor => by_minor(d, minor, from, to),
    };
    if rules.bass_on
        && d == 0
        && let Some(bass) = chord.bass
    {
        absolute = None;
        e = (bass.get() + 12 - rt) % 12;
    }
    let class = absolute.unwrap_or((rt + e) % 12);
    let x = if fixed && rules.ntt == Ntt::Chord {
        // Each chord tone to its own nearest place: the inversion changes.
        nearest(n, class)
    } else if fixed {
        // A line keeps its shape: one nearest move of the root (a tie
        // down), then each degree's change.
        let shift = wrap(i16::from(rt) - i16::from(rs));
        n + shift + wrap(i16::from(e) - i16::from(d))
    } else {
        let shift = root_position(chord.root, rules.high_key)
            - root_position(source_chord.root, rules.high_key);
        n + shift + wrap(i16::from(e) - i16::from(d))
    };
    fold(x, rules)
}

/// One source channel's chord table, decoded (spec §3.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChannelRules {
    /// The destination part, 0..=7 (channels 9..=16).
    pub part: u8,
    /// The chord the pattern is written in (`bass` is `None`).
    pub source_chord: Chord,
    /// Bit *i* set: a chord whose root is pitch class *i* lets the channel
    /// play (R29).
    pub note_mute: u16,
    /// Bit *i* set: a chord of type `ChordType::ALL[i]` lets the channel
    /// play (R29). Bit 34 is the format's "autostart", unused here.
    pub chord_mute: u64,
    /// The lowest and the highest source note of the middle range.
    pub middle: (u8, u8),
    /// The rules for source notes below, inside and above the middle
    /// range. A generation-1 table repeats one set.
    pub rules: [NoteRules; 3],
}

/// Every chord root plays.
const ALL_ROOTS: u16 = 0x0FFF;
/// Every chord type plays.
const ALL_TYPES: u64 = (1 << 34) - 1;

impl ChannelRules {
    /// The rules of a style without chord tables (format guide §5.2.1):
    /// channels 9–16 are the parts, written in CM7. The roles' usual
    /// settings: the rhythm parts untransposed, the bass a melodic line
    /// that plays the chord's bass note, chord 1, chord 2 and the pad as
    /// chords that stay in their range, the phrases as melodic lines.
    pub fn default_for_part(part: u8) -> ChannelRules {
        let (ntr, ntt, bass_on) = match part {
            0 | 1 => (Ntr::RootFixed, Ntt::Bypass, false),
            2 => (Ntr::RootTransposition, Ntt::Melody, true),
            3..=5 => (Ntr::RootFixed, Ntt::Chord, false),
            _ => (Ntr::RootTransposition, Ntt::Melody, false),
        };
        let rules = NoteRules {
            ntr,
            ntt,
            bass_on,
            // The values most chord tables in the reference collection use.
            high_key: PitchClass::new(6),
            low: 0,
            high: 127,
            rtr: Rtr::PitchShift,
        };
        ChannelRules {
            part,
            source_chord: Chord {
                root: PitchClass::new(0),
                kind: ChordType::Maj7,
                bass: None,
            },
            note_mute: ALL_ROOTS,
            chord_mute: ALL_TYPES,
            middle: (0, 127),
            rules: [rules; 3],
        }
    }

    /// The rules for `source_note`: the low range below the middle one,
    /// the high range above it.
    pub fn rules_for(&self, source_note: u8) -> &NoteRules {
        let [low, middle, high] = &self.rules;
        if source_note < self.middle.0 {
            low
        } else if source_note > self.middle.1 {
            high
        } else {
            middle
        }
    }

    /// Whether the channel plays under `chord` (R29); with no chord yet it
    /// plays.
    pub fn plays(&self, chord: Option<Chord>) -> bool {
        let Some(c) = chord else {
            return true;
        };
        self.note_mute & (1 << c.root.get()) != 0 && self.chord_mute & (1 << c.kind as u64) != 0
    }
}

/// What a sounding note does on a chord change (R31).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retrigger {
    /// It keeps sounding as it is.
    Keep,
    /// It stops.
    Release,
    /// It moves to this key without a new attack.
    Shift(u8),
    /// It stops and plays this key again.
    Restrike(u8),
}

/// What the note `played` (from `source_note`) does when the hand changes
/// the chord to `chord` a moment after its attack (R83): it attacks again as
/// the pattern would have played it, whatever its retrigger rule.
pub fn correct(
    played: u8,
    source_note: u8,
    source_chord: Chord,
    chord: Chord,
    rules: &NoteRules,
) -> Retrigger {
    match transpose_note(source_note, source_chord, chord, rules) {
        None => Retrigger::Release,
        Some(k) if k == played => Retrigger::Keep,
        Some(k) => Retrigger::Restrike(k),
    }
}

/// What the note `played` (from `source_note`) does when the chord becomes
/// `chord` (R31). "To root" means the pitch of the chord's root (its bass
/// note with `bass_on`) nearest to `played`, a tie down.
pub fn retrigger(
    played: u8,
    source_note: u8,
    source_chord: Chord,
    chord: Chord,
    rules: &NoteRules,
) -> Retrigger {
    let to_root = || {
        let class = chord
            .bass
            .filter(|_| rules.bass_on)
            .unwrap_or(chord.root)
            .get();
        fold(nearest(i16::from(played), class), rules)
    };
    let target = match rules.rtr {
        Rtr::Stop => return Retrigger::Release,
        Rtr::PitchShiftToRoot | Rtr::RetriggerToRoot => to_root(),
        Rtr::PitchShift | Rtr::Retrigger | Rtr::NoteGenerator => {
            transpose_note(source_note, source_chord, chord, rules)
        }
    };
    match (target, rules.rtr) {
        (None, _) => Retrigger::Release,
        (Some(k), _) if k == played => Retrigger::Keep,
        (Some(k), Rtr::PitchShift | Rtr::PitchShiftToRoot) => Retrigger::Shift(k),
        (Some(k), _) => Retrigger::Restrike(k),
    }
}
