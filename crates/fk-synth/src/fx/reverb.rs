//! An 8-line feedback-delay network (plan 3b "Reverb"): a Householder
//! feedback matrix, a one-pole damping low-pass in each line, a pre-delay
//! and decorrelated stereo taps.

use fk_model::config::ReverbType;

use super::delay::DelayLine;
use crate::dsp::DENORMAL_FLOOR;

const LINES: usize = 8;
/// Base line lengths in ms, scaled by the type's size.
const BASE_MS: [f32; LINES] = [29.7, 37.1, 41.1, 43.7, 47.3, 53.9, 59.3, 67.1];
/// Input and output signs: rows of an 8×8 Hadamard matrix, so the two
/// sides see different mixes of the lines.
const IN_L: [f32; LINES] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
const IN_R: [f32; LINES] = [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0];
const OUT_L: [f32; LINES] = [1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0];
const OUT_R: [f32; LINES] = [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0];
/// Wet level of the returned signal.
const OUT_GAIN: f32 = 0.3;
const MAX_PREDELAY_MS: f32 = 20.0;
/// Seconds for line lengths to glide to a new type's.
const GLIDE_S: f32 = 0.1;
/// Below this (−120 dB) for a whole buffer length, the tail is cleared.
const SILENT: f32 = 1e-6;

/// (T60 s, damping Hz, pre-delay ms, size).
fn params(t: ReverbType) -> (f32, f32, f32, f32) {
    match t {
        ReverbType::Room => (0.6, 6000.0, 5.0, 0.45),
        ReverbType::Hall => (2.2, 5000.0, 20.0, 1.0),
        ReverbType::Stage => (1.5, 7000.0, 12.0, 0.75),
        ReverbType::Plate => (1.8, 9000.0, 0.0, 0.55),
    }
}

pub struct Reverb {
    rate: f32,
    lines: [DelayLine; LINES],
    pre: [DelayLine; 2],
    /// Line lengths and pre-delay in samples: now and the target.
    len: [f32; LINES],
    len_to: [f32; LINES],
    pre_len: f32,
    pre_to: f32,
    gain: [f32; LINES],
    damp: f32,
    lp: [f32; LINES],
    glide: f32,
    /// Samples in a row with no input and every line below `SILENT`.
    quiet: usize,
    /// Buffers cleared: silence in, nothing to do.
    silent: bool,
    /// Audio has gone through; until then a new type applies at once.
    started: bool,
}

impl Reverb {
    /// A Hall reverb at `rate`, its buffers sized for the largest type.
    pub fn new(rate: u32) -> Reverb {
        let rate = rate.max(1) as f32;
        let max = |ms: f32| (ms * rate / 1000.0).ceil() as usize + 2;
        let mut r = Reverb {
            rate,
            lines: BASE_MS.map(|ms| DelayLine::new(max(ms))),
            pre: [
                DelayLine::new(max(MAX_PREDELAY_MS)),
                DelayLine::new(max(MAX_PREDELAY_MS)),
            ],
            len: [1.0; LINES],
            len_to: [1.0; LINES],
            pre_len: 1.0,
            pre_to: 1.0,
            gain: [0.0; LINES],
            damp: 1.0,
            lp: [0.0; LINES],
            glide: 1.0 / (GLIDE_S * rate),
            quiet: 0,
            silent: true,
            started: false,
        };
        r.set_type(ReverbType::Hall);
        r
    }

    /// Changes the character; lengths glide there without clicks.
    pub fn set_type(&mut self, t: ReverbType) {
        let (t60, damping, pre_ms, size) = params(t);
        for (i, ms) in BASE_MS.iter().enumerate() {
            let samples = (ms * size * self.rate / 1000.0).max(1.0);
            if let Some(l) = self.len_to.get_mut(i) {
                *l = samples;
            }
            if let Some(g) = self.gain.get_mut(i) {
                *g = 10f32.powf(-3.0 * samples / self.rate / t60);
            }
        }
        self.pre_to = (pre_ms * self.rate / 1000.0).max(1.0);
        self.damp = 1.0 - (-std::f32::consts::TAU * damping / self.rate).exp();
        if !self.started {
            self.len = self.len_to;
            self.pre_len = self.pre_to;
        }
    }

    /// Adds the reverb of `in_l`/`in_r` to `out_l`/`out_r`.
    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let input_silent = in_l.iter().chain(in_r).all(|x| *x == 0.0);
        if self.silent && input_silent {
            return;
        }
        self.silent = false;
        self.started = true;
        let norm = 1.0 / (LINES as f32).sqrt();
        let frames = in_l
            .iter()
            .zip(in_r)
            .zip(out_l.iter_mut().zip(out_r.iter_mut()));
        for ((&xl, &xr), (ol, or)) in frames {
            let (xl, xr) = (finite(xl), finite(xr));
            self.pre_len += (self.pre_to - self.pre_len) * self.glide;
            let [pl, pr] = &mut self.pre;
            pl.write(xl);
            pr.write(xr);
            let (dl, dr) = (pl.read(self.pre_len), pr.read(self.pre_len));
            let mut y = [0.0f32; LINES];
            let mut loudest = 0.0f32;
            for (i, ((line, len), yi)) in self
                .lines
                .iter()
                .zip(self.len.iter_mut())
                .zip(y.iter_mut())
                .enumerate()
            {
                *len += (self.len_to.get(i).copied().unwrap_or(*len) - *len) * self.glide;
                let raw = line.read(*len);
                let lp = self.lp.get_mut(i);
                let v = match lp {
                    Some(lp) => {
                        *lp += (raw - *lp) * self.damp;
                        if lp.abs() < DENORMAL_FLOOR {
                            *lp = 0.0;
                        }
                        *lp
                    }
                    None => raw,
                };
                *yi = v * self.gain.get(i).copied().unwrap_or(0.0);
                loudest = loudest.max(yi.abs());
            }
            let sum: f32 = y.iter().sum::<f32>() * (2.0 / LINES as f32);
            let mut wl = 0.0;
            let mut wr = 0.0;
            for (i, (line, yi)) in self.lines.iter_mut().zip(y).enumerate() {
                let sign = |t: &[f32; LINES]| t.get(i).copied().unwrap_or(0.0);
                line.write(yi - sum + (dl * sign(&IN_L) + dr * sign(&IN_R)) * norm);
                wl += yi * sign(&OUT_L);
                wr += yi * sign(&OUT_R);
            }
            *ol += wl * norm * OUT_GAIN;
            *or += wr * norm * OUT_GAIN;
            if xl == 0.0 && xr == 0.0 && loudest < SILENT {
                self.quiet += 1;
            } else {
                self.quiet = 0;
            }
        }
        let longest = self.lines.iter().map(DelayLine::len).max().unwrap_or(0);
        if self.quiet > longest + self.pre[0].len() {
            self.lines
                .iter_mut()
                .chain(self.pre.iter_mut())
                .for_each(DelayLine::clear);
            self.lp = [0.0; LINES];
            self.quiet = 0;
            self.silent = true;
        }
    }
}

fn finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}
