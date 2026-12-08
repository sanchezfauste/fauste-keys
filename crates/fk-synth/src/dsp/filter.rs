//! A 2-pole low-pass, as a topology-preserving state-variable filter
//! (stable under fast cutoff changes).

/// Below this magnitude a state is set to 0.
pub const DENORMAL_FLOOR: f32 = 1e-20;

/// Highest resonance used, as a Q factor.
const MAX_Q: f32 = 40.0;

#[derive(Clone, Copy, Debug)]
pub struct LowPass {
    a1: f32,
    a2: f32,
    a3: f32,
    ic1: f32,
    ic2: f32,
}

impl Default for LowPass {
    fn default() -> Self {
        LowPass::new()
    }
}

impl LowPass {
    pub fn new() -> LowPass {
        LowPass {
            a1: 1.0,
            a2: 0.0,
            a3: 0.0,
            ic1: 0.0,
            ic2: 0.0,
        }
    }

    /// Cutoff clamped to 10 Hz..0.45·rate; Q = max(0.707, 10^(res/20)).
    pub fn set(&mut self, cutoff_hz: f32, resonance_db: f32, rate: f32) {
        let top = 0.45 * rate;
        let fc = if cutoff_hz.is_finite() {
            cutoff_hz.clamp(10.0, top.max(10.0))
        } else {
            top
        };
        let res = if resonance_db.is_finite() {
            resonance_db
        } else {
            0.0
        };
        let q = 10f32
            .powf(res / 20.0)
            .clamp(std::f32::consts::FRAC_1_SQRT_2, MAX_Q);
        let g = (std::f32::consts::PI * fc / rate).tan();
        let k = 1.0 / q;
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
        if !(self.a1.is_finite() && self.a2.is_finite() && self.a3.is_finite()) {
            *self = LowPass::new();
        }
    }

    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !(self.ic1.is_finite() && self.ic2.is_finite()) {
            self.reset();
            return 0.0;
        }
        // Flush what would decay into denormals (slow on most CPUs).
        if self.ic1.abs() < DENORMAL_FLOOR {
            self.ic1 = 0.0;
        }
        if self.ic2.abs() < DENORMAL_FLOOR {
            self.ic2 = 0.0;
        }
        if v2.abs() < DENORMAL_FLOOR { 0.0 } else { v2 }
    }
}
