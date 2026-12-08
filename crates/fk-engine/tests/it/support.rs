//! Instruments, settings and drivers for render tests.

use std::sync::Arc;

use fk_backends::Offline;
use fk_engine::{Render, RenderCommand, RenderHandle, RenderSettings};
use fk_model::config::{Config, SampleStorage};
use fk_synth::{Instrument, LoopMode, Region, Sample};

pub const SR: u32 = 48_000;
pub const BLOCK: usize = 128;

/// A looping full-scale sine (period 100 frames, root 60) with a short
/// release.
pub fn sine() -> Arc<Instrument> {
    let values: Vec<f32> = (0..4800)
        .map(|i| (2.0 * std::f32::consts::PI * i as f32 / 100.0).sin())
        .collect();
    let sample = Sample::from_f32("sine", SR, 1, &values, SampleStorage::F32);
    let mut r = Region::new(0, 4800);
    r.loop_mode = LoopMode::Continuous;
    r.loop_start = 0;
    r.loop_end = 4800;
    r.amp_env.release = 0.01;
    Arc::new(Instrument::new(
        "sine",
        vec![Arc::new(sample)],
        vec![r],
        None,
    ))
}

/// Default settings with an event log.
pub fn settings() -> RenderSettings {
    let mut s = RenderSettings::from_config(&Config::default(), SR, BLOCK);
    s.event_log = 8192;
    s
}

pub fn render() -> (Render, RenderHandle) {
    Render::new(&settings())
}

/// Renders `frames` stereo frames in blocks of `BLOCK`.
pub fn run(r: &mut Render, frames: usize) -> Vec<f32> {
    Offline {
        rate: SR,
        block: BLOCK,
        channels: 2,
    }
    .run(r, frames)
}

pub fn send(h: &mut RenderHandle, c: RenderCommand) {
    assert!(h.commands.push(c).is_ok(), "command queue full");
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}
