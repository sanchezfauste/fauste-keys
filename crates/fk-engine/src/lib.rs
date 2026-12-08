//! The render (spec §4.1): live input, the style sequencer, the synth and
//! the effects, driven by an audio backend once per block. It talks to the
//! rest of the application only through lock-free queues and a block of
//! telemetry atomics (spec §2.3).
#![deny(clippy::indexing_slicing)]

pub mod audio;
mod command;
mod keyboard;
pub mod loader;
mod output;
mod parts;
mod render;
mod sequencer;
pub mod sounds;
mod telemetry;

pub use command::{Garbage, InputEvent, LoggedEvent, RenderCommand, RenderEvent, SoundAdjust};
pub use render::{Render, RenderHandle, RenderSettings};
pub use telemetry::Telemetry;

/// The synth's channel group for live input.
pub const KEYBOARD: usize = 0;
/// The synth's channel group for the style's parts (channels 9–16).
pub const ACCOMPANIMENT: usize = 1;
/// The synth's channel group for the song player (Phase 3).
pub const SONG: usize = 2;
/// How many channel groups the render's synth has.
pub const GROUPS: usize = 3;
