//! Chorus and flanger (plan 3b "Chorus"): one modulated delay line per
//! side, sine LFOs 90° apart, linear interpolation.

use fk_model::config::ChorusType;

use super::delay::DelayLine;

/// Seconds for the delay to glide to a new type's.
const GLIDE_S: f32 = 0.05;
/// The longest delay any type reaches, in ms.
const MAX_MS: f32 = 20.0;

/// (base ms, depth ms, rate Hz, feedback).
fn params(t: ChorusType) -> (f32, f32, f32, f32) {
    match t {
        // 2π · 0.5 Hz · 2 ms: at most 11 cents of detune.
        ChorusType::Chorus => (12.0, 2.0, 0.5, 0.0),
        ChorusType::Flanger => (2.0, 1.5, 0.25, 0.5),
    }
}

pub struct Chorus {
    rate: f32,
    lines: [DelayLine; 2],
    /// Base and depth in samples: now and the target.
    base: f32,
    depth: f32,
    base_to: f32,
    depth_to: f32,
    /// LFO phase in cycles; the right side runs a quarter cycle ahead.
    phase: f32,
    step: f32,
    feedback: f32,
    glide: f32,
    /// Audio has gone through; until then a new type applies at once.
    started: bool,
}

impl Chorus {
    pub fn new(rate: u32) -> Chorus {
        let rate = rate.max(1) as f32;
        let max = (MAX_MS * rate / 1000.0).ceil() as usize + 2;
        let mut c = Chorus {
            rate,
            lines: [DelayLine::new(max), DelayLine::new(max)],
            base: 0.0,
            depth: 0.0,
            base_to: 0.0,
            depth_to: 0.0,
            phase: 0.0,
            step: 0.0,
            feedback: 0.0,
            glide: 1.0 / (GLIDE_S * rate),
            started: false,
        };
        c.set_type(ChorusType::Chorus);
        c
    }

    pub fn set_type(&mut self, t: ChorusType) {
        let (base, depth, hz, feedback) = params(t);
        let ms = self.rate / 1000.0;
        self.base_to = base * ms;
        self.depth_to = depth * ms;
        self.step = hz / self.rate;
        self.feedback = feedback;
        if !self.started {
            self.base = self.base_to;
            self.depth = self.depth_to;
        }
    }

    /// Adds the effect of `in_l`/`in_r` to `out_l`/`out_r`.
    pub fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        self.started = true;
        let frames = in_l
            .iter()
            .zip(in_r)
            .zip(out_l.iter_mut().zip(out_r.iter_mut()));
        for ((&xl, &xr), (ol, or)) in frames {
            self.base += (self.base_to - self.base) * self.glide;
            self.depth += (self.depth_to - self.depth) * self.glide;
            let angle = std::f32::consts::TAU * self.phase;
            let delays = [
                self.base + self.depth * angle.sin(),
                self.base + self.depth * angle.cos(),
            ];
            self.phase = (self.phase + self.step).fract();
            let [ll, lr] = &mut self.lines;
            let [dl, dr] = delays;
            let (yl, yr) = (ll.read(dl), lr.read(dr));
            ll.write(finite(xl) + self.feedback * yl);
            lr.write(finite(xr) + self.feedback * yr);
            *ol += yl;
            *or += yr;
        }
    }
}

fn finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}
