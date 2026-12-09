//! Pure formatting for the interface: chord names, tempo.

use fk_model::chord::{Chord, ChordType};
use fk_model::note::PitchClass;

/// Note names with flats for most black keys, in the ASCII spelling chord
/// charts use (the interface font has no accidental glyphs).
const NOTES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

pub fn note_name(pc: PitchClass) -> &'static str {
    NOTES
        .get(usize::from(pc.get() % 12))
        .copied()
        .unwrap_or("?")
}

/// The symbol after the root (spec §3.3.1's dictionary, written the common
/// way).
pub fn chord_suffix(kind: ChordType) -> &'static str {
    use ChordType::*;
    match kind {
        Major => "",
        Sixth => "6",
        Maj7 => "maj7",
        Maj7Sharp11 => "maj7(#11)",
        Add9 => "add9",
        Maj7Nine => "maj9",
        SixNine => "6/9",
        Aug => "aug",
        Minor => "m",
        Minor6 => "m6",
        Minor7 => "m7",
        Minor7Flat5 => "m7b5",
        MinorAdd9 => "m(add9)",
        Minor7Nine => "m9",
        Minor7Eleven => "m11",
        MinorMaj7 => "m(maj7)",
        MinorMaj7Nine => "m(maj9)",
        Dim => "dim",
        Dim7 => "dim7",
        Seventh => "7",
        SevenSus4 => "7sus4",
        SevenFlat5 => "7b5",
        SevenNine => "9",
        SevenSharp11 => "7(#11)",
        SevenThirteen => "13",
        SevenFlat9 => "7b9",
        SevenFlat13 => "7b13",
        SevenSharp9 => "7#9",
        Maj7Aug => "maj7#5",
        SevenAug => "7#5",
        OnePlusEight => "(1+8)",
        OnePlusFive => "5",
        Sus4 => "sus4",
        OnePlusTwoFive => "sus2",
    }
}

/// "Gm7", "C/E".
pub fn chord_name(c: Chord) -> String {
    let mut s = format!("{}{}", note_name(c.root), chord_suffix(c.kind));
    if let Some(bass) = c.bass.filter(|b| *b != c.root) {
        s.push('/');
        s.push_str(note_name(bass));
    }
    s
}

/// The chord the render publishes in telemetry (root · 64 + type index
/// + 1, 0 for none). The bass is not carried.
pub fn chord_from_code(code: u32) -> Option<Chord> {
    let index = code.checked_sub(1)? % 64;
    let root = u8::try_from(code.checked_sub(1)? / 64).ok()?;
    let kind = *ChordType::ALL.get(usize::try_from(index).ok()?)?;
    (root < 12).then(|| Chord {
        root: PitchClass::new(root),
        kind,
        bass: None,
    })
}

/// BPM × 100 as "120 BPM", or "99.5 BPM" with a fraction.
pub fn tempo(bpm_x100: u32) -> String {
    let tenths = (bpm_x100 + 5) / 10;
    if tenths.is_multiple_of(10) {
        format!("{} BPM", tenths / 10)
    } else {
        format!("{}.{} BPM", tenths / 10, tenths % 10)
    }
}
