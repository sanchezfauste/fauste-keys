//! Signal-processing units the voices use. Allocation-free.

mod envelope;
mod filter;
mod lfo;

pub use envelope::{EnvelopeState, Stage};
pub use filter::{DENORMAL_FLOOR, LowPass};
pub use lfo::Lfo;

/// Below this level (−96 dB) a voice is silent.
pub const SILENCE: f32 = 1.584_893_2e-5;
