//! The master dynamics (plan 3b "Master chain"): a stereo-linked peak
//! compressor and a look-ahead limiter. Their time constants are engine
//! tuning, not user settings.

use crate::dsp::DENORMAL_FLOOR;

const THRESHOLD_DB: f32 = -12.0;
const RATIO: f32 = 3.0;
const ATTACK_S: f32 = 0.010;
const RELEASE_S: f32 = 0.100;
const LOOKAHEAD_S: f32 = 0.0015;
const LIMIT_RELEASE_S: f32 = 0.050;

fn coef(seconds: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (seconds * rate)).exp()
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

pub struct Compressor {
    attack: f32,
    release: f32,
    env: f32,
}

impl Compressor {
    pub fn new(rate: u32) -> Compressor {
        let rate = rate.max(1) as f32;
        Compressor {
            attack: coef(ATTACK_S, rate),
            release: coef(RELEASE_S, rate),
            env: 0.0,
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let x = a.abs().max(b.abs());
            let k = if x > self.env {
                self.attack
            } else {
                self.release
            };
            self.env += (x - self.env) * k;
            if self.env < DENORMAL_FLOOR || !self.env.is_finite() {
                self.env = 0.0;
            }
            let over = db(self.env) - THRESHOLD_DB;
            if over > 0.0 {
                let g = 10f32.powf(-over * (1.0 - 1.0 / RATIO) / 20.0);
                *a *= g;
                *b *= g;
            }
        }
    }
}

/// Delays the signal by the look-ahead and lowers the gain ahead of each
/// peak; the output never passes the ceiling.
pub struct Limiter {
    ceiling: f32,
    delay: Vec<[f32; 2]>,
    /// The gain each delayed frame needs to stay under the ceiling.
    need: Vec<f32>,
    pos: usize,
    gain: f32,
    attack: f32,
    release: f32,
}

impl Limiter {
    pub fn new(rate: u32, ceiling_db: f32) -> Limiter {
        let rate = rate.max(1) as f32;
        let n = ((LOOKAHEAD_S * rate).ceil() as usize).max(1) + 1;
        let mut l = Limiter {
            ceiling: 1.0,
            delay: vec![[0.0; 2]; n],
            need: vec![1.0; n],
            pos: 0,
            gain: 1.0,
            attack: coef(LOOKAHEAD_S / 3.0, rate),
            release: coef(LIMIT_RELEASE_S, rate),
        };
        l.set_ceiling(ceiling_db);
        l
    }

    pub fn set_ceiling(&mut self, ceiling_db: f32) {
        let db = if ceiling_db.is_finite() {
            ceiling_db.clamp(-60.0, 0.0)
        } else {
            0.0
        };
        self.ceiling = 10f32.powf(db / 20.0);
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = self.delay.len();
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            // A value that overflowed upstream is dropped, not limited:
            // ceiling / inf would make 0 · inf = NaN.
            for x in [&mut *a, &mut *b] {
                if !x.is_finite() {
                    *x = 0.0;
                }
            }
            let peak = a.abs().max(b.abs());
            let need = if peak > self.ceiling {
                self.ceiling / peak
            } else {
                1.0
            };
            // The oldest frame leaves now; the new one takes its slot.
            let out = self.delay.get(self.pos).copied().unwrap_or([0.0; 2]);
            let out_need = self.need.get(self.pos).copied().unwrap_or(1.0);
            if let Some(d) = self.delay.get_mut(self.pos) {
                *d = [*a, *b];
            }
            if let Some(g) = self.need.get_mut(self.pos) {
                *g = need;
            }
            self.pos = (self.pos + 1) % n;
            let target = self.need.iter().fold(1.0f32, |m, g| m.min(*g));
            let k = if target < self.gain {
                self.attack
            } else {
                self.release
            };
            self.gain += (target - self.gain) * k;
            let g = self.gain.min(out_need);
            let c = self.ceiling;
            *a = (out[0] * g).clamp(-c, c);
            *b = (out[1] * g).clamp(-c, c);
        }
    }
}
