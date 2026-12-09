//! The sound map (spec §4.3): what a style asks for (bank MSB, LSB,
//! program) resolved to a sound the user's library holds, with the
//! fallbacks in order and per-entry adjustments. Pure data and pure
//! functions; `fk-store` reads and writes the file.

use serde::{Deserialize, Serialize};

/// The file format version.
pub const SCHEMA_VERSION: u32 = 1;

/// The General MIDI percussion bank (SF2 bank 128 · 128).
pub const GM_KIT_BANK: u16 = 128 * 128;

const DEFAULT_MAP: &str = include_str!("default_soundmap.json");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoundMap {
    pub schema_version: u32,
    pub entries: Vec<MapEntry>,
}

/// One rule: requests with this MSB (and, when given, LSB and program).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapEntry {
    pub msb: u8,
    #[serde(default)]
    pub lsb: Option<u8>,
    #[serde(default)]
    pub program: Option<u8>,
    /// The sound to play; `None` only adjusts.
    #[serde(default)]
    pub target: Option<Target>,
    /// Semitones.
    #[serde(default)]
    pub transpose: i8,
    #[serde(default)]
    pub volume_offset_db: f32,
    #[serde(default)]
    pub velocity_zones: Vec<VelocityZone>,
    /// The keys that play; others are dropped (the noise keys of an
    /// articulation sound mapped to a plain one). `None` plays every key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_range: Option<KeyRange>,
}

/// Keys `lo..=hi`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRange {
    pub lo: u8,
    pub hi: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    /// A General MIDI program in any source.
    Gm { program: u8 },
    /// A General MIDI drum kit in any source.
    GmKit { program: u8 },
    /// A preset of one source (`bank` as presets report it).
    Bank {
        source: String,
        bank: u16,
        program: u8,
    },
    /// A whole file's sound (an SFZ instrument).
    File { source: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VelocityZone {
    pub lo: u8,
    pub hi: u8,
    pub action: ZoneAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoneAction {
    Play,
    /// `lo..=hi` of the zone mapped linearly onto this range.
    Remap {
        lo: u8,
        hi: u8,
    },
    Drop,
}

/// The velocity a note plays at, or `None` when its zone drops it. The
/// first zone holding `vel` decides; no zone leaves it unchanged.
pub fn apply_zones(zones: &[VelocityZone], vel: u8) -> Option<u8> {
    let Some(z) = zones.iter().find(|z| (z.lo..=z.hi).contains(&vel)) else {
        return Some(vel);
    };
    match z.action {
        ZoneAction::Play => Some(vel),
        ZoneAction::Drop => None,
        ZoneAction::Remap { lo, hi } => {
            let span = f32::from(z.hi) - f32::from(z.lo);
            if span <= 0.0 {
                return Some(lo);
            }
            let t = (f32::from(vel) - f32::from(z.lo)) / span;
            let v = f32::from(lo) + t * (f32::from(hi) - f32::from(lo));
            Some(v.round().clamp(0.0, 127.0) as u8)
        }
    }
}

/// What a part asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundRequest {
    pub msb: u8,
    pub lsb: u8,
    pub program: u8,
    /// The part plays on a drum channel.
    pub drum: bool,
}

/// A loaded sound: a source and one of its presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundRef {
    pub source: usize,
    pub preset: usize,
}

/// The sounds loaded, as the resolver sees them.
pub trait SoundCatalog {
    /// A preset by bank and program, in the named source or (`None`) the
    /// first source that has it.
    fn find(&self, source: Option<&str>, bank: u16, program: u8) -> Option<SoundRef>;
    /// The first sound of the first source.
    fn first(&self) -> Option<SoundRef>;
}

/// Which step found the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallback {
    Exact,
    SameMsbProgram,
    GeneralMidi,
    FirstSound,
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub sound: Option<SoundRef>,
    pub level: Fallback,
    pub transpose: i8,
    pub volume_offset_db: f32,
    pub velocity_zones: Vec<VelocityZone>,
    pub key_range: Option<KeyRange>,
}

impl SoundMap {
    /// The map shipped in the binary: numbers only.
    pub fn default_map() -> SoundMap {
        serde_json::from_str(DEFAULT_MAP).unwrap_or(SoundMap {
            schema_version: SCHEMA_VERSION,
            entries: Vec::new(),
        })
    }

    /// Resolves `req` (spec §4.3): exact entry, then same MSB and program,
    /// then General MIDI, then the first sound. A drum request is one on a
    /// drum channel or with an MSB in `drum_msbs`.
    pub fn resolve(
        &self,
        req: &SoundRequest,
        drum_msbs: &[u8],
        catalog: &dyn SoundCatalog,
    ) -> Resolved {
        let drum = req.drum || drum_msbs.contains(&req.msb);
        let exact = self
            .entries
            .iter()
            .find(|e| e.msb == req.msb && e.lsb == Some(req.lsb) && e.program == Some(req.program));
        let same = self
            .entries
            .iter()
            .find(|e| e.msb == req.msb && e.lsb.is_none() && e.program == Some(req.program));
        let target = |e: Option<&MapEntry>| {
            e.and_then(|e| e.target.as_ref())
                .and_then(|t| find(t, catalog))
        };
        let (sound, level) = if let Some(s) = target(exact) {
            (Some(s), Fallback::Exact)
        } else if let Some(s) = target(same) {
            (Some(s), Fallback::SameMsbProgram)
        } else if let Some(s) = general_midi(drum, req.program, catalog) {
            (Some(s), Fallback::GeneralMidi)
        } else if let Some(s) = catalog.first() {
            (Some(s), Fallback::FirstSound)
        } else {
            (None, Fallback::Nothing)
        };
        let closest = self.closest(req.msb, req.lsb, req.program);
        Resolved {
            sound,
            level,
            transpose: closest.map_or(0, |e| e.transpose),
            volume_offset_db: closest.map_or(0.0, |e| e.volume_offset_db),
            velocity_zones: closest
                .map(|e| e.velocity_zones.clone())
                .unwrap_or_default(),
            key_range: closest.and_then(|e| e.key_range),
        }
    }

    /// The most specific entry that matches a request, whose adjustments
    /// (transpose, volume, velocity zones, key range) apply to it: a program beats an
    /// LSB, and of equals the first wins.
    pub fn closest(&self, msb: u8, lsb: u8, program: u8) -> Option<&MapEntry> {
        self.entries
            .iter()
            .filter(|e| {
                e.msb == msb
                    && e.lsb.is_none_or(|l| l == lsb)
                    && e.program.is_none_or(|p| p == program)
            })
            // `max_by_key` keeps the last of equals: walk backwards.
            .rev()
            .max_by_key(|e| 2 * u8::from(e.program.is_some()) + u8::from(e.lsb.is_some()))
    }

    /// Drops entries with numbers out of range or bad zones; one message
    /// per entry dropped.
    pub fn validate(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();
        self.entries.retain(|e| match problem(e) {
            Some(p) => {
                warnings.push(format!("sound map entry for MSB {}: {p}", e.msb));
                false
            }
            None => true,
        });
        warnings
    }
}

fn find(t: &Target, catalog: &dyn SoundCatalog) -> Option<SoundRef> {
    match t {
        Target::Gm { program } => catalog.find(None, 0, *program),
        Target::GmKit { program } => catalog
            .find(None, GM_KIT_BANK, *program)
            .or_else(|| catalog.find(None, GM_KIT_BANK, 0)),
        Target::Bank {
            source,
            bank,
            program,
        } => catalog.find(Some(source), *bank, *program),
        Target::File { source } => catalog.find(Some(source), 0, 0),
    }
}

fn general_midi(drum: bool, program: u8, catalog: &dyn SoundCatalog) -> Option<SoundRef> {
    if drum {
        find(&Target::GmKit { program }, catalog)
    } else {
        catalog.find(None, 0, program)
    }
}

fn problem(e: &MapEntry) -> Option<&'static str> {
    let midi = |v: u8| v <= 127;
    if !midi(e.msb) || !e.lsb.is_none_or(midi) || !e.program.is_none_or(midi) {
        return Some("bank or program out of range");
    }
    let target_ok = match &e.target {
        None | Some(Target::File { .. }) => true,
        Some(Target::Gm { program } | Target::GmKit { program } | Target::Bank { program, .. }) => {
            midi(*program)
        }
    };
    if !target_ok {
        return Some("target program out of range");
    }
    if e.key_range.is_some_and(|k| k.lo > k.hi || k.hi > 127) {
        return Some("key range out of order or out of range");
    }
    if !e.volume_offset_db.is_finite() || !(-48..=48).contains(&e.transpose) {
        return Some("transpose or volume out of range");
    }
    let zone_ok = |z: &VelocityZone| {
        z.lo <= z.hi
            && midi(z.hi)
            && match z.action {
                ZoneAction::Remap { lo, hi } => lo <= hi && midi(hi),
                _ => true,
            }
    };
    if !e.velocity_zones.iter().all(zone_ok) {
        return Some("bad velocity zone");
    }
    None
}
