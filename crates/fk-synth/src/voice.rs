//! One sounding note of one region (spec §4.4): 4-point Hermite
//! interpolation, loops, amplitude envelope, low-pass filter with its own
//! envelope, vibrato, constant-power pan and the reverb and chorus sends.
//! Allocation-free.

use std::sync::Arc;

use crate::dsp::{EnvelopeState, Lfo, LowPass, Stage};
use std::cell::Cell;

use crate::instrument::{Envelope, Instrument, LoopMode, OffMode, Region, Sample, VelocityGain};
use crate::stream::{Ring, Rings};

/// Frames between pitch and filter updates.
const CONTROL_FRAMES: usize = 16;
/// Reference of absolute cents (SoundFont): 0 cents = 8.176 Hz.
const CENTS_REF_HZ: f32 = 8.175_799;

/// How a voice starts.
#[derive(Clone, Copy, Debug)]
pub struct StartParams {
    pub out_rate: f32,
    /// Extra linear gain (the soft pedal).
    pub gain: f32,
}

/// The channel's influence on a voice, refreshed every block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceMods {
    pub gain: f32,
    /// −1..1, added to the region's pan.
    pub pan: f32,
    pub pitch_cents: f32,
    /// Vibrato depth added by the modulation wheel and pressure.
    pub vibrato_extra_cents: f32,
    /// Send levels 0–1 (CC91, CC93).
    pub reverb: f32,
    pub chorus: f32,
}

impl Default for VoiceMods {
    fn default() -> Self {
        VoiceMods {
            gain: 1.0,
            pan: 0.0,
            pitch_cents: 0.0,
            vibrato_extra_cents: 0.0,
            reverb: 0.0,
            chorus: 0.0,
        }
    }
}

/// The output a voice adds into: stereo dry, reverb and chorus buses of
/// the same length.
pub struct BusSlices<'a> {
    pub dry: [&'a mut [f32]; 2],
    pub reverb: [&'a mut [f32]; 2],
    pub chorus: [&'a mut [f32]; 2],
}

impl BusSlices<'_> {
    fn len(&self) -> usize {
        self.dry
            .iter()
            .chain(&self.reverb)
            .chain(&self.chorus)
            .map(|s| s.len())
            .min()
            .unwrap_or(0)
    }
}

/// A voice of the pool.
#[derive(Clone, Debug)]
pub struct Voice {
    instrument: Option<Arc<Instrument>>,
    region: usize,
    pub(crate) key: u8,
    pub(crate) channel: u8,
    pub(crate) group: usize,
    /// Start order, for stealing.
    pub(crate) age: u64,
    /// The key is up (the note may still be held by a pedal).
    pub(crate) key_up: bool,
    /// Held by the damper or sostenuto after its key went up.
    pub(crate) held: bool,
    pub(crate) sostenuto: bool,
    /// Frames spent in release.
    pub(crate) release_frames: u64,
    active: bool,
    pos: f64,
    start: usize,
    end: usize,
    loop_start: usize,
    loop_end: usize,
    looping: bool,
    loop_mode: LoopMode,
    /// Pitch without channel changes, in cents.
    base_cents: f32,
    /// Cents per key of the region, for shifts.
    keytrack: f32,
    rate_ratio: f64,
    gain: f32,
    pan: f32,
    env: EnvelopeState,
    filter: Option<VoiceFilter>,
    vibrato: Lfo,
    vibrato_depth: f32,
    reverb_send: f32,
    chorus_send: f32,
    /// Frames left and total of a fade-out, when fading.
    fade: Option<(u32, u32)>,
    out_rate: f32,
    increment: f64,
    /// The loop has wrapped at least once: the frames before its start
    /// are read from its end.
    wrapped: bool,
    /// A streamed sample's ring: (ring, request generation, first frame).
    pub(crate) ring: Option<(usize, u32, u64)>,
}

/// Where a streamed voice reads the frames past its sample's preload.
struct StreamView<'a> {
    /// `None`: no ring was free when the voice started.
    ring: Option<&'a Ring>,
    generation: u32,
    start: u64,
    resident: usize,
    starved: Cell<bool>,
}

#[derive(Clone, Copy, Debug)]
struct VoiceFilter {
    lp: [LowPass; 2],
    /// Cutoff in absolute cents, velocity included.
    cents: f32,
    resonance_db: f32,
    env_cents: f32,
    env: EnvelopeState,
}

impl Default for Voice {
    fn default() -> Self {
        Voice {
            instrument: None,
            region: 0,
            key: 0,
            channel: 0,
            group: 0,
            age: 0,
            key_up: false,
            held: false,
            sostenuto: false,
            release_frames: 0,
            active: false,
            pos: 0.0,
            start: 0,
            end: 0,
            loop_start: 0,
            loop_end: 0,
            looping: false,
            loop_mode: LoopMode::NoLoop,
            base_cents: 0.0,
            keytrack: 100.0,
            rate_ratio: 1.0,
            gain: 0.0,
            pan: 0.0,
            env: EnvelopeState::new(&Envelope::default(), 48_000.0),
            filter: None,
            vibrato: Lfo::new(0.0, 0.0, 48_000.0),
            vibrato_depth: 0.0,
            reverb_send: 0.0,
            chorus_send: 0.0,
            fade: None,
            out_rate: 48_000.0,
            increment: 1.0,
            wrapped: false,
            ring: None,
        }
    }
}

fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// `x` when finite, else `default`.
fn finite(x: f32, default: f32) -> f32 {
    if x.is_finite() { x } else { default }
}

fn velocity_gain(curve: &VelocityGain, vel: u8) -> f32 {
    let v = f32::from(vel.min(127)) / 127.0;
    match curve {
        VelocityGain::Sf2Concave => {
            // SoundFont 2.04: concave(x) = −20/96 · log10((1 − x)²) with
            // x = 1 − v, scaled to 960 cB: (v/127)² down to −96 dB.
            let concave = if v <= 0.0 {
                1.0
            } else {
                (-(40.0 / 96.0) * v.log10()).clamp(0.0, 1.0)
            };
            10f32.powf(-(960.0 * concave) / 200.0)
        }
        VelocityGain::Track(t) => {
            let t = finite(*t, 1.0).clamp(0.0, 1.0);
            1.0 - t + t * v * v
        }
        VelocityGain::Curve(table) => finite(
            table.get(usize::from(vel.min(127))).copied().unwrap_or(0.0),
            0.0,
        )
        .max(0.0),
    }
}

impl Voice {
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The current amplitude, for choosing a voice to steal.
    pub fn level(&self) -> f32 {
        if self.active {
            self.env.level() * self.gain
        } else {
            0.0
        }
    }

    /// The level a voice is judged by when stealing: a voice still in its
    /// delay, attack or hold counts at its peak, so a note that just
    /// started is not taken for the quietest.
    pub fn steal_level(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        match self.env.stage() {
            Stage::Delay | Stage::Attack | Stage::Hold => self.gain,
            _ => self.env.level() * self.gain,
        }
    }

    /// Frames left of a fade-out (`u32::MAX` when not fading).
    pub(crate) fn fade_left(&self) -> u32 {
        self.fade.map_or(u32::MAX, |(left, _)| left)
    }

    pub fn is_released(&self) -> bool {
        self.key_up && !self.held
    }

    /// Takes the instrument out of an ended voice.
    pub(crate) fn take_instrument(&mut self) -> Option<Arc<Instrument>> {
        self.instrument.take()
    }

    /// The region this voice plays.
    pub fn region_index(&self) -> usize {
        self.region
    }

    pub(crate) fn off_by(&self) -> u32 {
        self.region_ref().map_or(0, |r| r.off_by)
    }

    /// The `group` of the region this voice plays.
    pub(crate) fn region_group(&self) -> u32 {
        self.region_ref().map_or(0, |r| r.group)
    }

    /// Stops the voice because a region of its `off_by` group started:
    /// over `off_time` when the region gives one, else with its own
    /// release (`off_mode=normal`) or a `fade`-frame fade (fast).
    pub(crate) fn choke(&mut self, fade: u32) {
        let Some(r) = self.region_ref() else {
            self.fade_out(fade);
            return;
        };
        let (mode, time, release) = (r.off_mode, r.off_time, r.amp_env.release);
        let release_with = |v: &mut Voice, scale: f32| {
            // A one-shot ignores note-offs; a choke still releases it.
            if v.loop_mode == LoopMode::OneShot {
                v.loop_mode = LoopMode::NoLoop;
            }
            v.release(scale);
        };
        match (time, mode) {
            // A voice already releasing ignores a new release: it fades.
            (Some(t), _) if release > 0.0 && t > 0.0 && !self.is_released() => {
                release_with(self, t / release);
            }
            // Never a hard cut: at least the steal fade.
            (Some(t), _) => self.fade_out(((t * self.out_rate) as u32).max(fade).max(1)),
            (None, OffMode::Normal) => release_with(self, 1.0),
            (None, OffMode::Fast) => self.fade_out(fade),
        }
    }

    fn region_ref(&self) -> Option<&Region> {
        self.instrument.as_ref()?.regions.get(self.region)
    }

    /// Starts region `region` of `instrument` for `key` at `vel`. A region
    /// or sample that does not exist leaves the voice inactive. Returns the
    /// instrument the voice held before, for the caller to retire (never
    /// dropped here, so never freed on the audio thread).
    pub fn start(
        &mut self,
        instrument: &Arc<Instrument>,
        region: usize,
        key: u8,
        vel: u8,
        p: StartParams,
    ) -> Option<Arc<Instrument>> {
        let old = self.instrument.take();
        self.active = false;
        self.wrapped = false;
        self.fade = None;
        self.key_up = false;
        self.held = false;
        self.sostenuto = false;
        self.release_frames = 0;
        self.ring = None;
        let Some(r) = instrument.regions.get(region) else {
            return old;
        };
        let Some(sample) = instrument.samples.get(r.sample) else {
            return old;
        };
        let frames = sample.frames();
        let end = r.end.min(frames);
        let start = r.start.min(end);
        if end == start {
            return old;
        }
        let loop_ok = matches!(r.loop_mode, LoopMode::Continuous | LoopMode::UntilRelease)
            && start <= r.loop_start
            && r.loop_start < r.loop_end
            && r.loop_end <= end;
        self.loop_mode = if loop_ok || r.loop_mode == LoopMode::OneShot {
            r.loop_mode
        } else {
            LoopMode::NoLoop
        };
        self.looping = loop_ok;
        self.loop_start = r.loop_start;
        self.loop_end = r.loop_end;
        self.start = start;
        self.end = end;
        self.pos = start as f64;
        self.key = key;
        self.out_rate = if p.out_rate.is_finite() && p.out_rate > 0.0 {
            p.out_rate
        } else {
            48_000.0
        };
        self.rate_ratio = f64::from(sample.rate.max(1)) / f64::from(self.out_rate);
        // A future loader's non-finite values must not reach the buses.
        self.keytrack = finite(r.keytrack_cents, 100.0);
        let vel_cents = finite(r.pitch_veltrack_cents, 0.0) * f32::from(vel.min(127)) / 127.0;
        self.base_cents = (f32::from(key) - f32::from(r.root_key)) * self.keytrack
            + finite(r.tune_cents, 0.0)
            + vel_cents;
        let key_db = (f32::from(key) - f32::from(r.amp_keycenter)) * finite(r.amp_keytrack_db, 0.0);
        let gain = db_to_gain(finite(r.gain_db, 0.0) + key_db)
            * velocity_gain(&r.velocity_gain, vel)
            * r.xf.gain(key, vel)
            * p.gain;
        self.gain = if gain.is_finite() { gain.max(0.0) } else { 0.0 };
        self.pan = finite(r.pan, 0.0).clamp(-1.0, 1.0);
        self.env = EnvelopeState::new(&r.amp_env, self.out_rate);
        self.filter = r.filter.map(|f| {
            let base = 1200.0 * (f.cutoff_hz.max(1.0) / CENTS_REF_HZ).log2();
            let vel_shift = f.velocity_cents * (1.0 - f32::from(vel.min(127)) / 128.0);
            VoiceFilter {
                lp: [LowPass::new(), LowPass::new()],
                cents: base + vel_shift,
                resonance_db: f.resonance_db,
                env_cents: f.env_cents,
                env: EnvelopeState::new(&f.env, self.out_rate),
            }
        });
        self.vibrato = Lfo::new(r.vibrato.delay, r.vibrato.freq_hz, self.out_rate);
        self.vibrato_depth = r.vibrato.depth_cents;
        self.vibrato_depth = finite(self.vibrato_depth, 0.0);
        self.reverb_send = finite(r.reverb_send, 0.0).clamp(0.0, 1.0);
        self.chorus_send = finite(r.chorus_send, 0.0).clamp(0.0, 1.0);
        self.region = region;
        self.instrument = Some(Arc::clone(instrument));
        self.active = true;
        old
    }

    /// Plays to the sample's end whatever the region's loop says, already
    /// counted as released: a release-trigger voice has no note-off to
    /// wait for.
    pub(crate) fn play_as_one_shot(&mut self) {
        self.loop_mode = LoopMode::OneShot;
        self.looping = false;
        self.key_up = true;
    }

    /// Plays on as `key`: the pitch moves by the key difference, without a
    /// new attack (the sample, its position and the envelopes go on).
    pub(crate) fn shift(&mut self, key: u8) {
        self.base_cents += (f32::from(key) - f32::from(self.key)) * self.keytrack;
        self.key = key;
    }

    /// The key went up (or the pedal let it go): starts the release.
    pub fn release(&mut self, time_scale: f32) {
        if !self.active {
            return;
        }
        self.key_up = true;
        self.held = false;
        if self.loop_mode == LoopMode::OneShot {
            return;
        }
        self.env.release(time_scale);
        if let Some(f) = &mut self.filter {
            f.env.release(time_scale);
        }
        if self.loop_mode == LoopMode::UntilRelease {
            self.looping = false;
        }
    }

    /// Fades the voice out over `frames` frames, then ends it.
    pub fn fade_out(&mut self, frames: u32) {
        if !self.active {
            return;
        }
        if frames == 0 {
            self.active = false;
            return;
        }
        let left = self.fade.map_or(frames, |(l, _)| l.min(frames));
        self.fade = Some((left, frames));
    }

    pub fn is_fading(&self) -> bool {
        self.fade.is_some()
    }

    /// The sample value at integer index `i`, with the loop applied.
    #[inline]
    fn at(&self, sample: &Sample, view: Option<&StreamView<'_>>, i: i64, ch: usize) -> f32 {
        let mut i = i;
        if self.looping {
            let ls = self.loop_start as i64;
            let le = self.loop_end as i64;
            if i >= le {
                i = ls + (i - ls) % (le - ls);
            } else if i < ls && self.wrapped {
                i += le - ls;
            }
        }
        if i < self.start as i64 || i >= self.end as i64 {
            return 0.0;
        }
        let i = i as usize;
        match view {
            Some(v) if i >= v.resident => {
                if ch >= usize::from(sample.channels) {
                    return 0.0;
                }
                match v
                    .ring
                    .and_then(|r| r.frame(v.generation, v.start, i as u64, ch))
                {
                    Some(x) => x,
                    None => {
                        if !v.ring.is_some_and(|r| r.ended(v.generation)) {
                            v.starved.set(true);
                        }
                        0.0
                    }
                }
            }
            _ => sample.value(i, ch),
        }
    }

    #[inline]
    fn interpolate(&self, sample: &Sample, view: Option<&StreamView<'_>>, ch: usize) -> f32 {
        let base = self.pos.floor();
        let t = (self.pos - base) as f32;
        let i = base as i64;
        let x0 = self.at(sample, view, i - 1, ch);
        let x1 = self.at(sample, view, i, ch);
        let x2 = self.at(sample, view, i + 1, ch);
        let x3 = self.at(sample, view, i + 2, ch);
        let c1 = 0.5 * (x2 - x0);
        let c2 = x0 - 2.5 * x1 + 2.0 * x2 - 0.5 * x3;
        let c3 = 0.5 * (x3 - x0) + 1.5 * (x1 - x2);
        ((c3 * t + c2) * t + c1) * t + x1
    }

    /// Adds this voice into `out` for `out`'s length.
    pub fn render(&mut self, out: &mut BusSlices<'_>, mods: &VoiceMods) {
        self.render_streamed(out, mods, None);
    }

    /// Like `render`, reading a streamed sample's later frames from
    /// `rings`.
    pub(crate) fn render_streamed(
        &mut self,
        out: &mut BusSlices<'_>,
        mods: &VoiceMods,
        rings: Option<&Rings>,
    ) {
        if !self.active {
            return;
        }
        // Borrowed for the block: taken out and put back, so the render
        // touches no reference count.
        let Some(inst) = self.instrument.take() else {
            self.active = false;
            return;
        };
        self.render_with(&inst, out, mods, rings);
        self.instrument = Some(inst);
    }

    fn render_with(
        &mut self,
        inst: &Instrument,
        out: &mut BusSlices<'_>,
        mods: &VoiceMods,
        rings: Option<&Rings>,
    ) {
        let Some(sample) = inst
            .regions
            .get(self.region)
            .and_then(|r| inst.samples.get(r.sample))
        else {
            self.active = false;
            return;
        };
        // A streamed sample without a ring plays its preload, then silence.
        let resident = sample.resident_frames();
        let streamed = sample.stream.is_some();
        let ring = self.ring.and_then(|(r, g, s)| Some((rings?.get(r)?, g, s)));
        let view = streamed.then(|| StreamView {
            ring: ring.map(|(r, _, _)| r),
            generation: ring.map_or(0, |(_, g, _)| g),
            start: ring.map_or(u64::MAX, |(_, _, s)| s),
            resident,
            starved: Cell::new(false),
        });
        let view = view.as_ref();
        let stereo = sample.channels == 2;
        let pan = (self.pan + mods.pan).clamp(-1.0, 1.0);
        let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        let (gl, gr) = (angle.cos(), angle.sin());
        let gain = self.gain * mods.gain;
        let rev = (self.reverb_send + mods.reverb).clamp(0.0, 1.0);
        let cho = (self.chorus_send + mods.chorus).clamp(0.0, 1.0);
        let len = out.len();
        let mut n = 0;
        while n < len && self.active {
            // Control rate: pitch and filter.
            let vib = self.vibrato.advance(CONTROL_FRAMES)
                * (self.vibrato_depth + mods.vibrato_extra_cents);
            let cents = self.base_cents + mods.pitch_cents + vib;
            let inc = self.rate_ratio * 2f64.powf(f64::from(cents) / 1200.0);
            self.increment = if inc.is_finite() {
                inc.clamp(0.0, 1024.0)
            } else {
                0.0
            };
            if let Some(f) = &mut self.filter {
                let c = f.cents + f.env_cents * f.env.level();
                let hz = CENTS_REF_HZ * 2f32.powf(c / 1200.0);
                for lp in &mut f.lp {
                    lp.set(hz, f.resonance_db, self.out_rate);
                }
            }
            let stop = (n + CONTROL_FRAMES).min(len);
            while n < stop {
                let mut amp = self.env.tick() * gain;
                if let Some(f) = &mut self.filter {
                    f.env.tick();
                }
                if let Some((left, total)) = self.fade {
                    amp *= left as f32 / total.max(1) as f32;
                    if left <= 1 {
                        self.active = false;
                    }
                    self.fade = Some((left.saturating_sub(1), total));
                }
                if self.env.finished() {
                    self.active = false;
                }
                // Time held by a pedal does not count toward the tail limit.
                if self.is_released() {
                    self.release_frames += 1;
                }
                let (mut l, mut r) = if stereo {
                    (
                        self.interpolate(sample, view, 0),
                        self.interpolate(sample, view, 1),
                    )
                } else {
                    let v = self.interpolate(sample, view, 0);
                    (v, v)
                };
                if let Some(f) = &mut self.filter {
                    let [a, b] = &mut f.lp;
                    l = a.process(l);
                    r = if stereo { b.process(r) } else { l };
                }
                let (l, r) = (l * amp * gl, r * amp * gr);
                for (bus, scale) in [
                    (&mut out.dry, 1.0),
                    (&mut out.reverb, rev),
                    (&mut out.chorus, cho),
                ] {
                    let [bl, br] = bus;
                    if let Some(x) = bl.get_mut(n) {
                        *x += l * scale;
                    }
                    if let Some(x) = br.get_mut(n) {
                        *x += r * scale;
                    }
                }
                self.pos += self.increment;
                if self.looping {
                    let le = self.loop_end as f64;
                    if self.pos >= le {
                        self.wrapped = true;
                        let ls = self.loop_start as f64;
                        let len = (self.loop_end - self.loop_start) as f64;
                        self.pos = ls + (self.pos - ls) % len;
                    }
                } else if self.pos >= self.end as f64 {
                    self.active = false;
                }
                n += 1;
                if !self.active {
                    break;
                }
            }
        }
        if let Some(v) = view {
            if v.starved.get()
                && let Some(r) = rings
            {
                r.underrun();
            }
            if let Some((ring, _, start)) = ring {
                // Frames before the one the next block interpolates from
                // are no longer needed.
                let needed = (self.pos.floor() as u64).saturating_sub(1);
                ring.release_to(needed.saturating_sub(start));
            }
        }
    }
}
