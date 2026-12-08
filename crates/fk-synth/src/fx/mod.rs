//! The shared effects (spec §4.4): reverb and chorus fed by the synth's
//! send buses. Every `process` and `set_*` is allocation-free; buffers are
//! sized at construction for the largest setting.

mod chorus;
mod delay;
mod dynamics;
mod eq;
mod rack;
mod reverb;

pub use chorus::Chorus;
pub use dynamics::{Compressor, Limiter};
pub use eq::MasterEq;
pub use rack::{EffectSettings, Effects};
pub use reverb::Reverb;
