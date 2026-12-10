//! The master EQ (plan 3b "Master chain"): a 200 Hz low shelf, a 1 kHz
//! peak (Q 0.7) and a 5 kHz high shelf, in the standard biquad cookbook
//! forms (shelf slope 1).

use std::f32::consts::{FRAC_1_SQRT_2, TAU};

use crate::dsp::DENORMAL_FLOOR;

const LOW_HZ: f32 = 200.0;
const MID_HZ: f32 = 1000.0;
const MID_Q: f32 = 0.7;
const HIGH_HZ: f32 = 5000.0;

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    LowShelf,
    Peak,
    HighShelf,
}

/// Normalised coefficients `[b0, b1, b2, a1, a2]`.
pub(crate) type Coeffs = [f32; 5];

pub(crate) fn coeffs(kind: Kind, hz: f32, gain_db: f32, rate: f32) -> Coeffs {
    let a = 10f32.powf(gain_db / 40.0);
    let w = TAU * (hz / rate).min(0.49);
    let (sin, cos) = w.sin_cos();
    let (b0, b1, b2, a0, a1, a2) = match kind {
        Kind::Peak => {
            let alpha = sin / (2.0 * MID_Q);
            (
                1.0 + alpha * a,
                -2.0 * cos,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos,
                1.0 - alpha / a,
            )
        }
        Kind::LowShelf | Kind::HighShelf => {
            // Slope 1: alpha = sin/2 · √2.
            let alpha = sin * FRAC_1_SQRT_2;
            let s = 2.0 * a.sqrt() * alpha;
            let (p, m) = (a + 1.0, a - 1.0);
            match kind {
                Kind::LowShelf => (
                    a * (p - m * cos + s),
                    2.0 * a * (m - p * cos),
                    a * (p - m * cos - s),
                    p + m * cos + s,
                    -2.0 * (m + p * cos),
                    p + m * cos - s,
                ),
                _ => (
                    a * (p + m * cos + s),
                    -2.0 * a * (m + p * cos),
                    a * (p + m * cos - s),
                    p - m * cos + s,
                    2.0 * (m - p * cos),
                    p - m * cos - s,
                ),
            }
        }
    };
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

/// One biquad's state per side (transposed direct form II).
#[derive(Clone, Copy, Default)]
pub(crate) struct State {
    s1: f32,
    s2: f32,
}

impl State {
    pub(crate) fn run(&mut self, c: &Coeffs, x: f32) -> f32 {
        let [b0, b1, b2, a1, a2] = *c;
        let y = b0 * x + self.s1;
        self.s1 = b1 * x - a1 * y + self.s2;
        self.s2 = b2 * x - a2 * y;
        if !(self.s1.is_finite() && self.s2.is_finite()) {
            *self = State::default();
            return 0.0;
        }
        if self.s1.abs() < DENORMAL_FLOOR {
            self.s1 = 0.0;
        }
        if self.s2.abs() < DENORMAL_FLOOR {
            self.s2 = 0.0;
        }
        y
    }
}

pub struct MasterEq {
    rate: f32,
    coeffs: [Coeffs; 3],
    state: [[State; 3]; 2],
    flat: bool,
}

impl MasterEq {
    pub fn new(rate: u32) -> MasterEq {
        let mut eq = MasterEq {
            rate: rate.max(1) as f32,
            coeffs: [[0.0; 5]; 3],
            state: [[State::default(); 3]; 2],
            flat: true,
        };
        eq.set([0.0; 3]);
        eq
    }

    /// Band gains in dB: low shelf, mid peak, high shelf.
    pub fn set(&mut self, gains_db: [f32; 3]) {
        let [low, mid, high] = gains_db.map(|g| {
            if g.is_finite() {
                g.clamp(-24.0, 24.0)
            } else {
                0.0
            }
        });
        self.flat = low == 0.0 && mid == 0.0 && high == 0.0;
        self.coeffs = [
            coeffs(Kind::LowShelf, LOW_HZ, low, self.rate),
            coeffs(Kind::Peak, MID_HZ, mid, self.rate),
            coeffs(Kind::HighShelf, HIGH_HZ, high, self.rate),
        ];
    }

    /// Filters both sides in place.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.flat {
            self.state = [[State::default(); 3]; 2];
            return;
        }
        let [sl, sr] = &mut self.state;
        for (buf, st) in [(l, sl), (r, sr)] {
            for x in buf.iter_mut() {
                for (s, c) in st.iter_mut().zip(&self.coeffs) {
                    *x = s.run(c, *x);
                }
            }
        }
    }
}
