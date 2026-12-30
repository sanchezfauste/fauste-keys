//! Registrations (spec §3.6, Phase 2 design §2.2): the panel set-up kept
//! in a numbered slot of a bank and recalled at once.

use crate::insert::InsertSettings;
use serde::{Deserialize, Serialize};

use crate::chord_loop::ChordLoop;
use crate::config::{ChordMode, ChorusType, ReverbType};
use crate::control::SoundChoice;
use crate::section::Variation;
use crate::transport::{TEMPO_MAX, TEMPO_MIN};

/// A part of a registration that recall can leave alone ("frozen").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FreezeGroup {
    /// The style, its tempo, variation and part mutes, the chord loop and
    /// the MIDI song.
    Style,
    /// Each keyboard part's sound, volume, octave and on/off.
    Sounds,
    /// The split point, left-hand chords and the chord mode.
    Split,
    Transpose,
    /// Reverb, chorus and EQ.
    Effects,
}

impl FreezeGroup {
    pub const ALL: [FreezeGroup; 5] = [
        Self::Style,
        Self::Sounds,
        Self::Split,
        Self::Transpose,
        Self::Effects,
    ];
}

/// One keyboard part as a registration keeps it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartSettings {
    /// `None` = the General MIDI default for the part.
    pub sound: Option<SoundChoice>,
    /// CC7, 0–127.
    pub volume: u8,
    /// Octaves, −2..=2.
    pub octave: i8,
    pub on: bool,
    /// The part's insert effect (kept with the Sounds group).
    pub insert: InsertSettings,
    /// A CLAP instrument played instead of `sound` (kept with the Sounds
    /// group).
    pub plugin: Option<crate::control::PluginSound>,
    /// The drawbar organ, played instead of `sound` (Phase 7; kept with
    /// the Sounds group). A plugin, when set, wins over it.
    pub organ: Option<crate::organ::OrganSettings>,
    /// The arpeggiator (right-hand parts only; kept with the Sounds
    /// group).
    pub arp: crate::arpeggio::ArpSettings,
}

impl Default for PartSettings {
    fn default() -> Self {
        Self {
            sound: None,
            volume: 100,
            octave: 0,
            on: true,
            insert: InsertSettings::default(),
            plugin: None,
            organ: None,
            arp: crate::arpeggio::ArpSettings::default(),
        }
    }
}

/// The panel set-up a slot keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Registration {
    pub name: String,
    /// The style file; `None` keeps the loaded style.
    pub style: Option<String>,
    /// BPM × 100.
    pub tempo: u32,
    pub variation: Variation,
    pub sync_start: bool,
    pub sync_stop: bool,
    pub accompaniment: bool,
    /// Semitones, −12..=12.
    pub transpose: i8,
    /// Bit p: accompaniment part p muted.
    pub mutes: u8,
    /// Right 1, Right 2, Right 3, Left.
    pub parts: [PartSettings; 4],
    pub split_point: u8,
    /// The left zone feeds chord recognition.
    pub left_chords: bool,
    pub chord_mode: ChordMode,
    /// Harmony on Right 1 (Phase 5).
    pub harmony: bool,
    pub harmony_type: crate::harmony::HarmonyType,
    /// Each phrase pad's file; `None` keeps the pad's file (Phase 5).
    pub pads: [Option<String>; 4],
    pub reverb_type: ReverbType,
    pub chorus_type: ChorusType,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    /// The MIDI song file, when one was in front at store; `None` keeps
    /// the loaded song.
    pub song: Option<String>,
    /// The song's tempo ratio, %, 25..=400.
    pub song_tempo_ratio: u16,
    /// Bit c: song channel c muted / soloed.
    pub song_mutes: u16,
    pub song_solos: u16,
    /// The part mixer's overrides of the style's parts and the song's
    /// channels (R71); `None` (a registration stored before the mixer)
    /// leaves the remembered mix alone.
    #[serde(deserialize_with = "lenient_volumes")]
    pub style_volumes: Option<[Option<u8>; 8]>,
    #[serde(deserialize_with = "lenient_volumes")]
    pub song_volumes: Option<[Option<u8>; 16]>,
    /// The chord loop (R80); `None` leaves the loop alone.
    #[serde(deserialize_with = "crate::chord_loop::lenient")]
    pub chord_loop: Option<ChordLoop>,
}

/// A part mixer list as a hand-edited file may hold it: a value that is
/// not a whole number 0–127 follows the file (a larger one is 127),
/// values past `N` are dropped, and anything but a list is no mix.
fn lenient_volumes<'de, D, const N: usize>(d: D) -> Result<Option<[Option<u8>; N]>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Number(i64),
        Other(serde::de::IgnoredAny),
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum List {
        Values(Vec<Value>),
        Other(serde::de::IgnoredAny),
    }
    let List::Values(values) = List::deserialize(d)? else {
        return Ok(None);
    };
    let mut out = [None; N];
    for (slot, v) in out.iter_mut().zip(values) {
        *slot = match v {
            Value::Number(n) if n >= 0 => Some(n.min(127) as u8),
            _ => None,
        };
    }
    Ok(Some(out))
}

impl Default for Registration {
    fn default() -> Self {
        Self {
            name: String::new(),
            style: None,
            tempo: 12_000,
            variation: Variation::A,
            sync_start: true,
            sync_stop: false,
            accompaniment: true,
            transpose: 0,
            mutes: 0,
            parts: Default::default(),
            split_point: 54,
            left_chords: true,
            chord_mode: ChordMode::SingleFinger,
            harmony: false,
            harmony_type: crate::harmony::HarmonyType::Duet,
            pads: Default::default(),
            reverb_type: ReverbType::Hall,
            chorus_type: ChorusType::Chorus,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            song: None,
            song_tempo_ratio: 100,
            song_mutes: 0,
            song_solos: 0,
            style_volumes: None,
            song_volumes: None,
            chord_loop: None,
        }
    }
}

impl Registration {
    /// Brings every value into its range (a file edited by hand).
    pub fn sanitize(&mut self) {
        self.tempo = self.tempo.clamp(TEMPO_MIN, TEMPO_MAX);
        self.transpose = self.transpose.clamp(-12, 12);
        self.song_tempo_ratio = self.song_tempo_ratio.clamp(25, 400);
        self.split_point = self.split_point.min(127);
        for p in &mut self.parts {
            p.octave = p.octave.clamp(-2, 2);
            p.volume = p.volume.min(127);
            p.insert.sanitize();
            if let Some(o) = &mut p.organ {
                o.sanitize();
            }
            p.arp.sanitize();
        }
        let volumes = self.style_volumes.iter_mut().flatten();
        for v in volumes.chain(self.song_volumes.iter_mut().flatten()) {
            *v = v.map(|v| v.min(127));
        }
        if self.chord_loop.as_mut().is_some_and(|l| !l.sanitize()) {
            self.chord_loop = None;
        }
        for db in [
            &mut self.eq_low_db,
            &mut self.eq_mid_db,
            &mut self.eq_high_db,
        ] {
            *db = if db.is_finite() {
                db.clamp(-12.0, 12.0)
            } else {
                0.0
            };
        }
    }
}

/// A named set of slots, each empty or holding a registration.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bank {
    pub name: String,
    pub slots: Vec<Option<Registration>>,
    /// The file it is kept in (its identity on disk), not saved inside it.
    #[serde(skip)]
    pub file: String,
    /// Grows with every change to this bank, so only changed banks are
    /// saved; not saved.
    #[serde(skip)]
    pub revision: u64,
}

impl Bank {
    /// An empty bank kept in the file its name gives.
    pub fn new(name: impl Into<String>) -> Bank {
        let name = name.into();
        Bank {
            file: bank_file_name(&name),
            name,
            slots: Vec::new(),
            revision: 0,
        }
    }
}

/// The file a bank called `name` is saved in: letters, digits, spaces,
/// `-` and `_` kept, anything else `_`.
pub fn bank_file_name(name: &str) -> String {
    safe_file_name(name, "bank")
}

/// `name` made safe as a file name (`fallback` when nothing is left),
/// with `.json`.
pub(crate) fn safe_file_name(name: &str, fallback: &str) -> String {
    let safe: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() {
        format!("{fallback}.json")
    } else {
        format!("{safe}.json")
    }
}
