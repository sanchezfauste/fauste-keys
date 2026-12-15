//! The microphone's voice chain (Phase 6 design §6.3, R49): input gain, a
//! low cut, a compressor and an echo, then the voice joins the buses in
//! the middle, with sends to the global reverb and chorus.
//!
//! Every buffer is allocated in [`VoiceChain::new`]; [`VoiceChain::set`]
//! and [`VoiceChain::process`] never allocate.

use fk_model::config::{MicCompressor, MicConfig, MicEcho};

use crate::Buses;
use crate::dsp::DENORMAL_FLOOR;

/// The longest echo the chain holds, ms (the configuration's maximum).
const ECHO_MAX_MS: u32 = 2000;
const ATTACK_S: f32 = 0.005;
const RELEASE_S: f32 = 0.150;

fn coef(seconds: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (seconds * rate)).exp()
}

fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// A second-order Butterworth high-pass (direct form I).
#[derive(Clone, Copy, Debug, Default)]
struct HighPass {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl HighPass {
    fn new(hz: f32, rate: f32) -> HighPass {
        let w = 2.0 * std::f32::consts::PI * (hz / rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b0 = (1.0 + cos) / 2.0 / a0;
        HighPass {
            b: [b0, -2.0 * b0, b0],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let [b0, b1, b2] = self.b;
        let [a1, a2] = self.a;
        let mut y = b0 * x + b1 * self.x[0] + b2 * self.x[1] - a1 * self.y[0] - a2 * self.y[1];
        if y.abs() < DENORMAL_FLOOR || !y.is_finite() {
            y = 0.0;
        }
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// The chain's settings, as the render takes them (no allocation to drop).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceSettings {
    pub gain_db: f32,
    pub low_cut_hz: Option<u32>,
    pub compressor: Option<MicCompressor>,
    pub echo: Option<MicEcho>,
    pub reverb_send: u8,
    pub chorus_send: u8,
}

impl From<&MicConfig> for VoiceSettings {
    fn from(c: &MicConfig) -> Self {
        VoiceSettings {
            gain_db: c.gain_db,
            low_cut_hz: c.low_cut_hz,
            compressor: c.compressor,
            echo: c.echo,
            reverb_send: c.reverb_send,
            chorus_send: c.chorus_send,
        }
    }
}

pub struct VoiceChain {
    rate: f32,
    gain: f32,
    low_cut: Option<HighPass>,
    /// Threshold (dB), ratio and makeup gain, when on.
    compressor: Option<(f32, f32, f32)>,
    env: f32,
    attack: f32,
    release: f32,
    /// Delay in frames, feedback and mix, when on.
    echo: Option<(usize, f32, f32)>,
    line: Vec<f32>,
    pos: usize,
    reverb_send: f32,
    chorus_send: f32,
}

impl VoiceChain {
    pub fn new(rate: u32) -> VoiceChain {
        let r = rate.max(1) as f32;
        let frames = (u64::from(rate.max(1)) * u64::from(ECHO_MAX_MS) / 1000) as usize + 1;
        VoiceChain {
            rate: r,
            gain: 1.0,
            low_cut: None,
            compressor: None,
            env: 0.0,
            attack: coef(ATTACK_S, r),
            release: coef(RELEASE_S, r),
            echo: None,
            line: vec![0.0; frames],
            pos: 0,
            reverb_send: 0.0,
            chorus_send: 0.0,
        }
    }

    /// Takes new settings; a filter keeps its state when its corner stays.
    pub fn set(&mut self, cfg: &VoiceSettings) {
        self.gain = db_to_gain(cfg.gain_db.clamp(-24.0, 24.0));
        let hz = cfg.low_cut_hz.map(|h| h.clamp(40, 300) as f32);
        self.low_cut = match (hz, self.low_cut) {
            (None, _) => None,
            (Some(hz), Some(old)) if HighPass::new(hz, self.rate).b == old.b => Some(old),
            (Some(hz), _) => Some(HighPass::new(hz, self.rate)),
        };
        self.compressor = cfg.compressor.map(|c| {
            (
                c.threshold_db.clamp(-60.0, 0.0),
                c.ratio.clamp(1.0, 20.0),
                db_to_gain(c.makeup_db.clamp(0.0, 24.0)),
            )
        });
        let had_echo = self.echo.is_some();
        self.echo = cfg.echo.map(|e| {
            let frames =
                (u64::from(e.time_ms.clamp(20, ECHO_MAX_MS)) * self.rate as u64 / 1000) as usize;
            (
                frames.clamp(1, self.line.len().saturating_sub(1).max(1)),
                e.feedback.clamp(0.0, 0.9),
                e.mix.clamp(0.0, 1.0),
            )
        });
        if !had_echo {
            // An echo switched on starts from silence, not old repeats.
            self.line.fill(0.0);
        }
        self.reverb_send = f32::from(cfg.reverb_send.min(127)) / 127.0;
        self.chorus_send = f32::from(cfg.chorus_send.min(127)) / 127.0;
    }

    /// Forgets the voice heard before: the echo's repeats, the
    /// compressor's level and the low cut's memory.
    pub fn reset(&mut self) {
        self.line.fill(0.0);
        self.pos = 0;
        self.env = 0.0;
        if let Some(f) = &mut self.low_cut {
            f.x = [0.0; 2];
            f.y = [0.0; 2];
        }
    }

    fn compress(&mut self, x: f32) -> f32 {
        let Some((threshold, ratio, makeup)) = self.compressor else {
            return x;
        };
        let level = x.abs();
        let k = if level > self.env {
            self.attack
        } else {
            self.release
        };
        self.env += (level - self.env) * k;
        if self.env < DENORMAL_FLOOR || !self.env.is_finite() {
            self.env = 0.0;
        }
        let over = 20.0 * self.env.max(1e-12).log10() - threshold;
        let g = if over > 0.0 {
            db_to_gain(-over * (1.0 - 1.0 / ratio))
        } else {
            1.0
        };
        x * g * makeup
    }

    fn echo(&mut self, x: f32) -> f32 {
        let Some((delay, feedback, mix)) = self.echo else {
            return x;
        };
        let len = self.line.len();
        let read = (self.pos + len - delay % len) % len;
        let d = self.line.get(read).copied().unwrap_or(0.0);
        let mut w = x + feedback * d;
        if w.abs() < DENORMAL_FLOOR || !w.is_finite() {
            w = 0.0;
        }
        if let Some(slot) = self.line.get_mut(self.pos) {
            *slot = w;
        }
        self.pos = (self.pos + 1) % len;
        x + mix * d
    }

    /// Runs `input` (mono) through the chain and adds it to the first
    /// `input.len()` frames of `buses`: the voice in the middle, and its
    /// sends.
    pub fn process(&mut self, input: &[f32], buses: &mut Buses) {
        let [dl, dr] = &mut buses.dry;
        let [rl, rr] = &mut buses.reverb;
        let [cl, cr] = &mut buses.chorus;
        for (i, &x) in input.iter().enumerate() {
            // A broken sample from the device is silence.
            let x = if x.is_finite() { x } else { 0.0 };
            let mut y = x * self.gain;
            if let Some(f) = &mut self.low_cut {
                y = f.process(y);
            }
            y = self.compress(y);
            y = self.echo(y);
            let (rv, ch) = (y * self.reverb_send, y * self.chorus_send);
            for (bus, v) in [
                (&mut *dl, y),
                (&mut *dr, y),
                (&mut *rl, rv),
                (&mut *rr, rv),
                (&mut *cl, ch),
                (&mut *cr, ch),
            ] {
                if let Some(s) = bus.get_mut(i) {
                    *s += v;
                }
            }
        }
    }
}
