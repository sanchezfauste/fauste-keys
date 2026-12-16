//! The drawbar organ (Phase 7 design §7.3, R59): additive sines, one per
//! drawbar, with the top octave folded back; a short ramp at key down and
//! up; key click; percussion on the first note of a legato phrase; and
//! vibrato or chorus from a delay line swept by a slow sine. Made with its
//! buffers, it never allocates.

use std::f32::consts::TAU;

use fk_model::organ::{Decay, FOOTAGE_RATIOS, Harmonic, OrganSettings, Scanner, drawbar_gain};

/// A drawbar's pitch above this folds down by octaves.
pub const FOLD_HZ: f32 = 5900.0;
/// The ramp at key down and up.
const RAMP_S: f32 = 0.003;
/// One key's level with one drawbar full out.
const KEY_GAIN: f32 = 0.08;
/// The key click's level at 100 % and its decay.
const CLICK_GAIN: f32 = 0.3;
const CLICK_S: f32 = 0.001;
/// Time for the percussion to fall 60 dB.
const PERC_FAST_S: f32 = 0.3;
const PERC_SLOW_S: f32 = 1.5;
/// The scanner's sweep rate, centre delay and depths.
const SCANNER_HZ: f32 = 6.9;
const SCANNER_BASE_S: f32 = 0.0005;
const SCANNER_DEPTH_S: [f32; 3] = [0.0003, 0.0006, 0.001];

#[derive(Clone, Copy, Default)]
struct Key {
    /// The level now and where it ramps to (0 or 1).
    amp: f32,
    target: f32,
    phases: [f32; 9],
    incs: [f32; 9],
    perc_phase: f32,
    perc_inc: f32,
    /// This key struck the percussion.
    perc: bool,
    click: f32,
}

impl Key {
    fn active(&self) -> bool {
        self.amp > 0.0 || self.target > 0.0
    }
}

/// Cycles per frame of `hz`, folded below [`FOLD_HZ`].
fn increment(mut hz: f32, rate: f32) -> f32 {
    while hz > FOLD_HZ {
        hz /= 2.0;
    }
    hz / rate
}

pub struct Organ {
    rate: f32,
    keys: [Key; 128],
    gains: [f32; 9],
    settings: OrganSettings,
    ramp_step: f32,
    click_coef: f32,
    perc_env: f32,
    perc_coef: f32,
    perc_gain: f32,
    /// Keys down (for the legato rule).
    down: u32,
    noise: u32,
    delay: Vec<f32>,
    write: usize,
    lfo: f32,
}

impl Organ {
    pub fn new(rate: u32, _max_block: usize) -> Organ {
        let r = rate.max(1) as f32;
        let delay_len = (r * 0.004).ceil() as usize + 4;
        let mut o = Organ {
            rate: r,
            keys: [Key::default(); 128],
            gains: [0.0; 9],
            settings: OrganSettings::default(),
            ramp_step: 1.0 / (RAMP_S * r).max(1.0),
            click_coef: (-1.0 / (CLICK_S * r)).exp(),
            perc_env: 0.0,
            perc_coef: 0.0,
            perc_gain: 0.0,
            down: 0,
            noise: 0x1234_5678,
            delay: vec![0.0; delay_len],
            write: 0,
            lfo: 0.0,
        };
        o.set(&OrganSettings::default());
        o
    }

    pub fn set(&mut self, s: &OrganSettings) {
        let mut s = *s;
        s.sanitize();
        let old_harmonic = self.settings.percussion.harmonic;
        self.settings = s;
        for (g, level) in self.gains.iter_mut().zip(s.drawbars) {
            *g = drawbar_gain(level) * KEY_GAIN;
        }
        let fall = match s.percussion.decay {
            Decay::Fast => PERC_FAST_S,
            Decay::Slow => PERC_SLOW_S,
        };
        // −60 dB over `fall`.
        self.perc_coef = (-6.9078 / (fall * self.rate)).exp();
        self.perc_gain = if s.percussion.soft { 0.5 } else { 1.0 } * KEY_GAIN;
        if old_harmonic != s.percussion.harmonic {
            for (k, key) in self.keys.iter_mut().enumerate() {
                key.perc_inc =
                    increment(hz(k as u8) * perc_ratio(s.percussion.harmonic), self.rate);
            }
        }
    }

    pub fn note_on(&mut self, key: u8) {
        let k = usize::from(key & 127);
        let first = self.down == 0;
        let s = self.settings;
        let rate = self.rate;
        let Some(state) = self.keys.get_mut(k) else {
            return;
        };
        if state.target == 0.0 {
            self.down += 1;
        }
        let f = hz(k as u8);
        for (inc, ratio) in state.incs.iter_mut().zip(FOOTAGE_RATIOS) {
            *inc = increment(f * ratio, rate);
        }
        state.perc_inc = increment(f * perc_ratio(s.percussion.harmonic), rate);
        if !state.active() {
            state.phases = [0.0; 9];
            state.perc_phase = 0.0;
        }
        state.target = 1.0;
        state.click = f32::from(s.click) / 100.0;
        state.perc = first && s.percussion.on;
        if state.perc {
            self.perc_env = 1.0;
        }
    }

    pub fn note_off(&mut self, key: u8) {
        if let Some(state) = self.keys.get_mut(usize::from(key & 127))
            && state.target > 0.0
        {
            state.target = 0.0;
            self.down = self.down.saturating_sub(1);
        }
    }

    /// Every key up.
    pub fn all_off(&mut self) {
        for k in &mut self.keys {
            k.target = 0.0;
        }
        self.down = 0;
    }

    /// Silent at once, the scanner's line cleared.
    pub fn silence(&mut self) {
        for k in &mut self.keys {
            *k = Key::default();
        }
        self.down = 0;
        self.delay.fill(0.0);
    }

    pub fn is_active(&self) -> bool {
        self.keys.iter().any(Key::active)
    }

    fn next_noise(&mut self) -> f32 {
        let mut x = self.noise;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.noise = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Writes the organ's sound (mono) over `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let ramp = self.ramp_step;
        let gains = self.gains;
        let perc_on = self.settings.percussion.on;
        for i in 0..self.keys.len() {
            let Some(mut key) = self.keys.get(i).copied() else {
                continue;
            };
            if !key.active() {
                continue;
            }
            let mut env = self.perc_env;
            for o in out.iter_mut() {
                if key.amp < key.target {
                    key.amp = (key.amp + ramp).min(key.target);
                } else if key.amp > key.target {
                    key.amp = (key.amp - ramp).max(key.target);
                }
                let mut x = 0.0;
                for ((p, inc), g) in key.phases.iter_mut().zip(key.incs).zip(gains) {
                    if g > 0.0 {
                        x += g * (*p * TAU).sin();
                    }
                    *p += inc;
                    if *p >= 1.0 {
                        *p -= 1.0;
                    }
                }
                if key.perc && perc_on {
                    x += self.perc_gain * env * (key.perc_phase * TAU).sin();
                    env *= self.perc_coef;
                }
                key.perc_phase += key.perc_inc;
                if key.perc_phase >= 1.0 {
                    key.perc_phase -= 1.0;
                }
                if key.click > 1e-4 {
                    x += CLICK_GAIN * key.click * self.next_noise();
                    key.click *= self.click_coef;
                }
                *o += x * key.amp;
                if key.amp == 0.0 && key.target == 0.0 {
                    break;
                }
            }
            if key.amp == 0.0 && key.target == 0.0 {
                key = Key::default();
            }
            if let Some(k) = self.keys.get_mut(i) {
                *k = key;
            }
        }
        // The shared percussion envelope falls with time.
        self.perc_env *= self.perc_coef.powi(out.len() as i32);
        if self.perc_env < 1e-6 {
            self.perc_env = 0.0;
        }
        self.scan(out);
    }

    /// Vibrato (the swept line alone) or chorus (with the dry sound).
    fn scan(&mut self, out: &mut [f32]) {
        let (depth, chorus) = match self.settings.scanner {
            Scanner::Off => return,
            Scanner::Vibrato(d) => (d, false),
            Scanner::Chorus(d) => (d, true),
        };
        let depth = SCANNER_DEPTH_S
            .get(usize::from(depth.clamp(1, 3) - 1))
            .copied()
            .unwrap_or(0.0)
            * self.rate;
        let base = SCANNER_BASE_S * self.rate;
        let len = self.delay.len();
        let lfo_inc = SCANNER_HZ / self.rate;
        for o in out.iter_mut() {
            if let Some(slot) = self.delay.get_mut(self.write) {
                *slot = *o;
            }
            let d = base + depth * 0.5 * (1.0 + (self.lfo * TAU).sin());
            let read = self.write as f32 + len as f32 - d;
            let i0 = read.floor();
            let frac = read - i0;
            let a = self.delay.get(i0 as usize % len).copied().unwrap_or(0.0);
            let b = self
                .delay
                .get((i0 as usize + 1) % len)
                .copied()
                .unwrap_or(0.0);
            let wet = a + (b - a) * frac;
            *o = if chorus { 0.7 * (*o + wet) } else { wet };
            self.write = (self.write + 1) % len;
            self.lfo += lfo_inc;
            if self.lfo >= 1.0 {
                self.lfo -= 1.0;
            }
        }
    }
}

fn hz(key: u8) -> f32 {
    440.0 * 2f32.powf((f32::from(key) - 69.0) / 12.0)
}

fn perc_ratio(h: Harmonic) -> f32 {
    match h {
        Harmonic::Second => 2.0,
        Harmonic::Third => 3.0,
    }
}
