//! A ring buffer read at fractional delays.

use crate::dsp::DENORMAL_FLOOR;

pub(crate) struct DelayLine {
    buf: Vec<f32>,
    /// Where the next value goes.
    pos: usize,
}

impl DelayLine {
    /// Room for delays up to `max` samples.
    pub(crate) fn new(max: usize) -> DelayLine {
        DelayLine {
            buf: vec![0.0; max + 3],
            pos: 0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.buf.len()
    }

    pub(crate) fn write(&mut self, x: f32) {
        let x = if x.abs() < DENORMAL_FLOOR || !x.is_finite() {
            0.0
        } else {
            x
        };
        if let Some(slot) = self.buf.get_mut(self.pos) {
            *slot = x;
        }
        self.pos = (self.pos + 1) % self.buf.len().max(1);
    }

    /// The value written `delay` samples ago (at least 1), interpolated.
    pub(crate) fn read(&self, delay: f32) -> f32 {
        let n = self.buf.len();
        let d = delay.clamp(1.0, (n - 2) as f32);
        let whole = d as usize;
        let frac = d - whole as f32;
        let at = |back: usize| {
            self.buf
                .get((self.pos + n - back) % n)
                .copied()
                .unwrap_or(0.0)
        };
        let (a, b) = (at(whole), at(whole + 1));
        a + (b - a) * frac
    }

    pub(crate) fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}
