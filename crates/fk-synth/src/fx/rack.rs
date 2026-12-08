//! The effects rack: the send returns mixed with the dry bus, then the
//! master chain (EQ, compressor, limiter).

use fk_model::config::{ChorusType, Config, ReverbType};

use super::{Chorus, Compressor, Limiter, MasterEq, Reverb};
use crate::Buses;

/// The first `n` values of side `i` of a bus.
fn part(b: &[Vec<f32>; 2], i: usize, n: usize) -> &[f32] {
    b.get(i).and_then(|v| v.get(..n)).unwrap_or(&[])
}

/// What the user can change about the effects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectSettings {
    pub reverb: ReverbType,
    pub chorus: ChorusType,
    /// Low shelf, mid peak, high shelf, in dB.
    pub eq_db: [f32; 3],
    pub ceiling_db: f32,
    pub master_gain: f32,
}

impl EffectSettings {
    pub fn from_config(cfg: &Config) -> EffectSettings {
        let s = &cfg.sound;
        EffectSettings {
            reverb: s.reverb_type,
            chorus: s.chorus_type,
            eq_db: [s.eq_low_db, s.eq_mid_db, s.eq_high_db],
            ceiling_db: s.limiter_ceiling_db,
            master_gain: s.master_volume,
        }
    }
}

pub struct Effects {
    reverb: Reverb,
    chorus: Chorus,
    eq: MasterEq,
    compressor: Compressor,
    limiter: Limiter,
    gain: f32,
}

impl Effects {
    /// `max_block` is the most frames one `process` call renders.
    pub fn new(s: &EffectSettings, rate: u32, _max_block: usize) -> Effects {
        let mut fx = Effects {
            reverb: Reverb::new(rate),
            chorus: Chorus::new(rate),
            eq: MasterEq::new(rate),
            compressor: Compressor::new(rate),
            limiter: Limiter::new(rate, s.ceiling_db),
            gain: 1.0,
        };
        fx.set(s);
        fx
    }

    /// Applies new settings; allocation-free.
    pub fn set(&mut self, s: &EffectSettings) {
        self.reverb.set_type(s.reverb);
        self.chorus.set_type(s.chorus);
        self.eq.set(s.eq_db);
        self.limiter.set_ceiling(s.ceiling_db);
        self.gain = if s.master_gain.is_finite() {
            s.master_gain.clamp(0.0, 4.0)
        } else {
            0.0
        };
    }

    /// Mixes the first `frames` frames of `buses` into `out_l`/`out_r`
    /// (overwritten) through the master chain.
    pub fn process(&mut self, buses: &Buses, frames: usize, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = frames.min(out_l.len()).min(out_r.len());
        let (Some(l), Some(r)) = (out_l.get_mut(..n), out_r.get_mut(..n)) else {
            return;
        };
        for (out, i) in [(&mut *l, 0), (&mut *r, 1)] {
            out.fill(0.0);
            for (o, x) in out.iter_mut().zip(part(&buses.dry, i, n)) {
                *o = if x.is_finite() { *x } else { 0.0 };
            }
        }
        self.reverb
            .process(part(&buses.reverb, 0, n), part(&buses.reverb, 1, n), l, r);
        self.chorus
            .process(part(&buses.chorus, 0, n), part(&buses.chorus, 1, n), l, r);
        for x in l.iter_mut().chain(r.iter_mut()) {
            *x *= self.gain;
        }
        self.eq.process(l, r);
        self.compressor.process(l, r);
        self.limiter.process(l, r);
    }
}
