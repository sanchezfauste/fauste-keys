//! The panel as the player left it (R74): what comes back at the next
//! start and no other file keeps.

use serde::{Deserialize, Serialize};

use crate::arpeggio::ArpSettings;
use crate::chord_loop::ChordLoop;
use crate::organ::OrganSettings;
use crate::section::Variation;
use crate::transport::{TEMPO_MAX, TEMPO_MIN};

/// One keyboard part of the panel; its sound, plugin and insert effect are
/// in the configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelPart {
    /// CC7, 0–127.
    pub volume: u8,
    /// Octaves, −2..=2.
    pub octave: i8,
    pub on: bool,
    /// The drawbar organ, played instead of the part's sound.
    pub organ: Option<OrganSettings>,
    /// The arpeggiator (right-hand parts only).
    pub arp: ArpSettings,
}

impl Default for PanelPart {
    fn default() -> Self {
        Self {
            volume: 100,
            octave: 0,
            on: false,
            organ: None,
            arp: ArpSettings::default(),
        }
    }
}

/// The panel. The settings the configuration already keeps (sounds, split
/// point, chord mode, effects…) and the part mixes are not repeated here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    /// The style file.
    pub style: Option<String>,
    /// BPM × 100.
    pub tempo: u32,
    pub variation: Variation,
    /// Bit p: accompaniment part p muted.
    pub mutes: u8,
    pub accompaniment: bool,
    /// Semitones, −12..=12.
    pub transpose: i8,
    /// The left zone feeds chord recognition.
    pub left_chords: bool,
    /// Right 1, Right 2, Right 3, Left.
    pub parts: [PanelPart; 4],
    /// The gain of each channel group (keyboard, style, song), 0–1.
    pub group_volumes: [f32; 3],
    /// The file of the registration bank selected.
    pub bank: String,
    /// The MIDI song file, when one was in front.
    pub song: Option<String>,
    /// The song's tempo ratio, %, 25..=400.
    pub song_tempo_ratio: u16,
    /// Bit c: song channel c muted / soloed.
    pub song_mutes: u16,
    pub song_solos: u16,
    /// The chord loop, off at the next start (R80).
    #[serde(deserialize_with = "crate::chord_loop::lenient")]
    pub chord_loop: Option<ChordLoop>,
}

impl Default for Panel {
    fn default() -> Self {
        let mut parts: [PanelPart; 4] = Default::default();
        if let Some(right1) = parts.first_mut() {
            right1.on = true;
        }
        Self {
            style: None,
            tempo: 12_000,
            variation: Variation::A,
            mutes: 0,
            accompaniment: true,
            transpose: 0,
            left_chords: true,
            parts,
            group_volumes: [1.0; 3],
            bank: String::new(),
            song: None,
            song_tempo_ratio: 100,
            song_mutes: 0,
            song_solos: 0,
            chord_loop: None,
        }
    }
}

impl Panel {
    /// Brings every value into its range (a file edited by hand).
    pub fn sanitize(&mut self) {
        self.tempo = self.tempo.clamp(TEMPO_MIN, TEMPO_MAX);
        self.transpose = self.transpose.clamp(-12, 12);
        self.song_tempo_ratio = self.song_tempo_ratio.clamp(25, 400);
        for p in &mut self.parts {
            p.volume = p.volume.min(127);
            p.octave = p.octave.clamp(-2, 2);
            if let Some(o) = &mut p.organ {
                o.sanitize();
            }
            p.arp.sanitize();
        }
        if self.chord_loop.as_mut().is_some_and(|l| !l.sanitize()) {
            self.chord_loop = None;
        }
        for g in &mut self.group_volumes {
            *g = if g.is_finite() {
                g.clamp(0.0, 1.0)
            } else {
                1.0
            };
        }
    }
}
