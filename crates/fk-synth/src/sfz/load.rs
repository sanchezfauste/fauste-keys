//! SFZ regions into one instrument (spec §4.4): opcodes in their units
//! (plan 3b "SFZ units"), samples decoded once each, limits applied.
//! What cannot be used is dropped with a warning.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fk_model::config::SampleStorage;

use super::{SfzRegion, parse_sfz};
use crate::LoadOptions;
use crate::decode::{DecodeError, decode_audio};
use crate::instrument::{
    Envelope, FilterParams, Instrument, KeySwitch, LoadWarning, LoopMode, OffMode, Preset, Region,
    Sample, SoundBank, Trigger, VelocityGain,
};
use crate::stream::{decode_pcm, register, wav_layout};

/// Where an instrument's text and samples come from.
pub trait FileSource {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>>;
    /// The file's size, when known without reading it; lets the loader
    /// skip a file that could never fit.
    fn size(&self, _path: &Path) -> Option<u64> {
        None
    }
    /// Up to `len` bytes from `offset` (fewer at the end of the file,
    /// none past it).
    fn read_range(&self, path: &Path, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        let all = self.read(path)?;
        let start = usize::try_from(offset).unwrap_or(usize::MAX).min(all.len());
        let end = start.saturating_add(len).min(all.len());
        Ok(all.get(start..end).map(<[u8]>::to_vec).unwrap_or_default())
    }
}

/// The file system.
pub struct DiskFiles;

impl FileSource for DiskFiles {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn size(&self, path: &Path) -> Option<u64> {
        std::fs::metadata(path).ok().map(|m| m.len())
    }

    fn read_range(&self, path: &Path, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(path)?;
        f.seek(SeekFrom::Start(offset))?;
        let mut out = Vec::with_capacity(len.min(1 << 24));
        f.take(len as u64).read_to_end(&mut out)?;
        Ok(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SfzError {
    #[error("the SFZ file could not be read")]
    Unreadable,
    #[error("the SFZ file has no playable region")]
    NoRegions,
}

/// Loads the instrument at `path`: one preset, bank 0, program 0, named
/// after the file stem.
pub fn load_sfz(
    path: &Path,
    files: &dyn FileSource,
    opts: &LoadOptions,
) -> Result<SoundBank, SfzError> {
    if files
        .size(path)
        .is_some_and(|n| n > opts.max_sfz_text_bytes)
    {
        return Err(SfzError::Unreadable);
    }
    let root = files.read(path).map_err(|_| SfzError::Unreadable)?;
    let root = String::from_utf8_lossy(&root);
    let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
    let mut include = |p: &str| -> Option<String> {
        let p = dir.join(clean_path(p));
        if files.size(&p).is_some_and(|n| n > opts.max_sfz_text_bytes) {
            return None;
        }
        let bytes = files.read(&p).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let text = parse_sfz(&root, &mut include, opts.max_sfz_text_bytes);

    let mut l = Loader {
        dir: &dir,
        files,
        opts,
        warnings: text.warnings.into_iter().map(LoadWarning::Text).collect(),
        samples: Vec::new(),
        cache: HashMap::new(),
        bytes_used: 0,
        unknown: Vec::new(),
        switch: Switch::default(),
        no_memory: 0,
    };
    let limit = usize::try_from(opts.max_regions).unwrap_or(usize::MAX);
    let regions: Vec<Region> = text
        .regions
        .iter()
        .take(limit)
        .filter_map(|r| l.region(r))
        .collect();
    let dropped = text.regions.len().saturating_sub(limit);
    if dropped > 0 {
        l.warnings.push(LoadWarning::TooManyRegions { dropped });
    }
    if l.no_memory > 0 {
        l.warnings.push(LoadWarning::MemoryLimit {
            dropped_regions: l.no_memory,
        });
    }
    for (name, count) in std::mem::take(&mut l.unknown) {
        l.warnings.push(LoadWarning::UnknownOpcode { name, count });
    }
    if regions.is_empty() {
        return Err(SfzError::NoRegions);
    }
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let instrument = Instrument::new(&name, l.samples, regions, l.switch.build());
    Ok(SoundBank {
        presets: vec![Preset {
            bank: 0,
            program: 0,
            name,
            instrument: Arc::new(instrument),
        }],
        warnings: l.warnings,
    })
}

/// A sample file, once looked at.
#[derive(Clone, Copy)]
enum Slot {
    Loaded {
        index: usize,
        looped: Option<(u32, u32)>,
    },
    Unusable,
    NoMemory,
}

#[derive(Default)]
struct Switch {
    lo: Option<u8>,
    hi: Option<u8>,
    default: Option<u8>,
}

impl Switch {
    fn build(&self) -> Option<KeySwitch> {
        let (lo, hi) = match (self.lo, self.hi) {
            (None, None) => return None,
            (lo, hi) => (lo.or(hi)?, hi.or(lo)?),
        };
        Some(KeySwitch {
            lo: lo.min(hi),
            hi: lo.max(hi),
            default: self.default,
        })
    }
}

struct Loader<'a> {
    dir: &'a Path,
    files: &'a dyn FileSource,
    opts: &'a LoadOptions,
    warnings: Vec<LoadWarning>,
    samples: Vec<Arc<Sample>>,
    cache: HashMap<PathBuf, Slot>,
    bytes_used: u64,
    /// Unknown opcode names with their counts, in first-seen order.
    unknown: Vec<(String, usize)>,
    switch: Switch,
    /// Regions dropped because their sample passed the memory limit.
    no_memory: usize,
}

impl Loader<'_> {
    fn unsupported(&mut self, opcode: &str, value: &str) {
        let w = LoadWarning::UnsupportedValue {
            opcode: opcode.to_owned(),
            value: value.to_owned(),
        };
        if !self.warnings.contains(&w) {
            self.warnings.push(w);
        }
    }

    fn unknown(&mut self, name: &str) {
        match self.unknown.iter_mut().find(|(n, _)| n == name) {
            Some((_, c)) => *c += 1,
            None => self.unknown.push((name.to_owned(), 1)),
        }
    }

    fn sample(&mut self, written: &str) -> Slot {
        let path = self.dir.join(written);
        if let Some(slot) = self.cache.get(&path) {
            return *slot;
        }
        let slot = self.decode(&path, written);
        self.cache.insert(path, slot);
        slot
    }

    fn decode(&mut self, path: &Path, written: &str) -> Slot {
        if let Some(slot) = self.stream(path, written) {
            return slot;
        }
        match self.decode_full(path, written) {
            Ok((sample, looped)) => {
                self.bytes_used += sample.bytes() as u64;
                self.samples.push(Arc::new(sample));
                Slot::Loaded {
                    index: self.samples.len() - 1,
                    looped,
                }
            }
            Err(slot) => slot,
        }
    }

    /// A PCM WAV file larger than the streaming threshold once decoded:
    /// only its preload is read. `None` when it does not stream.
    fn stream(&mut self, path: &Path, written: &str) -> Option<Slot> {
        let threshold = self.opts.stream_threshold_bytes;
        let wav = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
        if threshold == 0 || !wav {
            return None;
        }
        let layout = wav_layout(self.files, path)?;
        let per_value: u64 = match self.opts.storage {
            SampleStorage::F32 => 4,
            SampleStorage::I16 => 2,
        };
        let decoded = layout
            .frames
            .saturating_mul(u64::from(layout.channels))
            .saturating_mul(per_value);
        if decoded <= threshold {
            return None;
        }
        let ch = usize::from(layout.channels);
        let preload = self
            .opts
            .preload_frames
            .min(usize::try_from(layout.frames).unwrap_or(usize::MAX));
        let bytes = self
            .files
            .read_range(
                path,
                layout.data_offset,
                preload * ch * layout.format.bytes(),
            )
            .ok()?;
        let mut values = vec![0.0; preload * ch];
        let n = decode_pcm(&bytes, layout.format, layout.channels, &mut values);
        values.truncate(n * ch);
        let mut sample = Sample::from_f32(
            written,
            layout.rate,
            layout.channels,
            &values,
            self.opts.storage,
        );
        let size = sample.bytes() as u64;
        if self.bytes_used.saturating_add(size) > self.opts.max_sample_bytes {
            return Some(Slot::NoMemory);
        }
        sample.stream = Some(register(path.to_path_buf(), layout, n));
        self.bytes_used += size;
        self.samples.push(Arc::new(sample));
        Some(Slot::Loaded {
            index: self.samples.len() - 1,
            looped: layout.looped,
        })
    }

    /// Loads a streamed sample fully in its place (a region loops past
    /// its preload); `false` when it does not fit.
    fn promote(&mut self, index: usize) -> bool {
        let Some(old) = self.samples.get(index).cloned() else {
            return false;
        };
        let Some(source) = old.stream.clone() else {
            return true;
        };
        let old_bytes = old.bytes() as u64;
        self.bytes_used = self.bytes_used.saturating_sub(old_bytes);
        match self.decode_full(&source.path, &old.name) {
            Ok((sample, _)) => {
                self.bytes_used += sample.bytes() as u64;
                if let Some(slot) = self.samples.get_mut(index) {
                    *slot = Arc::new(sample);
                }
                true
            }
            Err(_) => {
                self.bytes_used += old_bytes;
                false
            }
        }
    }

    /// Decodes a whole file; checks it fits but does not count it.
    fn decode_full(
        &mut self,
        path: &Path,
        written: &str,
    ) -> Result<(Sample, Option<(u32, u32)>), Slot> {
        let left = self.opts.max_sample_bytes.saturating_sub(self.bytes_used);
        // The decoder counts `f32` values; i16 storage halves the cost.
        let budget = match self.opts.storage {
            SampleStorage::F32 => left,
            SampleStorage::I16 => left.saturating_mul(2),
        };
        // No sample format stores a value in more than 8 bytes.
        if self
            .files
            .size(path)
            .is_some_and(|n| n > budget.saturating_mul(2).saturating_add(1 << 16))
        {
            return Err(Slot::NoMemory);
        }
        let Ok(bytes) = self.files.read(path) else {
            self.warnings
                .push(LoadWarning::MissingSample(written.to_owned()));
            return Err(Slot::Unusable);
        };
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let decoded = match decode_audio(&bytes, &ext, budget) {
            Ok(d) => d,
            Err(DecodeError::TooLarge) => return Err(Slot::NoMemory),
            Err(_) => {
                self.warnings
                    .push(LoadWarning::UndecodableSample(written.to_owned()));
                return Err(Slot::Unusable);
            }
        };
        let sample = Sample::from_f32(
            written,
            decoded.rate,
            decoded.channels,
            &decoded.samples,
            self.opts.storage,
        );
        let bytes = sample.bytes() as u64;
        if self.bytes_used.saturating_add(bytes) > self.opts.max_sample_bytes {
            return Err(Slot::NoMemory);
        }
        Ok((sample, decoded.loop_points))
    }

    fn region(&mut self, r: &SfzRegion) -> Option<Region> {
        let get = |name: &str| {
            r.opcodes
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
        };
        // Regions this version cannot play right are skipped before their
        // sample is loaded: kept off the keyboard (key -1), or started by a
        // controller.
        for (name, value) in &r.opcodes {
            match name.as_str() {
                "key" | "hikey" if int(value) == Some(-1) => return None,
                n if n.starts_with("on_locc") || n.starts_with("on_hicc") => {
                    self.unsupported(name, value);
                    return None;
                }
                _ => {}
            }
        }
        let written = get("sample")?;
        if written.starts_with('*') {
            self.unsupported("sample", written);
            return None;
        }
        let written = clean_path(&format!("{}{written}", get("default_path").unwrap_or("")));
        let (index, looped) = match self.sample(&written) {
            Slot::Loaded { index, looped } => (index, looped),
            Slot::Unusable => return None,
            Slot::NoMemory => {
                self.no_memory += 1;
                return None;
            }
        };
        let frames = self.samples.get(index).map_or(0, |s| s.frames());
        let mut region = Region::new(index, frames);
        let mut m = Mapped::default();
        for (name, value) in &r.opcodes {
            if !self.opcode(&mut region, &mut m, name, value) {
                self.unsupported(name, value);
            }
        }
        region.tune_cents = m.transpose * 100.0 + m.tune;
        region.loop_mode = m.loop_mode.unwrap_or(if looped.is_some() {
            LoopMode::Continuous
        } else {
            LoopMode::NoLoop
        });
        let (file_ls, file_le) = looped.map_or((0, frames), |(s, e)| (s as usize, e as usize));
        region.loop_end = m.loop_end.unwrap_or(file_le).min(frames);
        region.loop_start = m.loop_start.unwrap_or(file_ls).min(region.loop_end);
        region.start = region.start.min(frames);
        let loops_past_preload = matches!(
            region.loop_mode,
            LoopMode::Continuous | LoopMode::UntilRelease
        ) && self
            .samples
            .get(index)
            .and_then(|s| s.stream.as_ref())
            .is_some_and(|s| region.loop_end > s.preload);
        if loops_past_preload && !self.promote(index) {
            self.no_memory += 1;
            return None;
        }
        if !m.points.is_empty() {
            region.velocity_gain = VelocityGain::Curve(Box::new(curve(&m.points)));
        } else if let Some(t) = m.veltrack {
            region.velocity_gain = VelocityGain::Track(t);
        }
        if let (Some(cutoff), true) = (m.cutoff, m.lowpass) {
            region.filter = Some(FilterParams {
                cutoff_hz: cutoff * 2f32.powf(m.fil_veltrack / 1200.0),
                resonance_db: m.resonance,
                velocity_cents: -m.fil_veltrack,
                env_cents: 0.0,
                env: Envelope::default(),
            });
        }
        Some(region)
    }

    /// Applies one opcode; `false` when its value cannot be used.
    fn opcode(&mut self, r: &mut Region, m: &mut Mapped, name: &str, v: &str) -> bool {
        let env = &mut r.amp_env;
        match name {
            "sample" | "default_path" => {}
            "key" => match note(v) {
                Some(k) => {
                    r.keys = (k, k);
                    r.root_key = k;
                }
                None => return false,
            },
            "lokey" => {
                let k = note(v).or_else(|| (int(v) == Some(-1)).then_some(0));
                return set(k, |k| r.keys.0 = k);
            }
            "hikey" => return set(note(v), |k| r.keys.1 = k),
            "lovel" => return set(byte(v), |x| r.velocities.0 = x),
            "hivel" => return set(byte(v), |x| r.velocities.1 = x),
            "pitch_keycenter" => return set(note(v), |k| r.root_key = k),
            "pitch_keytrack" => {
                return set(num(v, -1200.0, 1200.0), |x| r.keytrack_cents = x);
            }
            "transpose" => return set(num(v, -127.0, 127.0), |x| m.transpose = x),
            "tune" => return set(num(v, -9600.0, 9600.0), |x| m.tune = x),
            "volume" => return set(num(v, -144.0, 12.0), |x| r.gain_db = x),
            "amp_veltrack" => {
                return set(num(v, -100.0, 100.0), |x| m.veltrack = Some(x / 100.0));
            }
            "pan" => return set(num(v, -100.0, 100.0), |x| r.pan = x / 100.0),
            "ampeg_delay" => return set(num(v, 0.0, 100.0), |x| env.delay = x),
            "ampeg_attack" => return set(num(v, 0.0, 100.0), |x| env.attack = x),
            "ampeg_hold" => return set(num(v, 0.0, 100.0), |x| env.hold = x),
            "ampeg_decay" => return set(num(v, 0.0, 100.0), |x| env.decay = x),
            "ampeg_sustain" => return set(num(v, 0.0, 100.0), |x| env.sustain = x / 100.0),
            "ampeg_release" => return set(num(v, 0.0, 100.0), |x| env.release = x),
            "loop_mode" => {
                m.loop_mode = Some(match v {
                    "no_loop" => LoopMode::NoLoop,
                    "one_shot" => LoopMode::OneShot,
                    "loop_continuous" => LoopMode::Continuous,
                    "loop_sustain" => LoopMode::UntilRelease,
                    _ => return false,
                });
            }
            "loop_start" => return set(frame(v), |x| m.loop_start = Some(x)),
            "loop_end" => return set(frame(v), |x| m.loop_end = Some(x.saturating_add(1))),
            "offset" => return set(frame(v), |x| r.start = x),
            "trigger" => match v {
                "attack" => r.trigger = Trigger::Attack,
                "first" => r.trigger = Trigger::First,
                "legato" => r.trigger = Trigger::Legato,
                "release" | "release_key" => r.trigger = Trigger::Release,
                _ => return false,
            },
            "rt_decay" => return set(num(v, 0.0, 200.0), |x| r.rt_decay_db = x),
            "seq_length" => return set(count(v), |x| r.seq.0 = x),
            "seq_position" => return set(count(v), |x| r.seq.1 = x),
            "lorand" => return set(num(v, 0.0, 1.0), |x| r.rand.0 = x),
            "hirand" => return set(num(v, 0.0, 1.0), |x| r.rand.1 = x),
            "group" => return set(id(v), |x| r.group = x),
            "off_by" => return set(id(v), |x| r.off_by = x),
            "fil_type" => {
                m.lowpass = v == "lpf_2p";
                return m.lowpass;
            }
            "cutoff" => return set(num(v, 1.0, 100_000.0), |x| m.cutoff = Some(x)),
            "resonance" => return set(num(v, 0.0, 40.0), |x| m.resonance = x),
            "fil_veltrack" => return set(num(v, -9600.0, 9600.0), |x| m.fil_veltrack = x),
            "sw_last" => return set(note(v), |k| r.sw_last = Some(k)),
            "sw_lokey" => return set(note(v), |k| self.switch.lo = Some(k)),
            "sw_hikey" => return set(note(v), |k| self.switch.hi = Some(k)),
            "sw_default" => return set(note(v), |k| self.switch.default = Some(k)),
            "xfin_lokey" => return set(note(v), |k| r.xf.key_in.0 = k),
            "xfin_hikey" => return set(note(v), |k| r.xf.key_in.1 = k),
            "xfout_lokey" => return set(note(v), |k| r.xf.key_out.0 = k),
            "xfout_hikey" => return set(note(v), |k| r.xf.key_out.1 = k),
            "xfin_lovel" => return set(byte(v), |x| r.xf.vel_in.0 = x),
            "xfin_hivel" => return set(byte(v), |x| r.xf.vel_in.1 = x),
            "xfout_lovel" => return set(byte(v), |x| r.xf.vel_out.0 = x),
            "xfout_hivel" => return set(byte(v), |x| r.xf.vel_out.1 = x),
            "xf_keycurve" => return set(curve_kind(v), |p| r.xf.key_power = p),
            "xf_velcurve" => return set(curve_kind(v), |p| r.xf.vel_power = p),
            "amp_keytrack" => return set(num(v, -96.0, 96.0), |x| r.amp_keytrack_db = x),
            "amp_keycenter" => return set(note(v), |k| r.amp_keycenter = k),
            "pitch_veltrack" => {
                return set(num(v, -9600.0, 9600.0), |x| r.pitch_veltrack_cents = x);
            }
            "polyphony" => return set(voices(v), |n| r.polyphony = Some(n)),
            "note_polyphony" => return set(voices(v), |n| r.note_polyphony = Some(n)),
            "off_mode" => match v {
                "fast" => r.off_mode = OffMode::Fast,
                "normal" => r.off_mode = OffMode::Normal,
                _ => return false,
            },
            "off_time" => return set(num(v, 0.0, 100.0), |x| r.off_time = Some(x)),
            other if other.starts_with("locc") || other.starts_with("hicc") => {
                let (Some(cc), Some(x)) = (other.get(4..).and_then(byte), byte(v)) else {
                    return false;
                };
                let lo = other.starts_with("locc");
                match r.cc_ranges.iter_mut().find(|(n, _, _)| *n == cc) {
                    Some((_, l, h)) => *(if lo { l } else { h }) = x,
                    None => r.cc_ranges.push(if lo { (cc, x, 127) } else { (cc, 0, x) }),
                }
            }
            other => match other
                .strip_prefix("amp_velcurve_")
                .map(|n| (byte(n), num(v, 0.0, 1.0)))
            {
                Some((Some(n), Some(g))) => m.points.push((n, g)),
                Some(_) => return false,
                None => self.unknown(other),
            },
        }
        true
    }
}

/// Opcode values that combine after all are read.
struct Mapped {
    transpose: f32,
    tune: f32,
    veltrack: Option<f32>,
    points: Vec<(u8, f32)>,
    loop_mode: Option<LoopMode>,
    loop_start: Option<usize>,
    loop_end: Option<usize>,
    lowpass: bool,
    cutoff: Option<f32>,
    resonance: f32,
    fil_veltrack: f32,
}

impl Default for Mapped {
    fn default() -> Self {
        Mapped {
            transpose: 0.0,
            tune: 0.0,
            veltrack: None,
            points: Vec::new(),
            loop_mode: None,
            loop_start: None,
            loop_end: None,
            lowpass: true,
            cutoff: None,
            resonance: 0.0,
            fil_veltrack: 0.0,
        }
    }
}

fn set<T>(value: Option<T>, apply: impl FnOnce(T)) -> bool {
    value.map(apply).is_some()
}

/// A finite number, clamped to `lo..=hi`.
fn num(v: &str, lo: f32, hi: f32) -> Option<f32> {
    v.parse::<f32>()
        .ok()
        .filter(|x| x.is_finite())
        .map(|x| x.clamp(lo, hi))
}

fn int(v: &str) -> Option<i64> {
    v.parse::<i64>().ok()
}

fn byte(v: &str) -> Option<u8> {
    int(v)
        .and_then(|x| u8::try_from(x).ok())
        .filter(|x| *x <= 127)
}

fn frame(v: &str) -> Option<usize> {
    int(v).and_then(|x| usize::try_from(x).ok())
}

/// `power` (true) or `gain` (false).
fn curve_kind(v: &str) -> Option<bool> {
    match v {
        "power" => Some(true),
        "gain" => Some(false),
        _ => None,
    }
}

/// A voice limit, 1–256.
fn voices(v: &str) -> Option<u32> {
    count(v).map(|n| n.min(256))
}

fn count(v: &str) -> Option<u32> {
    int(v)
        .and_then(|x| u32::try_from(x).ok())
        .filter(|x| *x >= 1)
}

fn id(v: &str) -> Option<u32> {
    int(v).and_then(|x| u32::try_from(x).ok())
}

/// A key as a number or a note name (`c4` = 60, `#` sharp, `b` flat,
/// octave −1..9).
fn note(v: &str) -> Option<u8> {
    if let Some(k) = byte(v) {
        return Some(k);
    }
    let v = v.to_ascii_lowercase();
    let mut chars = v.chars();
    let base = match chars.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, rest) = match rest.chars().next() {
        Some('#') => (1, rest.get(1..)?),
        Some('b') => (-1, rest.get(1..)?),
        _ => (0, rest),
    };
    let octave = rest.parse::<i32>().ok().filter(|o| (-1..=9).contains(o))?;
    u8::try_from((octave + 1) * 12 + base + shift)
        .ok()
        .filter(|k| *k <= 127)
}

/// A velocity table through `points`, with 0 → 0 and 127 → 1 where the
/// file gives no value.
fn curve(points: &[(u8, f32)]) -> [f32; 128] {
    let mut pts: Vec<(u8, f32)> = Vec::with_capacity(points.len() + 2);
    for &(v, g) in points.iter().rev() {
        if !pts.iter().any(|(x, _)| *x == v) {
            pts.push((v, g));
        }
    }
    if !pts.iter().any(|(x, _)| *x == 0) {
        pts.push((0, 0.0));
    }
    if !pts.iter().any(|(x, _)| *x == 127) {
        pts.push((127, 1.0));
    }
    pts.sort_by_key(|(v, _)| *v);
    let mut table = [0.0; 128];
    for (v, out) in table.iter_mut().enumerate() {
        let v = v as f32;
        let after = pts
            .iter()
            .position(|(x, _)| f32::from(*x) >= v)
            .unwrap_or(0);
        let (x1, g1) = pts.get(after).copied().unwrap_or((127, 1.0));
        let (x0, g0) = after
            .checked_sub(1)
            .and_then(|i| pts.get(i))
            .copied()
            .unwrap_or((x1, g1));
        let span = f32::from(x1) - f32::from(x0);
        *out = if span > 0.0 {
            g0 + (g1 - g0) * (v - f32::from(x0)) / span
        } else {
            g1
        };
    }
    table
}

/// Backslashes to slashes, as SFZ files written on any system use both.
fn clean_path(p: &str) -> String {
    p.trim().replace('\\', "/")
}
