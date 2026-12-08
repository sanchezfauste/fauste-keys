//! Instruments and helpers for synth tests.

use std::sync::Arc;

use fk_model::config::SampleStorage;
use fk_synth::{Instrument, LoopMode, Region, Sample};

pub const SR: u32 = 48_000;

/// A sine sample of `period` frames per cycle, `frames` long, as 16-bit.
pub fn sine_values(period: usize, frames: usize, amp: f32) -> Vec<i16> {
    (0..frames)
        .map(|i| {
            let x = (2.0 * std::f32::consts::PI * i as f32 / period as f32).sin();
            (x * amp * 32767.0).round() as i16
        })
        .collect()
}

/// One region over one sine sample, looping all of it when `looped`.
pub fn sine_instrument(
    rate: u32,
    period: usize,
    frames: usize,
    root: u8,
    looped: bool,
) -> Arc<Instrument> {
    let sample = Sample::from_i16(
        "sine",
        rate,
        1,
        &sine_values(period, frames, 1.0),
        SampleStorage::F32,
    );
    let mut r = Region::new(0, frames);
    r.root_key = root;
    if looped {
        r.loop_mode = LoopMode::Continuous;
        r.loop_start = 0;
        r.loop_end = frames;
    }
    Arc::new(Instrument {
        name: "sine".into(),
        samples: vec![Arc::new(sample)],
        regions: vec![r],
    })
}

/// Rising zero crossings of a signal.
pub fn rising_crossings(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

/// The largest frame-to-frame step.
pub fn max_step(x: &[f32]) -> f32 {
    x.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

#[allow(dead_code, reason = "used by the synth tests (Task 5)")]
pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}
