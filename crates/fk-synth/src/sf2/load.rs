//! SoundFont presets into instruments (spec §4.4): global zones, preset
//! generators added to the instrument's, ranges intersected, units
//! converted. What cannot be used is dropped with a warning.

use std::collections::HashMap;
use std::sync::Arc;

use fk_model::config::{Config, SampleStorage};

use super::{Bag, Gen, Sf2Error, Sf2File, read_sf2};
use crate::decode::{DecodeError, decode_audio};
use crate::instrument::{
    Envelope, FilterParams, Instrument, LoadWarning, LoopMode, Preset, Region, Sample, SoundBank,
    VelocityGain, Vibrato,
};

/// How a file is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadOptions {
    pub storage: SampleStorage,
    /// Samples past this total are not loaded; their regions are dropped.
    pub max_sample_bytes: u64,
    /// Regions over the whole file; a preset that would pass the limit is
    /// dropped.
    pub max_regions: u32,
}

impl LoadOptions {
    pub fn from_config(cfg: &Config) -> LoadOptions {
        LoadOptions {
            storage: cfg.sound.sample_storage,
            max_sample_bytes: cfg.limits.max_sample_memory_bytes,
            max_regions: cfg.limits.max_sfz_regions,
        }
    }
}

/// Generator operators (SoundFont 2.04 §8.1.2).
mod op {
    pub const START_OFFSET: u16 = 0;
    pub const END_OFFSET: u16 = 1;
    pub const LOOP_START_OFFSET: u16 = 2;
    pub const LOOP_END_OFFSET: u16 = 3;
    pub const START_COARSE: u16 = 4;
    pub const VIB_LFO_TO_PITCH: u16 = 6;
    pub const FILTER_FC: u16 = 8;
    pub const FILTER_Q: u16 = 9;
    pub const MOD_ENV_TO_FILTER_FC: u16 = 11;
    pub const END_COARSE: u16 = 12;
    pub const CHORUS_SEND: u16 = 15;
    pub const REVERB_SEND: u16 = 16;
    pub const PAN: u16 = 17;
    pub const VIB_DELAY: u16 = 23;
    pub const VIB_FREQ: u16 = 24;
    pub const MOD_ENV: u16 = 25; // delay, attack, hold, decay, sustain, release
    pub const VOL_ENV: u16 = 33; // delay, attack, hold, decay, sustain, release
    pub const INSTRUMENT: u16 = 41;
    pub const KEY_RANGE: u16 = 43;
    pub const VEL_RANGE: u16 = 44;
    pub const LOOP_START_COARSE: u16 = 45;
    pub const ATTENUATION: u16 = 48;
    pub const LOOP_END_COARSE: u16 = 50;
    pub const COARSE_TUNE: u16 = 51;
    pub const FINE_TUNE: u16 = 52;
    pub const SAMPLE_ID: u16 = 53;
    pub const SAMPLE_MODES: u16 = 54;
    pub const SCALE_TUNING: u16 = 56;
    pub const EXCLUSIVE_CLASS: u16 = 57;
    pub const ROOT_KEY: u16 = 58;
    pub const COUNT: usize = 61;

    /// Generators this version reads but does not apply: the modulation
    /// LFO, pitch from the modulation envelope, per-key envelope scaling,
    /// fixed key and velocity.
    pub const IGNORED: [u16; 12] = [5, 7, 10, 13, 21, 22, 31, 32, 39, 40, 46, 47];

    /// Generators that only mean something in an instrument zone; preset
    /// zones may not offset them.
    pub const INSTRUMENT_ONLY: [u16; 13] = [0, 1, 2, 3, 4, 12, 45, 46, 47, 50, 54, 57, 58];
}

/// Absolute cents of 0 (SoundFont): 8.176 Hz.
const CENTS_REF_HZ: f32 = 8.175_799;
/// The default modulator: velocity lowers the cutoff by up to 2400 cents.
const VELOCITY_TO_CUTOFF_CENTS: f32 = -2400.0;
/// SF3: the sample is compressed.
const SAMPLE_COMPRESSED: u16 = 0x10;
/// The sample lives in ROM, not in the file.
const SAMPLE_ROM: u16 = 0x8000;

/// One zone's generators.
#[derive(Clone, Copy, Debug)]
struct Zone {
    gens: [Option<i16>; op::COUNT],
    keys: Option<(u8, u8)>,
    vels: Option<(u8, u8)>,
    /// The instrument (preset zone) or sample (instrument zone).
    link: Option<u16>,
}

impl Zone {
    fn get(&self, oper: u16) -> Option<i16> {
        self.gens.get(usize::from(oper)).copied().flatten()
    }
}

/// A sample once looked up.
#[derive(Clone, Debug)]
enum SampleSlot {
    Loaded(Arc<Sample>),
    /// Over the memory limit.
    NoMemory,
    Unusable,
}

struct Loader<'f, 'a> {
    file: &'f Sf2File<'a>,
    opts: LoadOptions,
    samples: HashMap<u16, SampleSlot>,
    bytes_used: u64,
    dropped_regions: usize,
    /// Regions the rest of the file may still make.
    regions_left: usize,
    dropped_presets: usize,
    warnings: Vec<LoadWarning>,
    ignored_seen: [bool; op::COUNT],
}

/// The bag range of header `i` of `count` headers whose bag indices
/// `bag_of` gives; the last header ends at the terminal bag.
fn bag_range(
    i: usize,
    count: usize,
    bag_of: impl Fn(usize) -> Option<u16>,
    bags: &[Bag],
) -> Option<(usize, usize)> {
    let from = usize::from(bag_of(i)?);
    let to = if i + 1 < count {
        usize::from(bag_of(i + 1)?)
    } else {
        bags.len().checked_sub(1)?
    };
    (from <= to && to < bags.len()).then_some((from, to))
}

/// Timecents to seconds.
fn seconds(tc: i32) -> f32 {
    2f32.powf(tc.clamp(-12_000, 8_000) as f32 / 1200.0)
}

/// Splits the zones into the global zone (the first, when it links to
/// nothing) and the rest; other unlinked zones are ignored.
fn split(zones: &[Zone]) -> (Option<&Zone>, impl Iterator<Item = &Zone>) {
    let global = zones.first().filter(|z| z.link.is_none());
    let skip = usize::from(global.is_some());
    (global, zones.iter().skip(skip).filter(|z| z.link.is_some()))
}

fn intersect(a: (u8, u8), b: (u8, u8)) -> Option<(u8, u8)> {
    let lo = a.0.max(b.0);
    let hi = a.1.min(b.1).min(127);
    (lo <= hi).then_some((lo, hi))
}

impl Loader<'_, '_> {
    /// The zones of bags `from..to` over `gens`.
    fn zones(&mut self, bags: &[Bag], gens: &[Gen], from: usize, to: usize) -> Option<Vec<Zone>> {
        let mut out = Vec::with_capacity(to - from);
        for b in from..to {
            let start = usize::from(bags.get(b)?.gen_index);
            let end = usize::from(bags.get(b + 1)?.gen_index);
            let records = gens.get(start..end)?;
            let mut z = Zone {
                gens: [None; op::COUNT],
                keys: None,
                vels: None,
                link: None,
            };
            for g in records {
                match g.oper {
                    op::KEY_RANGE => z.keys = Some(g.as_range()),
                    op::VEL_RANGE => z.vels = Some(g.as_range()),
                    op::INSTRUMENT | op::SAMPLE_ID => z.link = Some(g.as_u16()),
                    o => {
                        if op::IGNORED.contains(&o)
                            && let Some(seen) = self.ignored_seen.get_mut(usize::from(o))
                            && !*seen
                        {
                            *seen = true;
                            self.warnings.push(LoadWarning::IgnoredGenerator(o));
                        }
                        if let Some(slot) = z.gens.get_mut(usize::from(o)) {
                            *slot = Some(g.as_i16());
                        }
                    }
                }
            }
            out.push(z);
        }
        Some(out)
    }

    fn sample(&mut self, id: u16) -> SampleSlot {
        if let Some(s) = self.samples.get(&id) {
            return s.clone();
        }
        let slot = self.read_sample(id);
        self.samples.insert(id, slot.clone());
        slot
    }

    fn read_sample(&mut self, id: u16) -> SampleSlot {
        let Some(h) = self.file.sample_headers.get(usize::from(id)) else {
            return SampleSlot::Unusable;
        };
        if h.kind & SAMPLE_COMPRESSED != 0 {
            return self.read_compressed(h);
        }
        let (start, end) = (h.start as usize, h.end as usize);
        let raw = start
            .checked_mul(2)
            .zip(end.checked_mul(2))
            .and_then(|(a, b)| self.file.samples_raw.get(a..b));
        let Some(raw) = raw.filter(|r| !r.is_empty() && h.kind & SAMPLE_ROM == 0) else {
            self.warnings
                .push(LoadWarning::SamplePastData(h.name.clone()));
            return SampleSlot::Unusable;
        };
        let frames = (end - start) as u64;
        let bytes = frames
            * match self.opts.storage {
                SampleStorage::F32 => 4,
                SampleStorage::I16 => 2,
            };
        if self.bytes_used.saturating_add(bytes) > self.opts.max_sample_bytes {
            return SampleSlot::NoMemory;
        }
        self.bytes_used += bytes;
        let values: Vec<i16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c))
            .collect();
        let rate = if h.rate == 0 { 44_100 } else { h.rate };
        SampleSlot::Loaded(Arc::new(Sample::from_i16(
            &h.name,
            rate,
            1,
            &values,
            self.opts.storage,
        )))
    }

    /// An SF3 sample: Ogg Vorbis bytes at byte offsets `start..end`.
    fn read_compressed(&mut self, h: &super::SampleHeader) -> SampleSlot {
        let bytes = self.file.samples_raw.get(h.start as usize..h.end as usize);
        let Some(bytes) = bytes.filter(|b| !b.is_empty()) else {
            self.warnings
                .push(LoadWarning::SamplePastData(h.name.clone()));
            return SampleSlot::Unusable;
        };
        let left = self.opts.max_sample_bytes.saturating_sub(self.bytes_used);
        // The decoder counts `f32` values; i16 storage halves the cost.
        let budget = match self.opts.storage {
            SampleStorage::F32 => left,
            SampleStorage::I16 => left.saturating_mul(2),
        };
        let decoded = match decode_audio(bytes, "ogg", budget) {
            Ok(d) => d,
            Err(DecodeError::TooLarge) => return SampleSlot::NoMemory,
            Err(_) => {
                self.warnings
                    .push(LoadWarning::CompressedSample(h.name.clone()));
                return SampleSlot::Unusable;
            }
        };
        let rate = if decoded.rate == 0 {
            44_100
        } else {
            decoded.rate
        };
        let sample = Sample::from_f32(
            &h.name,
            rate,
            decoded.channels,
            &decoded.samples,
            self.opts.storage,
        );
        self.bytes_used += sample.bytes() as u64;
        SampleSlot::Loaded(Arc::new(sample))
    }

    /// The instrument of preset `p`, or `None` when its zones are bad or
    /// it would pass the region limit (`over_limit` tells which).
    fn preset(&mut self, p: usize, over_limit: &mut bool) -> Option<Instrument> {
        let file = self.file;
        let header = file.presets.get(p)?;
        let (from, to) = bag_range(
            p,
            file.presets.len(),
            |i| file.presets.get(i).map(|h| h.bag_index),
            &file.preset_bags,
        )?;
        let pzones = self.zones(&file.preset_bags, &file.preset_gens, from, to)?;
        let mut inst = Instrument {
            keyswitch: None,
            name: header.name.clone(),
            samples: Vec::new(),
            regions: Vec::new(),
        };
        let mut local: HashMap<u16, usize> = HashMap::new();
        let (pglobal, plocals) = split(&pzones);
        for pz in plocals {
            let i = usize::from(pz.link?);
            let (from, to) = bag_range(
                i,
                file.instruments.len(),
                |i| file.instruments.get(i).map(|h| h.bag_index),
                &file.inst_bags,
            )?;
            let izones = self.zones(&file.inst_bags, &file.inst_gens, from, to)?;
            let (iglobal, ilocals) = split(&izones);
            for iz in ilocals {
                let pick = |l: Option<(u8, u8)>, g: Option<(u8, u8)>| l.or(g).unwrap_or((0, 127));
                let keys = intersect(
                    pick(pz.keys, pglobal.and_then(|z| z.keys)),
                    pick(iz.keys, iglobal.and_then(|z| z.keys)),
                );
                let vels = intersect(
                    pick(pz.vels, pglobal.and_then(|z| z.vels)),
                    pick(iz.vels, iglobal.and_then(|z| z.vels)),
                );
                let (Some(keys), Some(vels), Some(id)) = (keys, vels, iz.link) else {
                    continue;
                };
                let sample = match self.sample(id) {
                    SampleSlot::Loaded(s) => s,
                    SampleSlot::NoMemory => {
                        self.dropped_regions += 1;
                        continue;
                    }
                    SampleSlot::Unusable => continue,
                };
                let Some(h) = file.sample_headers.get(usize::from(id)) else {
                    continue;
                };
                let index = *local.entry(id).or_insert_with(|| {
                    inst.samples.push(Arc::clone(&sample));
                    inst.samples.len() - 1
                });
                let v = |o: u16, default: i16| -> i32 {
                    let base = i32::from(
                        iz.get(o)
                            .or(iglobal.and_then(|z| z.get(o)))
                            .unwrap_or(default),
                    );
                    if op::INSTRUMENT_ONLY.contains(&o) {
                        return base;
                    }
                    base + i32::from(pz.get(o).or(pglobal.and_then(|z| z.get(o))).unwrap_or(0))
                };
                if inst.regions.len() >= self.regions_left {
                    *over_limit = true;
                    return None;
                }
                inst.regions
                    .push(region(&v, keys, vels, index, sample.frames(), h));
            }
        }
        self.regions_left -= inst.regions.len();
        Some(inst)
    }
}

/// A region from the summed generator values `v(oper, default)`.
fn region(
    v: &dyn Fn(u16, i16) -> i32,
    keys: (u8, u8),
    vels: (u8, u8),
    sample: usize,
    frames: usize,
    h: &super::SampleHeader,
) -> Region {
    let env = |base: u16, sustain: f32| Envelope {
        delay: seconds(v(base, -12_000)),
        attack: seconds(v(base + 1, -12_000)),
        hold: seconds(v(base + 2, -12_000)),
        decay: seconds(v(base + 3, -12_000)),
        sustain,
        release: seconds(v(base + 5, -12_000)),
    };
    let amp_sustain = 10f32.powf(-(v(op::VOL_ENV + 4, 0).clamp(0, 1440) as f32) / 200.0);
    let mod_sustain = 1.0 - v(op::MOD_ENV + 4, 0).clamp(0, 1000) as f32 / 1000.0;
    let fc = v(op::FILTER_FC, 13_500).clamp(1500, 13_500);
    let env_cents = v(op::MOD_ENV_TO_FILTER_FC, 0).clamp(-12_000, 12_000) as f32;
    let filter = (fc < 13_500 || env_cents < 0.0).then(|| FilterParams {
        cutoff_hz: CENTS_REF_HZ * 2f32.powf(fc as f32 / 1200.0),
        resonance_db: v(op::FILTER_Q, 0).clamp(0, 960) as f32 / 10.0,
        velocity_cents: VELOCITY_TO_CUTOFF_CENTS,
        env_cents,
        env: env(op::MOD_ENV, mod_sustain),
    });
    let root = v(op::ROOT_KEY, -1);
    let root_key = if (0..=127).contains(&root) {
        root as u8
    } else if h.original_key <= 127 {
        h.original_key
    } else {
        60
    };
    let len = frames as i64;
    let addr = |base: i64, fine: u16, coarse: u16| {
        (base + i64::from(v(fine, 0)) + 32_768 * i64::from(v(coarse, 0))).clamp(0, len) as usize
    };
    // Loop points count from the sample's start. In an SF3 sample `start`
    // is a byte offset, so a loop point that is already relative is kept.
    let rel = |x: u32| {
        let r = i64::from(x) - i64::from(h.start);
        if h.kind & SAMPLE_COMPRESSED != 0 && !(0..=len).contains(&r) {
            i64::from(x)
        } else {
            r
        }
    };
    Region {
        keys,
        velocities: vels,
        sample,
        root_key,
        keytrack_cents: v(op::SCALE_TUNING, 100).clamp(0, 1200) as f32,
        tune_cents: (v(op::COARSE_TUNE, 0).clamp(-120, 120) * 100
            + v(op::FINE_TUNE, 0).clamp(-99, 99)
            + i32::from(h.correction)) as f32,
        gain_db: -(v(op::ATTENUATION, 0).clamp(0, 1440) as f32) / 10.0,
        pan: v(op::PAN, 0).clamp(-500, 500) as f32 / 500.0,
        amp_env: env(op::VOL_ENV, amp_sustain),
        velocity_gain: VelocityGain::Sf2Concave,
        filter,
        vibrato: Vibrato {
            delay: seconds(v(op::VIB_DELAY, -12_000)),
            freq_hz: CENTS_REF_HZ
                * 2f32.powf(v(op::VIB_FREQ, 0).clamp(-16_000, 4500) as f32 / 1200.0),
            depth_cents: v(op::VIB_LFO_TO_PITCH, 0).clamp(-12_000, 12_000) as f32,
        },
        loop_mode: match v(op::SAMPLE_MODES, 0) & 3 {
            1 => LoopMode::Continuous,
            3 => LoopMode::UntilRelease,
            _ => LoopMode::NoLoop,
        },
        start: addr(0, op::START_OFFSET, op::START_COARSE),
        end: addr(len, op::END_OFFSET, op::END_COARSE),
        loop_start: addr(
            rel(h.loop_start),
            op::LOOP_START_OFFSET,
            op::LOOP_START_COARSE,
        ),
        loop_end: addr(rel(h.loop_end), op::LOOP_END_OFFSET, op::LOOP_END_COARSE),
        // An exclusive class chokes its own class: group and "off by" alike.
        group: v(op::EXCLUSIVE_CLASS, 0).clamp(0, 127) as u32,
        off_by: v(op::EXCLUSIVE_CLASS, 0).clamp(0, 127) as u32,
        reverb_send: v(op::REVERB_SEND, 0).clamp(0, 1000) as f32 / 1000.0,
        chorus_send: v(op::CHORUS_SEND, 0).clamp(0, 1000) as f32 / 1000.0,
        ..Region::new(sample, frames)
    }
}

/// Every preset of a SoundFont. A preset with bad zones, or with no
/// playable region left, is dropped (with a warning for the former).
pub fn load_sf2(bytes: &[u8], opts: &LoadOptions) -> Result<SoundBank, Sf2Error> {
    let file = read_sf2(bytes)?;
    let mut loader = Loader {
        file: &file,
        opts: *opts,
        samples: HashMap::new(),
        bytes_used: 0,
        dropped_regions: 0,
        regions_left: opts.max_regions as usize,
        dropped_presets: 0,
        warnings: Vec::new(),
        ignored_seen: [false; op::COUNT],
    };
    if file.ignored_modulators > 0 {
        loader
            .warnings
            .push(LoadWarning::IgnoredModulators(file.ignored_modulators));
    }
    let mut presets = Vec::new();
    for (p, header) in file.presets.iter().enumerate() {
        let mut over_limit = false;
        let Some(inst) = loader.preset(p, &mut over_limit) else {
            if over_limit {
                loader.dropped_presets += 1;
                continue;
            }
            loader.warnings.push(LoadWarning::BadZone {
                preset: header.name.clone(),
            });
            continue;
        };
        let Ok(program) = u8::try_from(header.program) else {
            continue;
        };
        if inst.regions.is_empty() || program > 127 || header.bank > 128 {
            continue;
        }
        presets.push(Preset {
            // MSB · 128; the percussion bank 128 stays 128 · 128.
            bank: header.bank * 128,
            program,
            name: header.name.clone(),
            instrument: Arc::new(inst),
        });
    }
    if loader.dropped_presets > 0 {
        loader.warnings.push(LoadWarning::RegionLimit {
            dropped_presets: loader.dropped_presets,
        });
    }
    if loader.dropped_regions > 0 {
        loader.warnings.push(LoadWarning::MemoryLimit {
            dropped_regions: loader.dropped_regions,
        });
    }
    Ok(SoundBank {
        presets,
        warnings: loader.warnings,
    })
}
