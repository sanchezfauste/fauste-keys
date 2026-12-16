//! The render (spec §4.1): live input, the style sequencer, the synth and
//! the effects, driven by an audio backend once per block. It talks to the
//! rest of the application only through lock-free queues and a block of
//! telemetry atomics (spec §2.3).
#![deny(clippy::indexing_slicing)]

pub mod audio;
mod command;
pub mod conductor;
pub mod editor;
mod keyboard;
pub mod loader;
pub mod mic;
mod output;
pub mod pads;
mod parts;
mod plugin_out;
pub mod plugins;
pub mod recorder;
mod render;
pub mod score;
mod sequencer;
pub mod snapshot;
mod song;
pub mod sounds;
pub mod stream;
mod telemetry;

pub use command::{Garbage, InputEvent, LoggedEvent, RenderCommand, RenderEvent, SoundAdjust};
pub use render::{Render, RenderHandle, RenderLink, RenderSettings};
pub use song::{SONG_RATIO_MAX, SONG_RATIO_MIN, SongRequest, SongSound, SongSounds, SongState};
pub use telemetry::Telemetry;
/// Telemetry setters, for interface tests.
#[cfg(feature = "testing")]
pub use telemetry::set as telemetry_set;

/// The synth's channel group for live input.
pub const KEYBOARD: usize = 0;
/// The synth's channel group for the style's parts (channels 9–16).
pub const ACCOMPANIMENT: usize = 1;
/// The synth's channel group for the song player (Phase 3).
pub const SONG: usize = 2;
/// How many channel groups the render's synth has.
pub const GROUPS: usize = 3;
