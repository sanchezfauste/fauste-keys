//! What crosses the render's queues (spec §2.3). Each enum lives here
//! alone, so a feature adds a variant and the compiler shows every place
//! to update.

use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::chord::Chord;
use fk_model::config::ArrangerConfig;
use fk_model::section::Section;
use fk_model::touch::VelocityCurve;
use fk_model::transport::Request;
use fk_model::zones::{KeyboardPart, ZoneSettings};
use fk_style::Style;
use fk_synth::Instrument;
use fk_synth::fx::EffectSettings;

/// A message from a MIDI input port.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputEvent {
    pub message: MidiMessage,
    /// When the input thread received it, µs on its clock (the timestamp
    /// offset mode of spec §4.1 reads it; Phase 1 places every event at
    /// the start of the block).
    pub arrival_us: u64,
}

/// The conductor's orders to the render.
#[derive(Debug)]
pub enum RenderCommand {
    /// A transport request (start/stop, variations, fills, tempo…).
    Transport(Request),
    /// The style to play; the one it replaces leaves through the garbage
    /// queue.
    LoadStyle(Arc<Style>),
    /// The sound of one channel; the one it replaces leaves through the
    /// garbage queue.
    SetInstrument {
        group: u8,
        channel: u8,
        instrument: Option<Arc<Instrument>>,
    },
    /// A channel message for the synth (part volume, pan, sends, bank and
    /// program).
    Channel {
        group: u8,
        msg: MidiMessage,
    },
    SetEffects(EffectSettings),
    SetGroupVolume {
        group: u8,
        gain: f32,
    },
    SetArranger(ArrangerConfig),
    SetZones(ZoneSettings),
    /// Octave shift of a keyboard part, −2..=2.
    SetOctave {
        part: KeyboardPart,
        octave: i8,
    },
    /// The touch curve; the one it replaces leaves through the garbage
    /// queue (a table owns memory).
    SetTouch(Box<VelocityCurve>),
}

/// What the render tells the conductor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenderEvent {
    /// The playing section changed; `None` when the style stopped.
    SectionChanged(Option<Section>),
    ChordChanged(Option<Chord>),
    /// A channel asked for a sound: resolve it through the sound map and
    /// answer with [`RenderCommand::SetInstrument`].
    ProgramChange {
        group: u8,
        channel: u8,
        bank: u16,
        program: u8,
    },
    /// The style stopped (by Stop, an ending, sync stop or Panic).
    Stopped,
}

/// Something the render let go of. The conductor drops it, never the
/// audio thread.
#[derive(Debug)]
pub enum Garbage {
    Style(Arc<Style>),
    Instrument(Arc<Instrument>),
    Touch(Box<VelocityCurve>),
}

/// A message the render sent to the synth, for tests and listening
/// scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoggedEvent {
    /// Frames since the render's first frame.
    pub frame: u64,
    pub group: u8,
    pub msg: MidiMessage,
}
