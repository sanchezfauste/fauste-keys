//! A keyboard part's insert effect (Phase 4 spec §4.3): rotary speaker,
//! amp, delay, distortion or phaser on the part's own stereo signal.
//! Every kind's state is allocated by [`Insert::new`]; `set` and
//! `process` never allocate.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use fk_model::insert::{InsertKind, InsertSettings};

use super::delay::DelayLine;
use super::eq::{Coeffs, Kind, State, coeffs};
use crate::dsp::DENORMAL_FLOOR;

/// The longest delay time.
const DELAY_MAX_S: f32 = 2.0;
/// The shortest delay time.
const DELAY_MIN_MS: f32 = 10.0;
/// The rotary's crossover between the drum (lows) and the horn (highs).
const CROSSOVER_HZ: f32 = 800.0;
/// Rotor speeds in Hz, slow and fast.
const HORN_HZ: (f32, f32) = (0.8, 6.7);
const DRUM_HZ: (f32, f32) = (0.7, 5.8);
/// Time constants of the rotors' speed changes.
const HORN_TAU_S: f32 = 1.0;
const DRUM_TAU_S: f32 = 3.0;
/// The Doppler delay's room (both rotors).
const DOPPLER_MAX_S: f32 = 0.004;
/// How long a change of kind crossfades, and all sound off fades out.
const FADE_S: f32 = 0.01;
/// The delay time glides toward a new value at most this many samples
/// per sample (a pitch change of at most ±50 %).
const DELAY_GLIDE_MAX: f32 = 0.5;
/// The delay time's glide time constant.
const DELAY_GLIDE_S: f32 = 0.05;
/// The phaser's sweep.
const PHASER_LOW_HZ: f32 = 200.0;
const PHASER_HIGH_HZ: f32 = 4000.0;

/// Bounded, linear near zero: keeps feedback loops finite.
fn soft(v: f32) -> f32 {
    v / (1.0 + 0.25 * v * v).sqrt()
}

/// One-pole low-pass coefficient for `hz`.
fn one_pole(hz: f32, rate: f32) -> f32 {
    1.0 - (-TAU * hz.min(rate * 0.45) / rate).exp()
}

/// Cookbook low-pass biquad (Q = 1/√2).
fn low_pass(hz: f32, rate: f32) -> Coeffs {
    let w = TAU * (hz / rate).min(0.45);
    let (sin, cos) = w.sin_cos();
    let alpha = sin * std::f32::consts::FRAC_1_SQRT_2;
    let a0 = 1.0 + alpha;
    let b1 = (1.0 - cos) / a0;
    [b1 / 2.0, b1, b1 / 2.0, -2.0 * cos / a0, (1.0 - alpha) / a0]
}

fn flush(x: f32) -> f32 {
    if x.abs() < DENORMAL_FLOOR || !x.is_finite() {
        0.0
    } else {
        x
    }
}

/// One keyboard part's insert.
pub struct Insert {
    rate: f32,
    s: InsertSettings,
    /// The settings a change of kind fades from, and the samples left.
    prev: InsertSettings,
    xfade: u32,
    /// Samples left of an all-sound-off fade.
    kill: u32,
    fade_len: u32,

    // Rotary.
    horn_phase: f32,
    drum_phase: f32,
    horn_speed: f32,
    drum_speed: f32,
    horn_k: f32,
    drum_k: f32,
    cross_k: f32,
    cross: f32,
    horn_line: DelayLine,
    drum_line: DelayLine,

    // Amp: bass shelf, treble shelf, cabinet per side.
    amp_c: [Coeffs; 3],
    amp: [[State; 3]; 2],

    // Delay.
    lines: [DelayLine; 2],
    delay_lp: [f32; 2],
    delay_k: f32,
    /// The read delay in samples, gliding toward the set time (0: snap).
    delay_d: f32,
    glide_k: f32,

    // Distortion.
    dist_lp: [f32; 2],
    dist_k: f32,

    // Phaser.
    ap: [[f32; 8]; 2],
    ph_phase: f32,
    ph_last: [f32; 2],
}

impl Insert {
    /// An insert at `rate` with no effect; room for every kind.
    pub fn new(rate: u32, _max_block: usize) -> Insert {
        let r = rate.max(1) as f32;
        let doppler = (DOPPLER_MAX_S * r) as usize + 4;
        let delay = (DELAY_MAX_S * r) as usize + 4;
        let mut fx = Insert {
            rate: r,
            s: InsertSettings::default(),
            prev: InsertSettings::default(),
            xfade: 0,
            kill: 0,
            fade_len: ((FADE_S * r) as u32).max(1),
            horn_phase: 0.0,
            drum_phase: 0.0,
            horn_speed: HORN_HZ.0,
            drum_speed: DRUM_HZ.0,
            horn_k: 1.0 - (-1.0 / (HORN_TAU_S * r)).exp(),
            drum_k: 1.0 - (-1.0 / (DRUM_TAU_S * r)).exp(),
            cross_k: one_pole(CROSSOVER_HZ, r),
            cross: 0.0,
            horn_line: DelayLine::new(doppler),
            drum_line: DelayLine::new(doppler),
            amp_c: [[0.0; 5]; 3],
            amp: [[State::default(); 3]; 2],
            lines: [DelayLine::new(delay), DelayLine::new(delay)],
            delay_lp: [0.0; 2],
            delay_k: 1.0,
            delay_d: 0.0,
            glide_k: 1.0 - (-1.0 / (DELAY_GLIDE_S * r)).exp(),
            dist_lp: [0.0; 2],
            dist_k: 1.0,
            ap: [[0.0; 8]; 2],
            ph_phase: 0.0,
            ph_last: [0.0; 2],
        };
        fx.set(&InsertSettings::default());
        fx
    }

    /// Fades the output out over 10 ms, then forgets the tail (all
    /// sound off).
    pub fn silence(&mut self) {
        if self.is_active() {
            self.kill = self.fade_len;
        }
    }

    /// Whether the insert changes the signal at all (a fade counts).
    pub fn is_active(&self) -> bool {
        self.s.kind != InsertKind::None || self.xfade > 0 || self.kill > 0
    }

    /// New settings. A change of kind starts the new kind from silence
    /// and crossfades to it over 10 ms.
    pub fn set(&mut self, s: &InsertSettings) {
        let mut s = *s;
        s.sanitize();
        if s.kind != self.s.kind {
            self.clear(s.kind);
            self.prev = self.s;
            self.xfade = self.fade_len;
        }
        self.s = s;
        let [_, p1, p2, p3] = s.params;
        let r = self.rate;
        match s.kind {
            InsertKind::Amp => {
                self.amp_c = [
                    coeffs(Kind::LowShelf, 200.0, (p1 - 0.5) * 24.0, r),
                    coeffs(Kind::HighShelf, 3000.0, (p2 - 0.5) * 24.0, r),
                    low_pass(5000.0, r),
                ];
            }
            InsertKind::Delay => self.delay_k = one_pole(1000.0 * 12f32.powf(p3), r),
            InsertKind::Distortion => self.dist_k = one_pole(1000.0 * 12f32.powf(p1), r),
            InsertKind::None | InsertKind::Rotary | InsertKind::Phaser => {}
        }
    }

    /// Zeroes `kind`'s state.
    fn clear(&mut self, kind: InsertKind) {
        match kind {
            InsertKind::Rotary => {
                self.cross = 0.0;
                self.horn_line.clear();
                self.drum_line.clear();
            }
            InsertKind::Amp => self.amp = [[State::default(); 3]; 2],
            InsertKind::Delay => {
                for l in &mut self.lines {
                    l.clear();
                }
                self.delay_lp = [0.0; 2];
                self.delay_d = 0.0;
            }
            InsertKind::Distortion => self.dist_lp = [0.0; 2],
            InsertKind::Phaser => {
                self.ap = [[0.0; 8]; 2];
                self.ph_last = [0.0; 2];
            }
            InsertKind::None => {}
        }
    }

    /// Runs the effect over one block in place. `fast` is the rotary's
    /// speed (it eases toward it).
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], fast: bool) {
        if !self.is_active() {
            return;
        }
        let len = self.fade_len as f32;
        for (xl, xr) in l.iter_mut().zip(r.iter_mut()) {
            let (x0, x1) = (*xl, *xr);
            let s = self.s;
            let (mut yl, mut yr) = self.run(&s, x0, x1, fast);
            if self.xfade > 0 {
                let p = self.prev;
                let (ol, or) = self.run(&p, x0, x1, fast);
                // From the old output to the new; equal outputs stay exact.
                let g = 1.0 - self.xfade as f32 / len;
                yl = ol + (yl - ol) * g;
                yr = or + (yr - or) * g;
                self.xfade -= 1;
            }
            if self.kill > 0 {
                self.kill -= 1;
                let g = self.kill as f32 / len;
                yl *= g;
                yr *= g;
                if self.kill == 0 {
                    self.xfade = 0;
                    self.clear(self.s.kind);
                }
            }
            *xl = flush(yl);
            *xr = flush(yr);
        }
    }

    /// One sample of `s`'s kind: `dry·(1−mix) + wet·mix`.
    fn run(&mut self, s: &InsertSettings, l: f32, r: f32, fast: bool) -> (f32, f32) {
        let p = s.params;
        let (wl, wr) = match s.kind {
            InsertKind::None => return (l, r),
            InsertKind::Rotary => self.rotary(p, l, r, fast),
            InsertKind::Amp => (self.amp(p, 0, l), self.amp(p, 1, r)),
            InsertKind::Delay => self.delay(p, l, r),
            InsertKind::Distortion => (self.distortion(p, 0, l), self.distortion(p, 1, r)),
            InsertKind::Phaser => self.phaser(p, l, r),
        };
        let dry = 1.0 - s.mix;
        (l * dry + flush(wl) * s.mix, r * dry + flush(wr) * s.mix)
    }

    fn rotary(&mut self, p: [f32; 4], l: f32, r: f32, fast: bool) -> (f32, f32) {
        let [drive, balance, depth, _] = p;
        let (horn_t, drum_t) = if fast {
            (HORN_HZ.1, DRUM_HZ.1)
        } else {
            (HORN_HZ.0, DRUM_HZ.0)
        };
        self.horn_speed += (horn_t - self.horn_speed) * self.horn_k;
        self.drum_speed += (drum_t - self.drum_speed) * self.drum_k;
        self.horn_phase = (self.horn_phase + TAU * self.horn_speed / self.rate) % TAU;
        self.drum_phase = (self.drum_phase + TAU * self.drum_speed / self.rate) % TAU;

        let g = 1.0 + 7.0 * drive;
        let m = (0.5 * (l + r) * g).tanh() / g.tanh();
        self.cross = flush(self.cross + (m - self.cross) * self.cross_k);
        let low = self.cross;
        let high = m - low;
        self.horn_line.write(high);
        self.drum_line.write(low);
        let horn_gain = (2.0 * balance).min(1.0);
        let drum_gain = (2.0 * (1.0 - balance)).min(1.0);
        let ms = self.rate / 1000.0;
        let side = |line: &DelayLine, phase: f32, am: f32, doppler_ms: f32| {
            let swing = 0.5 + 0.5 * phase.sin();
            let delay = (0.2 + doppler_ms * depth * (0.5 + 0.5 * phase.cos())) * ms;
            line.read(delay) * (1.0 - am * depth * swing)
        };
        let out = |offset: f32, this: &Self| {
            side(&this.horn_line, this.horn_phase + offset, 0.6, 1.0) * horn_gain
                + side(&this.drum_line, this.drum_phase + offset, 0.4, 0.5) * drum_gain
        };
        (out(0.0, self), out(FRAC_PI_2, self))
    }

    fn amp(&mut self, p: [f32; 4], side: usize, x: f32) -> f32 {
        let [drive, _, _, level] = p;
        let Some(st) = self.amp.get_mut(side) else {
            return 0.0;
        };
        let [bass, treble, cab] = &self.amp_c;
        let [sb, st_, sc] = st;
        let toned = st_.run(treble, sb.run(bass, x));
        let pre = 1.0 + 39.0 * drive;
        let y = (toned * pre).tanh();
        sc.run(cab, y) * 1.5 * level
    }

    fn delay(&mut self, p: [f32; 4], l: f32, r: f32) -> (f32, f32) {
        let [time, feedback, ping_pong, _] = p;
        let ms = DELAY_MIN_MS + (DELAY_MAX_S * 1000.0 - DELAY_MIN_MS) * time;
        let target = ms * self.rate / 1000.0;
        // A new time glides (like tape) instead of jumping the read head.
        if self.delay_d <= 0.0 {
            self.delay_d = target;
        } else {
            self.delay_d +=
                ((target - self.delay_d) * self.glide_k).clamp(-DELAY_GLIDE_MAX, DELAY_GLIDE_MAX);
        }
        let d = self.delay_d;
        let fb = 0.95 * feedback;
        let k = self.delay_k;
        let [ll, lr] = &mut self.lines;
        let [pl, pr] = &mut self.delay_lp;
        *pl = flush(*pl + (ll.read(d) - *pl) * k);
        *pr = flush(*pr + (lr.read(d) - *pr) * k);
        let (yl, yr) = (*pl, *pr);
        if ping_pong >= 0.5 {
            ll.write(soft(0.5 * (l + r) + fb * yr));
            lr.write(soft(fb * yl));
        } else {
            ll.write(soft(l + fb * yl));
            lr.write(soft(r + fb * yr));
        }
        (yl, yr)
    }

    fn distortion(&mut self, p: [f32; 4], side: usize, x: f32) -> f32 {
        let [drive, _, level, hard] = p;
        let v = x * (1.0 + 99.0 * drive);
        let clipped = if hard >= 0.5 {
            v.clamp(-1.0, 1.0)
        } else {
            v.tanh()
        };
        let k = self.dist_k;
        let Some(lp) = self.dist_lp.get_mut(side) else {
            return 0.0;
        };
        *lp = flush(*lp + (clipped - *lp) * k);
        *lp * level
    }

    fn phaser(&mut self, p: [f32; 4], l: f32, r: f32) -> (f32, f32) {
        let [rate, depth, feedback, stages] = p;
        let hz = 0.05 * 100f32.powf(rate);
        self.ph_phase = (self.ph_phase + TAU * hz / self.rate) % TAU;
        let n = if stages >= 0.5 { 8 } else { 4 };
        let fb = 0.9 * feedback;
        let span = (PHASER_HIGH_HZ / PHASER_LOW_HZ).ln();
        let mut out = [0.0f32; 2];
        for (side, (x, offset)) in [(l, 0.0), (r, FRAC_PI_2)].into_iter().enumerate() {
            let sweep = 0.5 - 0.5 * (self.ph_phase + offset).cos();
            let f = PHASER_LOW_HZ * (span * depth * sweep).exp();
            let t = (PI * f / self.rate).tan();
            let a = (t - 1.0) / (t + 1.0);
            let (Some(states), Some(last), Some(o)) = (
                self.ap.get_mut(side),
                self.ph_last.get_mut(side),
                out.get_mut(side),
            ) else {
                continue;
            };
            let mut v = soft(x + fb * *last);
            for s in states.iter_mut().take(n) {
                let y = a * v + *s;
                *s = flush(v - a * y);
                v = y;
            }
            *last = flush(v);
            // The notches come from the mix adding this to the input.
            *o = v;
        }
        let [ol, or] = out;
        (ol, or)
    }
}
