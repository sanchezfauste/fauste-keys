//! The sampler (spec §4.4): one instrument model for every sound format,
//! real-time-safe voices and MIDI channel groups, and the SoundFont loader.
#![deny(clippy::indexing_slicing)]

pub mod channel;
pub mod decode;
pub mod dsp;
pub mod fx;
mod instrument;
mod options;
pub mod organ;
pub mod sf2;
pub mod sfz;
pub mod stream;
mod synth;
#[cfg(feature = "testing")]
pub mod testing;
pub mod voice;

pub use instrument::{
    Crossfade, Envelope, FilterParams, Instrument, KeySwitch, LoadWarning, LoopMode, OffMode,
    Preset, Region, Sample, SampleData, SoundBank, Trigger, VelocityGain, Vibrato,
};
pub use options::LoadOptions;
pub use sfz::SfzWarning;
pub use synth::{Buses, CHANNELS, Synth, SynthEvent, SynthSettings};
