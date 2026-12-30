//! What crosses the render's queues (spec §2.3). Each enum lives here
//! alone, so a feature adds a variant and the compiler shows every place
//! to update.

use fk_model::insert::InsertSettings;
use std::sync::Arc;

use fk_plugins::link::Link;

use fk_midi::{MidiMessage, Song};
use fk_model::chord::Chord;
use fk_model::chord_loop::{ChordLoop, LoopRequest};
use fk_model::config::{ArrangerConfig, ChordLoopConfig};
use fk_model::section::Section;
use fk_model::soundmap::{KeyRange, VelocityZone, apply_zones};
use fk_model::touch::VelocityCurve;
use fk_model::transport::Request;
use fk_model::zones::{KeyboardPart, ZoneSettings};
use fk_style::Style;
use fk_synth::Instrument;
use fk_synth::fx::EffectSettings;

use crate::song::{SongRequest, SongSounds};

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
    /// Starts copying the mix and the synth's messages into a recording's
    /// queues (Phase 6, R41), or stops; the tap it replaces leaves through
    /// the garbage queue.
    Record(Option<Box<crate::recorder::RecordTap>>),
    /// The style editor records an accompaniment part (Phase 7, R62): the
    /// keys sound on that part's channel instead of the keyboard parts,
    /// and come back as [`RenderEvent::EditorNote`]; `None` ends it.
    SetEditorTap(Option<u8>),
    /// The style editor's edit of the playing style: it plays at once,
    /// from the position reached (Phase 7, R66); the one it replaces
    /// leaves through the garbage queue.
    ReplaceStyle(Arc<Style>),
    /// Each channel group's MIDI output route (Phase 6, R44): keyboard,
    /// accompaniment, song.
    SetMidiOut([fk_model::config::MidiOutRoute; 3]),
    /// The microphone's input queue, or none; the one it replaces leaves
    /// through the garbage queue (Phase 6, R48).
    SetMicInput(Option<Box<crate::mic::MicInput>>),
    /// The voice heard or muted (R50).
    SetMicOn(bool),
    /// The voice chain's settings (R49).
    SetVoice(fk_synth::fx::VoiceSettings),
    /// The style to play; the one it replaces leaves through the garbage
    /// queue.
    LoadStyle(Arc<Style>),
    /// The sound of one channel; the one it replaces leaves through the
    /// garbage queue.
    SetInstrument {
        group: u8,
        channel: u8,
        instrument: Option<Arc<Instrument>>,
        /// The sound map's transpose, volume offset and velocity zones.
        adjust: SoundAdjust,
    },
    /// A channel message for the synth (part volume, pan, sends, bank and
    /// program).
    Channel {
        group: u8,
        msg: MidiMessage,
    },
    SetEffects(EffectSettings),
    /// A keyboard part's insert effect.
    SetInsert {
        part: KeyboardPart,
        settings: InsertSettings,
    },
    /// The rotary inserts slow or fast.
    SetRotaryFast(bool),
    /// A keyboard part plays a CLAP plugin through this link (`None`: its
    /// sampler sound again); the old link leaves through the garbage
    /// queue.
    SetPlugin {
        part: KeyboardPart,
        link: Option<Arc<Link>>,
    },
    SetGroupVolume {
        group: u8,
        gain: f32,
    },
    /// The part mixer's override of a style or song channel's volume;
    /// `None` gives the channel back to its file (R69).
    SetMixVolume {
        group: u8,
        channel: u8,
        value: Option<u8>,
    },
    SetArranger(ArrangerConfig),
    SetZones(ZoneSettings),
    /// Octave shift of a keyboard part, −2..=2.
    SetOctave {
        part: KeyboardPart,
        octave: i8,
    },
    /// The drawbar organ a keyboard part plays instead of its sampler
    /// sound; `None` hands it back (Phase 7, R59).
    SetOrgan {
        part: KeyboardPart,
        settings: Option<fk_model::organ::OrganSettings>,
    },
    /// A right-hand part's arpeggiator (Phase 7, R60); ignored for Left.
    SetArp {
        part: KeyboardPart,
        settings: fk_model::arpeggio::ArpSettings,
    },
    /// The touch curve; the one it replaces leaves through the garbage
    /// queue (a table owns memory).
    SetTouch(Box<VelocityCurve>),
    /// The chord the accompaniment follows, as if the chord zone had
    /// played it (a style preview); `None` forgets it.
    SetChord(Option<Chord>),
    /// The song to play, stopped at its start, with the sounds its
    /// programs resolved to; the ones it replaces leave through the
    /// garbage queue.
    LoadSong {
        song: Arc<Song>,
        sounds: Arc<SongSounds>,
    },
    /// The song's sounds resolved again (sources or sound map changed).
    SetSongSounds(Arc<SongSounds>),
    /// The song transport.
    Song(SongRequest),
    /// A pad's phrase and settings (Phase 5); the phrase it replaces goes
    /// to the garbage queue.
    SetPad {
        pad: u8,
        phrase: Option<Arc<crate::pads::Phrase>>,
        looped: bool,
        transpose: bool,
    },
    Pad(crate::pads::PadRequest),
    /// A press of *Record chords* or *Chord loop* (R75, R77).
    ChordLoop(LoopRequest),
    /// A recalled chord loop (R80); the one it replaces leaves through the
    /// garbage queue.
    /// The number, one more each time, comes back with the recordings that
    /// end after it.
    LoadChordLoop(Arc<ChordLoop>, u32),
    /// An empty loop with room for the next recording; the one it replaces
    /// leaves through the garbage queue.
    SetLoopBlank(Arc<ChordLoop>),
    SetLoopConfig(ChordLoopConfig),
    /// The chord loop waits while a preview or the style editor plays.
    SuspendLoop(bool),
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
    /// A part's plugin missed too many blocks in a row: fall back to the
    /// sampler.
    PluginDropped(KeyboardPart),
    /// A key played for the style editor, at `tick` of the playing Main
    /// section's `lap`-th pass (R62).
    EditorNote {
        tick: u32,
        lap: u32,
        msg: MidiMessage,
    },
    /// The style editor's tap ended, where the Main section had reached
    /// (tick and lap), if it was playing.
    EditorTapEnded(Option<(u32, u32)>),
}

/// Something the render let go of. The conductor drops it, never the
/// audio thread; a [`Garbage::RecordedLoop`] it keeps.
#[derive(Debug)]
pub enum Garbage {
    Style(Arc<Style>),
    Instrument(Arc<Instrument>),
    Touch(Box<VelocityCurve>),
    Song(Arc<Song>),
    SongSounds(Arc<SongSounds>),
    Phrase(Arc<crate::pads::Phrase>),
    PluginLink(Arc<Link>),
    Tap(Box<crate::recorder::RecordTap>),
    Mic(Box<crate::mic::MicInput>),
    ChordLoop(Arc<ChordLoop>),
    /// Not garbage: a chord loop just recorded, which the render plays from
    /// now on (R75), with the number of the last loop loaded: a recall sent
    /// since then replaces it.
    RecordedLoop(Arc<ChordLoop>, u32),
}

/// A message the render sent to the synth, for tests and listening
/// scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoggedEvent {
    /// Frames since the render's first frame.
    pub frame: u64,
    pub group: u8,
    pub msg: MidiMessage,
    /// Set for a note moved to a new key without a new attack (R31): `msg`
    /// is then a note-off of the key it left, and this is the key it plays
    /// from now on (no message was sent to the synth).
    pub shifted_to: Option<u8>,
}

/// How a channel plays what it is sent (spec §4.3): the sound map's
/// transpose, volume offset, velocity zones and key range, ready for the
/// render.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundAdjust {
    /// Semitones added to every note.
    pub transpose: i8,
    /// Linear gain of the channel.
    pub gain: f32,
    /// Velocity in → velocity out; 0 drops the note.
    pub velocity: [u8; 128],
    /// The lowest and highest key that plays (before `transpose`); other
    /// keys are dropped.
    pub keys: (u8, u8),
}

impl SoundAdjust {
    /// Plays everything as sent.
    pub const NEUTRAL: SoundAdjust = SoundAdjust {
        transpose: 0,
        gain: 1.0,
        velocity: identity(),
        keys: (0, 127),
    };

    pub fn from_resolved(
        transpose: i8,
        volume_offset_db: f32,
        zones: &[VelocityZone],
    ) -> SoundAdjust {
        let mut velocity = [0u8; 128];
        for (v, out) in (0u8..).zip(velocity.iter_mut()) {
            *out = if v == 0 {
                0
            } else {
                apply_zones(zones, v).unwrap_or(0)
            };
        }
        let gain = 10f32.powf(volume_offset_db / 20.0);
        SoundAdjust {
            transpose,
            gain: if gain.is_finite() { gain } else { 1.0 },
            velocity,
            keys: (0, 127),
        }
    }

    /// The same adjustment playing only `range` (every key for `None`).
    pub fn with_key_range(self, range: Option<KeyRange>) -> SoundAdjust {
        SoundAdjust {
            keys: range.map_or((0, 127), |k| (k.lo, k.hi)),
            ..self
        }
    }

    /// Whether a note on `key` plays.
    pub fn plays_key(&self, key: u8) -> bool {
        (self.keys.0..=self.keys.1).contains(&key)
    }
}

// A const fn cannot call `get_mut`; the loop keeps `i` below 128.
#[allow(clippy::indexing_slicing)]
const fn identity() -> [u8; 128] {
    let mut t = [0u8; 128];
    let mut i = 0;
    while i < 128 {
        t[i] = i as u8;
        i += 1;
    }
    t
}
