//! Pure formatting for the interface: chord names, tempo.

use fk_engine::snapshot::LoopView;
use fk_model::chord::{Chord, ChordType};
use fk_model::chord_loop::LoopLight;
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

/// A gain as decibels with one decimal: "0.0", "−6.0", "+6.0", "−∞".
pub fn db(gain: f32) -> String {
    if gain <= 0.0 {
        return "−∞".to_owned();
    }
    let db = 20.0 * gain.log10();
    let tenths = (db * 10.0).round() as i32;
    let (sign, abs) = match tenths {
        t if t < 0 => ("−", -t),
        0 => ("", 0),
        t => ("+", t),
    };
    format!("{sign}{}.{}", abs / 10, abs % 10)
}

/// The name of a MIDI note, middle C (60) being C4.
pub fn midi_note_name(note: u8) -> String {
    let octave = i32::from(note / 12) - 1;
    let pc = NOTES.get(usize::from(note % 12)).copied().unwrap_or("?");
    format!("{pc}{octave}")
}

/// The Fluent keys of the accompaniment parts, by index.
const STYLE_PART_KEYS: [&str; 8] = [
    "acc-rhythm1",
    "acc-rhythm2",
    "acc-bass",
    "acc-chord1",
    "acc-chord2",
    "acc-pad",
    "acc-phrase1",
    "acc-phrase2",
];

fn variation_letter(v: fk_model::section::Variation) -> &'static str {
    use fk_model::section::Variation as V;
    match v {
        V::A => "A",
        V::B => "B",
        V::C => "C",
        V::D => "D",
    }
}

fn variation_number(v: fk_model::section::Variation) -> u32 {
    use fk_model::section::Variation as V;
    match v {
        V::A => 1,
        V::B => 2,
        V::C => 3,
        V::D => 4,
    }
}

/// What a control does, in the interface language.
pub fn action_name(t: &crate::i18n::I18n, a: fk_model::control::ControlAction) -> String {
    use crate::i18n::Arg;
    use fk_model::control::ControlAction as A;
    let key = match a {
        A::StartStop => "action-start-stop",
        A::SyncStart => "action-sync-start",
        A::SyncStop => "action-sync-stop",
        A::NextVariation => "action-next-variation",
        A::Fill => "action-fill",
        A::Break => "action-break",
        A::TapTempo => "action-tap-tempo",
        A::TempoUp => "action-tempo-up",
        A::TempoDown => "action-tempo-down",
        A::TransposeUp => "action-transpose-up",
        A::TransposeDown => "action-transpose-down",
        A::Accompaniment => "action-accompaniment",
        A::Panic => "action-panic",
        A::OpenLibrary => "action-open-library",
        A::NextBank => "action-next-bank",
        A::PreviousBank => "action-previous-bank",
        A::StoreMode => "action-store-mode",
        A::SetlistNext => "action-setlist-next",
        A::SetlistPrevious => "action-setlist-previous",
        A::StageMode => "action-stage-mode",
        A::SongPlayPause => "action-song-play-pause",
        A::SongStop => "action-song-stop",
        A::SongBarBack => "action-song-bar-back",
        A::SongBarForward => "action-song-bar-forward",
        A::RotarySpeed => "action-rotary-speed",
        A::SongTempoUp => "action-song-tempo-up",
        A::SongTempoDown => "action-song-tempo-down",
        A::OpenSongs => "action-open-songs",
        A::Harmony => "action-harmony",
        A::AutoFill => "action-auto-fill",
        A::PadsStop => "action-pads-stop",
        A::Record => "action-record",
        A::Mic => "action-mic",
        A::ChordRecord => "action-chord-record",
        A::ChordLoop => "action-chord-loop",
        A::RestartSection => "action-restart-section",
        A::Drawbar(d) => {
            let foot = fk_model::organ::FOOTAGES
                .get(usize::from(d))
                .copied()
                .unwrap_or("?");
            return t.tr_args("action-drawbar", &[("foot", Arg::from(foot))]);
        }
        A::Pad(n) => {
            return t.tr_args("action-pad", &[("n", Arg::from(u32::from(n) + 1))]);
        }
        A::StylePreset(n) => {
            return t.tr_args("action-style-preset", &[("n", Arg::from(u32::from(n) + 1))]);
        }
        A::SetlistSelect(n) => {
            return t.tr_args(
                "action-setlist-select",
                &[("n", Arg::from(u32::from(n) + 1))],
            );
        }
        A::Registration(n) => {
            return t.tr_args("action-registration", &[("n", Arg::from(u32::from(n) + 1))]);
        }
        A::Variation(v) => {
            return t.tr_args("action-variation", &[("v", Arg::from(variation_letter(v)))]);
        }
        A::FillTo(v) => {
            return t.tr_args("action-fill-to", &[("v", Arg::from(variation_letter(v)))]);
        }
        A::Intro(v) => {
            return t.tr_args("action-intro", &[("n", Arg::from(variation_number(v)))]);
        }
        A::Ending(v) => {
            return t.tr_args("action-ending", &[("n", Arg::from(variation_number(v)))]);
        }
        A::ToggleMute(p) => {
            let part = STYLE_PART_KEYS
                .get(usize::from(p))
                .map_or_else(|| p.to_string(), |k| t.tr(k));
            return t.tr_args("action-mute", &[("part", Arg::from(part.as_str()))]);
        }
        A::StyleVolume(p) => {
            let part = STYLE_PART_KEYS
                .get(usize::from(p))
                .map_or_else(|| p.to_string(), |k| t.tr(k));
            return t.tr_args("action-style-volume", &[("part", Arg::from(part.as_str()))]);
        }
        A::PartVolume(i) => {
            let part = fk_model::zones::KeyboardPart::ALL
                .get(usize::from(i))
                .map_or_else(|| i.to_string(), |p| t.tr(super::parts::part_key(*p)));
            return t.tr_args("action-part-volume", &[("part", Arg::from(part.as_str()))]);
        }
        A::SongVolume(c) => {
            return t.tr_args("action-song-volume", &[("ch", Arg::from(u32::from(c) + 1))]);
        }
    };
    t.tr(key)
}

/// The chord loop's line under the chord: the bars recorded so far, or the
/// bar playing, the length and the next chord; nothing without a loop.
pub fn loop_line(t: &crate::i18n::I18n, v: &LoopView) -> Option<String> {
    use crate::i18n::Arg;
    let (bar, bars) = (("bar", Arg::from(v.bar)), ("bars", Arg::from(v.bars)));
    Some(match (v.recording, v.looping) {
        (LoopLight::On, _) => t.tr_args("readout-loop-recording", &[bar]),
        (LoopLight::Waiting, _) => t.tr("readout-loop-record-waiting"),
        (_, LoopLight::On) => {
            let line = t.tr_args("readout-loop-playing", &[bar, bars]);
            match chord_from_code(v.next) {
                Some(next) => format!("{line}  →  {}", chord_name(next)),
                None => line,
            }
        }
        _ if v.bars > 0 => t.tr_args("readout-loop-ready", &[bars]),
        _ => return None,
    })
}

/// Every action a control can be bound to, in the order the settings list
/// them (intros and endings 1–3, spec §4.6).
pub fn bindable_actions() -> Vec<fk_model::control::ControlAction> {
    use fk_model::control::ControlAction as A;
    use fk_model::section::Variation as V;
    let mut all = vec![A::StartStop, A::SyncStart, A::SyncStop];
    all.extend([V::A, V::B, V::C, V::D].map(A::Variation));
    all.extend([A::NextVariation, A::Fill]);
    all.extend([V::A, V::B, V::C, V::D].map(A::FillTo));
    all.extend([A::Break, A::AutoFill]);
    all.extend([A::ChordRecord, A::ChordLoop, A::RestartSection]);
    all.extend([V::A, V::B, V::C].map(A::Intro));
    all.extend([V::A, V::B, V::C].map(A::Ending));
    all.extend([
        A::TapTempo,
        A::TempoUp,
        A::TempoDown,
        A::TransposeUp,
        A::TransposeDown,
        A::Accompaniment,
    ]);
    all.extend((0..8).map(A::ToggleMute));
    all.push(A::Panic);
    all.push(A::OpenLibrary);
    all.extend((0..16).map(A::Registration));
    all.extend([A::PreviousBank, A::NextBank, A::StoreMode]);
    all.extend([A::SetlistPrevious, A::SetlistNext]);
    all.extend((0..16).map(A::SetlistSelect));
    all.push(A::StageMode);
    all.extend([
        A::SongPlayPause,
        A::SongStop,
        A::SongBarBack,
        A::SongBarForward,
        A::RotarySpeed,
        A::SongTempoUp,
        A::SongTempoDown,
        A::OpenSongs,
    ]);
    all.extend((0..4).map(A::StylePreset));
    all.push(A::Harmony);
    all.extend((0..4).map(A::Pad));
    all.push(A::PadsStop);
    all.push(A::Record);
    all.push(A::Mic);
    all.extend((0..9).map(A::Drawbar));
    // The keyboard parts the main screen shows: Right 1, Right 2, Left.
    all.extend([0, 1, 3].map(A::PartVolume));
    all.extend((0..8).map(A::StyleVolume));
    all.extend((0..16).map(A::SongVolume));
    all
}

/// A control as the bindings list names it ("CC 67, any channel").
pub fn source_name(t: &crate::i18n::I18n, s: &fk_model::control::ControlSource) -> String {
    use crate::i18n::Arg;
    use fk_model::control::ControlSource as S;
    let channel = |c: Option<u8>| match c {
        None => t.tr("source-any-channel"),
        Some(c) => t.tr_args("source-channel", &[("n", Arg::from(u32::from(c) + 1))]),
    };
    match *s {
        S::Cc {
            channel: c,
            controller,
        } => t.tr_args(
            "source-cc",
            &[
                ("n", Arg::from(u32::from(controller))),
                ("channel", Arg::from(channel(c).as_str())),
            ],
        ),
        S::Note { channel: c, key } => t.tr_args(
            "source-note",
            &[
                ("note", Arg::from(midi_note_name(key).as_str())),
                ("channel", Arg::from(channel(c).as_str())),
            ],
        ),
        S::Program {
            channel: c,
            program,
        } => t.tr_args(
            "source-program",
            &[
                ("n", Arg::from(u32::from(program) + 1)),
                ("channel", Arg::from(channel(c).as_str())),
            ],
        ),
    }
}
