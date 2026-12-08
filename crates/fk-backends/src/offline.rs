//! Renders into memory, block by block, with time driven by the caller.

use crate::AudioCallback;

/// A backend without a device, for tests and file rendering.
#[derive(Clone, Copy, Debug)]
pub struct Offline {
    pub rate: u32,
    /// Frames per call (the last call may be shorter).
    pub block: usize,
    pub channels: usize,
}

impl Offline {
    /// Calls `cb` until `frames` frames are rendered and returns them,
    /// interleaved.
    pub fn run(&self, cb: &mut dyn AudioCallback, frames: usize) -> Vec<f32> {
        let channels = self.channels.max(1);
        let block = self.block.max(1);
        let mut out = vec![0.0; frames * channels];
        for chunk in out.chunks_mut(block * channels) {
            let n = chunk.len() / channels;
            cb.process(chunk, n, channels);
        }
        out
    }
}
