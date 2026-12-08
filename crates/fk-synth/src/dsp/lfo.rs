//! A triangle LFO with a start delay.

#[derive(Clone, Copy, Debug)]
pub struct Lfo {
    delay_left: u64,
    phase: f64,
    step: f64,
}

impl Lfo {
    pub fn new(delay_s: f32, freq_hz: f32, rate: f32) -> Lfo {
        let delay = f64::from(delay_s.max(0.0)) * f64::from(rate);
        let step = f64::from(freq_hz) / f64::from(rate);
        Lfo {
            delay_left: if delay.is_finite() {
                delay.round().min(u64::MAX as f64) as u64
            } else {
                0
            },
            phase: 0.0,
            step: if step.is_finite() {
                step.clamp(0.0, 0.5)
            } else {
                0.0
            },
        }
    }

    /// The value now (−1..1; 0 during the delay), then moves `frames` on.
    pub fn advance(&mut self, frames: usize) -> f32 {
        let frames = frames as u64;
        if self.delay_left > 0 {
            let used = frames.min(self.delay_left);
            self.delay_left -= used;
            self.phase = (self.phase + (frames - used) as f64 * self.step).fract();
            return 0.0;
        }
        let p = self.phase;
        let v = if p < 0.25 {
            4.0 * p
        } else if p < 0.75 {
            2.0 - 4.0 * p
        } else {
            4.0 * p - 4.0
        };
        self.phase = (self.phase + frames as f64 * self.step).fract();
        v as f32
    }
}
