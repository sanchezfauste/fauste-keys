//! The internal instrument model every sound format loads into (spec §4.4).

use std::sync::Arc;

use fk_model::config::SampleStorage;

/// Decoded sample values.
#[derive(Clone, Debug, PartialEq)]
pub enum SampleData {
    F32(Box<[f32]>),
    /// Half the memory; converted to `f32` while playing.
    I16(Box<[i16]>),
}

/// One decoded sample, interleaved when stereo.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub name: String,
    pub rate: u32,
    /// 1 or 2.
    pub channels: u8,
    /// The values in memory: all of them, or a streamed sample's preload.
    pub data: SampleData,
    /// Set when the frames past `data` stream from disk.
    pub stream: Option<Arc<crate::stream::StreamSource>>,
}

impl Sample {
    /// A sample from 16-bit values, stored as `storage` asks.
    pub fn from_i16(
        name: &str,
        rate: u32,
        channels: u8,
        values: &[i16],
        storage: SampleStorage,
    ) -> Sample {
        let data = match storage {
            SampleStorage::F32 => {
                SampleData::F32(values.iter().map(|v| f32::from(*v) / 32768.0).collect())
            }
            SampleStorage::I16 => SampleData::I16(values.into()),
        };
        Sample {
            name: name.to_owned(),
            rate,
            channels: channels.clamp(1, 2),
            data,
            stream: None,
        }
    }

    /// A sample from interleaved `f32` values, stored as `storage` asks.
    pub fn from_f32(
        name: &str,
        rate: u32,
        channels: u8,
        values: &[f32],
        storage: SampleStorage,
    ) -> Sample {
        let data = match storage {
            SampleStorage::F32 => SampleData::F32(values.into()),
            SampleStorage::I16 => SampleData::I16(
                values
                    .iter()
                    .map(|v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16)
                    .collect(),
            ),
        };
        Sample {
            name: name.to_owned(),
            rate,
            channels: channels.clamp(1, 2),
            data,
            stream: None,
        }
    }

    fn len(&self) -> usize {
        match &self.data {
            SampleData::F32(v) => v.len(),
            SampleData::I16(v) => v.len(),
        }
    }

    /// Frames of the whole sample, streamed ones included.
    pub fn frames(&self) -> usize {
        match &self.stream {
            Some(s) => usize::try_from(s.layout.frames).unwrap_or(usize::MAX),
            None => self.resident_frames(),
        }
    }

    /// Frames held in memory.
    pub fn resident_frames(&self) -> usize {
        self.len() / usize::from(self.channels.max(1))
    }

    /// Memory used by the values.
    pub fn bytes(&self) -> usize {
        match &self.data {
            SampleData::F32(v) => v.len() * 4,
            SampleData::I16(v) => v.len() * 2,
        }
    }

    /// The value of `channel` at `frame`; silence outside the sample.
    #[inline]
    pub fn value(&self, frame: usize, channel: usize) -> f32 {
        let channels = usize::from(self.channels.max(1));
        if channel >= channels {
            return 0.0;
        }
        let Some(i) = frame
            .checked_mul(channels)
            .and_then(|i| i.checked_add(channel))
        else {
            return 0.0;
        };
        match &self.data {
            SampleData::F32(v) => v.get(i).copied().unwrap_or(0.0),
            SampleData::I16(v) => v.get(i).map_or(0.0, |x| f32::from(*x) / 32768.0),
        }
    }
}

/// An amplitude or filter envelope, in seconds (spec §4.4; plan 3a pins
/// the shape: linear attack, decay and release linear in dB at 96 dB per
/// their time).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Envelope {
    pub delay: f32,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    /// Amplitude level 0–1.
    pub sustain: f32,
    pub release: f32,
}

impl Default for Envelope {
    fn default() -> Self {
        Envelope {
            delay: 0.0,
            attack: 0.0,
            hold: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopMode {
    #[default]
    NoLoop,
    Continuous,
    /// Loops while the key is held, then plays to the end.
    UntilRelease,
    /// Plays to the sample's end; note-off and the damper do not release
    /// it.
    OneShot,
}

/// When a region sounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trigger {
    #[default]
    Attack,
    /// On the key's note-off (once the damper lets it go), with the
    /// note-on velocity.
    Release,
    /// Like `Attack`, only when no other key of the channel is down.
    First,
    /// Like `Attack`, only when another key of the channel is down.
    Legato,
}

/// How a voice stops when a region of its `off_by` group starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OffMode {
    /// A short fade (the voice-steal fade).
    #[default]
    Fast,
    /// The region's own release.
    Normal,
}

/// Gain ramps over keys and velocities (SFZ `xfin_*` / `xfout_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crossfade {
    /// Fades in from `lo` (silent) to `hi` (full).
    pub key_in: (u8, u8),
    /// Fades out from `lo` (full) to `hi` (silent).
    pub key_out: (u8, u8),
    pub vel_in: (u8, u8),
    pub vel_out: (u8, u8),
    /// Equal-power curve (`sqrt`) rather than linear gain.
    pub key_power: bool,
    pub vel_power: bool,
}

impl Default for Crossfade {
    fn default() -> Self {
        Crossfade {
            key_in: (0, 0),
            key_out: (127, 127),
            vel_in: (0, 0),
            vel_out: (127, 127),
            key_power: true,
            vel_power: true,
        }
    }
}

impl Crossfade {
    /// The product of the four ramps at `key` and `vel`.
    pub fn gain(&self, key: u8, vel: u8) -> f32 {
        let shape = |t: f32, power: bool| if power { t.sqrt() } else { t };
        let fade_in = |(lo, hi): (u8, u8), x: u8, power: bool| {
            if x >= hi {
                1.0
            } else if x <= lo {
                0.0
            } else {
                shape(f32::from(x - lo) / f32::from(hi - lo), power)
            }
        };
        let fade_out = |(lo, hi): (u8, u8), x: u8, power: bool| {
            if x <= lo {
                1.0
            } else if x >= hi {
                0.0
            } else {
                shape(f32::from(hi - x) / f32::from(hi - lo), power)
            }
        };
        fade_in(self.key_in, key, self.key_power)
            * fade_out(self.key_out, key, self.key_power)
            * fade_in(self.vel_in, vel, self.vel_power)
            * fade_out(self.vel_out, vel, self.vel_power)
    }
}

/// Keys that select which regions play instead of sounding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySwitch {
    pub lo: u8,
    pub hi: u8,
    /// The switch in force before any switch key is pressed.
    pub default: Option<u8>,
}

/// A 2-pole low-pass filter's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterParams {
    pub cutoff_hz: f32,
    pub resonance_db: f32,
    /// Cutoff shift at velocity 0, in cents (none at 127).
    pub velocity_cents: f32,
    /// Cutoff shift at the envelope's peak, in cents.
    pub env_cents: f32,
    pub env: Envelope,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vibrato {
    pub delay: f32,
    pub freq_hz: f32,
    pub depth_cents: f32,
}

/// How velocity sets the gain.
#[derive(Clone, Debug, PartialEq)]
pub enum VelocityGain {
    /// The SoundFont default: concave curve over 96 dB.
    Sf2Concave,
    /// `1 − t + t·(v/127)²`.
    Track(f32),
    /// The gain at each velocity.
    Curve(Box<[f32; 128]>),
}

/// One sample mapped to a key and velocity range.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub keys: (u8, u8),
    pub velocities: (u8, u8),
    /// Index into [`Instrument::samples`].
    pub sample: usize,
    pub root_key: u8,
    /// Pitch change per key, in cents (100 = chromatic).
    pub keytrack_cents: f32,
    pub tune_cents: f32,
    pub gain_db: f32,
    /// −1 (left) to 1 (right).
    pub pan: f32,
    pub amp_env: Envelope,
    pub velocity_gain: VelocityGain,
    pub filter: Option<FilterParams>,
    pub vibrato: Vibrato,
    pub loop_mode: LoopMode,
    /// Frames, within the sample.
    pub start: usize,
    pub end: usize,
    pub loop_start: usize,
    pub loop_end: usize,
    /// Non-zero: starting this region fades the channel's voices whose
    /// `off_by` equals it.
    pub group: u32,
    /// Non-zero: a region of this group starting on the channel fades this
    /// one.
    pub off_by: u32,
    pub trigger: Trigger,
    /// Release-trigger gain loss per second the key was held, in dB.
    pub rt_decay_db: f32,
    /// Round robin (length, position from 1); length 1 always plays.
    pub seq: (u32, u32),
    /// Plays when the note's random value is in `lo..hi` (`hi = 1`
    /// includes 1).
    pub rand: (f32, f32),
    /// Plays only while the channel's last key switch is this key.
    pub sw_last: Option<u8>,
    /// Send levels 0–1.
    pub reverb_send: f32,
    pub chorus_send: f32,
    /// Plays only while each listed controller (number, lo, hi) is in
    /// range when the region starts.
    pub cc_ranges: Vec<(u8, u8, u8)>,
    pub xf: Crossfade,
    /// Gain change per key from `amp_keycenter`, in dB.
    pub amp_keytrack_db: f32,
    pub amp_keycenter: u8,
    /// Pitch shift at velocity 127, in cents (scaled linearly below).
    pub pitch_veltrack_cents: f32,
    /// At most this many voices of the region's `group` on the channel.
    pub polyphony: Option<u32>,
    /// At most this many voices per key within the group.
    pub note_polyphony: Option<u32>,
    pub off_mode: OffMode,
    /// Seconds a voice takes to stop when its `off_by` group starts.
    pub off_time: Option<f32>,
}

impl Region {
    /// A region playing all of sample `sample` (of `frames` frames) on
    /// every key and velocity, with neutral settings.
    pub fn new(sample: usize, frames: usize) -> Region {
        Region {
            keys: (0, 127),
            velocities: (0, 127),
            sample,
            root_key: 60,
            keytrack_cents: 100.0,
            tune_cents: 0.0,
            gain_db: 0.0,
            pan: 0.0,
            amp_env: Envelope::default(),
            velocity_gain: VelocityGain::Track(1.0),
            filter: None,
            vibrato: Vibrato::default(),
            loop_mode: LoopMode::NoLoop,
            start: 0,
            end: frames,
            loop_start: 0,
            loop_end: frames,
            group: 0,
            off_by: 0,
            trigger: Trigger::Attack,
            rt_decay_db: 0.0,
            seq: (1, 1),
            rand: (0.0, 1.0),
            sw_last: None,
            reverb_send: 0.0,
            chorus_send: 0.0,
            cc_ranges: Vec::new(),
            xf: Crossfade::default(),
            amp_keytrack_db: 0.0,
            amp_keycenter: 60,
            pitch_veltrack_cents: 0.0,
            polyphony: None,
            note_polyphony: None,
            off_mode: OffMode::Fast,
            off_time: None,
        }
    }

    pub fn matches(&self, key: u8, vel: u8) -> bool {
        (self.keys.0..=self.keys.1).contains(&key)
            && (self.velocities.0..=self.velocities.1).contains(&vel)
    }
}

/// A playable sound: regions over shared samples.
#[derive(Clone, Debug, PartialEq)]
pub struct Instrument {
    pub name: String,
    pub samples: Vec<Arc<Sample>>,
    pub regions: Vec<Region>,
    pub keyswitch: Option<KeySwitch>,
    /// Region indices per key, built by [`Instrument::new`]; empty means
    /// "scan every region".
    pub key_index: Vec<Vec<u32>>,
}

impl Instrument {
    /// An instrument with its key index built.
    pub fn new(
        name: &str,
        samples: Vec<Arc<Sample>>,
        regions: Vec<Region>,
        keyswitch: Option<KeySwitch>,
    ) -> Instrument {
        let mut inst = Instrument {
            name: name.to_owned(),
            samples,
            regions,
            keyswitch,
            key_index: Vec::new(),
        };
        inst.build_key_index();
        inst
    }

    /// Lists each key's regions, so a note-on looks only at those.
    pub fn build_key_index(&mut self) {
        let mut index = vec![Vec::new(); 128];
        for (i, r) in self.regions.iter().enumerate() {
            let Ok(i) = u32::try_from(i) else {
                break;
            };
            let hi = r.keys.1.min(127);
            for list in index
                .iter_mut()
                .take(usize::from(hi) + 1)
                .skip(usize::from(r.keys.0))
            {
                list.push(i);
            }
        }
        self.key_index = index;
    }

    pub fn has_key_index(&self) -> bool {
        self.key_index.len() == 128
    }

    /// The regions a note plays, with their indices.
    /// Uses the key index when built, else scans every region.
    pub fn matching(&self, key: u8, vel: u8) -> impl Iterator<Item = (usize, &Region)> {
        let listed = self
            .key_index
            .get(usize::from(key))
            .filter(|_| self.has_key_index());
        let n = listed.map_or(self.regions.len(), Vec::len);
        (0..n).filter_map(move |k| {
            let i = match listed {
                Some(list) => list.get(k).map(|i| *i as usize)?,
                None => k,
            };
            let r = self.regions.get(i)?;
            r.matches(key, vel).then_some((i, r))
        })
    }

    /// Memory of the samples this instrument uses (shared samples count
    /// once per instrument).
    pub fn sample_bytes(&self) -> usize {
        self.samples.iter().map(|s| s.bytes()).sum()
    }
}

/// A sound a bank and program select.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    /// Bank MSB · 128 + LSB.
    pub bank: u16,
    pub program: u8,
    pub name: String,
    pub instrument: Arc<Instrument>,
}

/// Something a loader could not use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadWarning {
    /// A generator this version ignores (reported once per operator).
    IgnoredGenerator(u16),
    /// Preset and instrument modulators beyond the defaults.
    IgnoredModulators(usize),
    /// A sample header that points outside the sample data.
    SamplePastData(String),
    /// A compressed (SF3) sample, decoded by a later version.
    CompressedSample(String),
    /// Samples beyond the memory limit; their regions are dropped.
    MemoryLimit { dropped_regions: usize },
    /// Presets dropped because the file has more regions than the limit.
    RegionLimit { dropped_presets: usize },
    /// A zone that could not be read.
    BadZone { preset: String },
    /// An SFZ opcode this version ignores, with how many regions used it.
    UnknownOpcode { name: String, count: usize },
    /// An SFZ opcode value this version cannot use (reported once).
    UnsupportedValue { opcode: String, value: String },
    /// A sample file that could not be read (reported once).
    MissingSample(String),
    /// A sample file that could not be decoded (reported once).
    UndecodableSample(String),
    /// SFZ regions past the region limit.
    TooManyRegions { dropped: usize },
    /// Something in the SFZ text.
    Text(crate::sfz::SfzWarning),
}

/// Every sound of a loaded file.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundBank {
    pub presets: Vec<Preset>,
    pub warnings: Vec<LoadWarning>,
}

impl SoundBank {
    pub fn find(&self, bank: u16, program: u8) -> Option<&Preset> {
        self.presets
            .iter()
            .find(|p| p.bank == bank && p.program == program)
    }
}
