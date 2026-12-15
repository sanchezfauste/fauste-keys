//! Audio backends (spec §2.1): the callback a backend drives, a cpal
//! device output, a `Null` backend that keeps time without a device, and
//! an `Offline` backend that renders into memory for tests.
#![deny(clippy::indexing_slicing)]

mod cpal_backend;
mod null;
mod offline;

pub use cpal_backend::{
    BackendError, CpalBackend, CpalInput, CpalStream, ErrorClass, StreamPlan, classify,
    input_preference,
};
pub use null::{Null, NullHandle};
pub use offline::Offline;

/// What a backend calls once per block.
pub trait AudioCallback: Send {
    /// Fills `out`, `frames · channels` interleaved samples, overwriting
    /// whatever it holds. Runs on the audio thread: it must not allocate,
    /// lock, log or block.
    fn process(&mut self, out: &mut [f32], frames: usize, channels: usize);
}
