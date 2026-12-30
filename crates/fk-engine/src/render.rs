//! The render (spec §4.1), called by the audio backend once per block.

use fk_model::insert::InsertSettings;
use std::sync::Arc;
use std::time::Instant;

use fk_backends::AudioCallback;
use fk_midi::MidiMessage;
use fk_model::chord::Chord;
use fk_model::chord_loop::{ChordLooper, LoopLight};
use fk_model::config::{ArrangerConfig, ChordLoopConfig, Config};
use fk_model::section::{Section, SectionSet};
use fk_model::touch::VelocityCurve;
use fk_model::transport::{Action, Request, Transport};
use fk_synth::fx::{EffectSettings, Effects};
use fk_synth::{Buses, Synth, SynthSettings};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::command::{Garbage, InputEvent, LoggedEvent, RenderCommand, RenderEvent};
use crate::keyboard::{self, Context, KeyNews, Keyboard};
use crate::output::Output;
use crate::parts::{FIRST_CHANNEL, Feel, Late};
use crate::sequencer::{Chords, Sequencer};
use crate::snapshot::{LoopView, TransportView};
use crate::song::{SongSequencer, SongState};
use crate::stream::StreamReader;
use crate::telemetry::{Telemetry, set};
use crate::{ACCOMPANIMENT, GROUPS};
use fk_model::zones::KeyboardPart;

const ALL_SOUND_OFF: u8 = 120;
const RESET_CONTROLLERS: u8 = 121;
const ALL_NOTES_OFF: u8 = 123;

/// The tempo before any style is loaded, BPM × 100.
const DEFAULT_TEMPO: u32 = 12_000;

/// Everything a render is built from; capacities come from the config.
#[derive(Clone, Debug)]
pub struct RenderSettings {
    pub sample_rate: u32,
    /// The most frames one internal pass renders; a device buffer larger
    /// than this is processed in chunks.
    pub max_block: usize,
    pub synth: SynthSettings,
    pub effects: EffectSettings,
    /// The keyboard parts' insert effects (Right 1, Right 2, Right 3, Left).
    pub inserts: [InsertSettings; 4],
    pub arranger: ArrangerConfig,
    pub touch: VelocityCurve,
    /// Semitones added to every incoming key.
    pub input_transpose: i8,
    /// Capacity of the command, event and garbage queues.
    pub queue_capacity: usize,
    /// Capacity of the MIDI input queue.
    pub input_capacity: usize,
    pub max_commands_per_block: usize,
    pub sounding_notes_per_part: usize,
    /// Events kept by [`Render::event_log`]; 0 keeps none.
    pub event_log: usize,
    /// The share of a chunk's duration the render waits for a plugin.
    pub plugin_deadline_ratio: f32,
    /// Chunks a plugin may miss in a row before its part falls back.
    pub plugin_misses_to_drop: u32,
    /// Events kept per plugin part while its plugin is busy.
    pub plugin_events: usize,
    /// Messages queued for the MIDI output (Phase 6).
    pub midi_out_queue: usize,
    /// The microphone's voice chain at start (Phase 6).
    pub voice: fk_synth::fx::VoiceSettings,
    /// Keys each arpeggiator holds (Phase 7).
    pub arp_notes: usize,
    pub chord_loop: ChordLoopConfig,
}

impl RenderSettings {
    pub fn from_config(cfg: &Config, sample_rate: u32, max_block: usize) -> RenderSettings {
        let max_block = max_block.max(1);
        RenderSettings {
            sample_rate,
            max_block,
            synth: SynthSettings::from_config(cfg, sample_rate, max_block, GROUPS),
            effects: EffectSettings::from_config(cfg),
            inserts: cfg.sound.inserts,
            arranger: cfg.arranger.clone(),
            touch: cfg.midi.touch.clone(),
            input_transpose: cfg.midi.input_transpose,
            queue_capacity: cfg.tuning.render_queue_capacity as usize,
            input_capacity: cfg.tuning.midi_queue_capacity as usize,
            max_commands_per_block: cfg.tuning.max_commands_per_block as usize,
            sounding_notes_per_part: cfg.tuning.sounding_notes_per_part as usize,
            event_log: 0,
            plugin_deadline_ratio: cfg.tuning.plugin_deadline_ratio,
            plugin_misses_to_drop: cfg.tuning.plugin_misses_to_drop,
            plugin_events: cfg.tuning.plugin_events_per_block as usize,
            midi_out_queue: cfg.midi_out.queue as usize,
            voice: fk_synth::fx::VoiceSettings::from(&cfg.mic),
            arp_notes: cfg.arpeggiator.max_notes as usize,
            chord_loop: cfg.chord_loop,
        }
    }
}

/// The other ends of the render's queues.
pub struct RenderHandle {
    pub commands: Producer<RenderCommand>,
    pub input: Producer<InputEvent>,
    pub events: Consumer<RenderEvent>,
    pub garbage: Consumer<Garbage>,
    pub telemetry: Arc<Telemetry>,
    /// The disk streaming reader, when the synth streams.
    pub stream: Option<StreamReader>,
    /// What the render routes to the MIDI output (Phase 6, R45), for the
    /// sender thread to take.
    pub midi_out: Option<Consumer<fk_midi::MidiMessage>>,
    /// The render's sample rate and largest chunk, for plugin links.
    pub sample_rate: u32,
    pub max_block: usize,
}

/// The render's queues the conductor keeps: everything but MIDI input,
/// which goes to the input thread.
pub struct RenderLink {
    pub commands: Producer<RenderCommand>,
    pub events: Consumer<RenderEvent>,
    pub garbage: Consumer<Garbage>,
    pub telemetry: Arc<Telemetry>,
    /// Kept for as long as the render may play streamed samples.
    pub stream: Option<StreamReader>,
    /// The render's sample rate and largest chunk, for plugin links.
    pub sample_rate: u32,
    pub max_block: usize,
}

impl RenderHandle {
    /// The conductor's part and the input thread's part.
    pub fn split(self) -> (RenderLink, Producer<InputEvent>) {
        (
            RenderLink {
                commands: self.commands,
                events: self.events,
                garbage: self.garbage,
                telemetry: self.telemetry,
                stream: self.stream,
                sample_rate: self.sample_rate,
                max_block: self.max_block,
            },
            self.input,
        )
    }
}

pub struct Render {
    out: Output,
    effects: Effects,
    left: Vec<f32>,
    right: Vec<f32>,
    commands: Consumer<RenderCommand>,
    input: Consumer<InputEvent>,
    telemetry: Arc<Telemetry>,
    rate: u32,
    max_block: usize,
    max_commands: usize,
    /// Frames rendered since the render was built.
    frames: u64,
    blocks: u64,
    sequencer: Sequencer,
    song: SongSequencer,
    pads: crate::pads::Pads,
    /// The microphone: its queue, the voice chain, whether it is heard,
    /// a pass of its samples, whether the queue is filled enough to read
    /// from, and the input peak and late passes for the telemetry.
    mic: Option<Box<crate::mic::MicInput>>,
    voice: fk_synth::fx::VoiceChain,
    mic_on: bool,
    mic_buf: Vec<f32>,
    mic_primed: bool,
    /// The queue's lowest fill in this window, and the frames the window
    /// has run: an input that keeps more than it needs is trimmed by its
    /// lowest fill, so bursts are not mistaken for drift.
    mic_low: usize,
    mic_seen: usize,
    mic_level: f32,
    mic_underruns: u64,
    /// The style ran at the end of the last pass: pads stop with it (R39).
    style_ran: bool,
    /// A command waiting for room in the garbage queue.
    held: Option<RenderCommand>,
    /// The keys held on the input, for the screen's keyboard.
    held_keys: HeldKeys,
    key_touch: KeyTouch,
    /// The input's last pitch bend, for the on-screen wheel.
    input_bend: i16,
    /// The accompaniment part the style editor records, and the keys it
    /// holds there.
    editor_part: Option<u8>,
    editor_keys: HeldKeys,
    touch: Box<VelocityCurve>,
    arranger: ArrangerConfig,
    keyboard: Keyboard,
    looper: ChordLooper,
    /// The number of the last loop loaded, for [`Garbage::RecordedLoop`].
    loop_loads: u32,
    transport: Transport,
    plugin_deadline_ratio: f32,
    plugin_misses_to_drop: u32,
}

/// A note-on or note-off of the input moved to the accompaniment part
/// the style editor records.
fn editor_note(msg: MidiMessage, part: u8) -> Option<MidiMessage> {
    let ch = FIRST_CHANNEL + (part & 7);
    match msg {
        MidiMessage::NoteOn { key, vel, .. } => Some(MidiMessage::NoteOn { ch, key, vel }),
        MidiMessage::NoteOff { key, vel, .. } => Some(MidiMessage::NoteOff { ch, key, vel }),
        _ => None,
    }
}

fn is_note_on(msg: MidiMessage) -> bool {
    matches!(msg, MidiMessage::NoteOn { vel, .. } if vel > 0)
}

fn note_key(msg: MidiMessage) -> u8 {
    match msg {
        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => key,
        _ => 0,
    }
}

/// One bit per key held on the input.
#[derive(Clone, Copy, Debug, Default)]
struct HeldKeys([u64; 2]);

/// How each key held on the input was struck and is pressed: its
/// note-on velocity, its polyphonic pressure and the channel pressure,
/// for the on-screen keyboard's key motion.
#[derive(Clone, Copy, Debug)]
struct KeyTouch {
    velocity: [u8; 128],
    poly: [u8; 128],
    channel: u8,
}

impl Default for KeyTouch {
    fn default() -> Self {
        Self {
            velocity: [0; 128],
            poly: [0; 128],
            channel: 0,
        }
    }
}

impl KeyTouch {
    fn note(&mut self, msg: MidiMessage) {
        match msg {
            MidiMessage::NoteOn { key, vel, .. } => {
                if let Some(v) = self.velocity.get_mut(usize::from(key)) {
                    *v = vel;
                }
                if vel == 0
                    && let Some(p) = self.poly.get_mut(usize::from(key))
                {
                    *p = 0;
                }
            }
            MidiMessage::NoteOff { key, .. } => {
                if let Some(v) = self.velocity.get_mut(usize::from(key)) {
                    *v = 0;
                }
                if let Some(p) = self.poly.get_mut(usize::from(key)) {
                    *p = 0;
                }
            }
            MidiMessage::PolyPressure { key, value, .. } => {
                if let Some(p) = self.poly.get_mut(usize::from(key)) {
                    *p = value;
                }
            }
            MidiMessage::ChannelPressure { value, .. } => self.channel = value,
            _ => {}
        }
    }

    /// The velocity and pressure of `key`; nothing for a key let go.
    fn of(&self, key: usize) -> (u8, u8) {
        let v = self.velocity.get(key).copied().unwrap_or(0);
        if v == 0 {
            return (0, 0);
        }
        let poly = self.poly.get(key).copied().unwrap_or(0);
        (v, poly.max(self.channel))
    }
}

impl HeldKeys {
    fn held(self, key: u8) -> bool {
        self.0
            .get(usize::from(key / 64))
            .is_some_and(|w| w & (1u64 << (key % 64)) != 0)
    }

    fn note(&mut self, msg: MidiMessage) {
        let (key, on) = match msg {
            MidiMessage::NoteOn { key, vel, .. } => (key, vel > 0),
            MidiMessage::NoteOff { key, .. } => (key, false),
            _ => return,
        };
        let bit = 1u64 << (key % 64);
        if let Some(w) = self.0.get_mut(usize::from(key / 64)) {
            if on {
                *w |= bit;
            } else {
                *w &= !bit;
            }
        }
    }
}

impl Render {
    pub fn new(s: &RenderSettings) -> (Render, RenderHandle) {
        let max_block = s.max_block.max(1);
        let q = s.queue_capacity.max(1);
        let (cmd_tx, cmd_rx) = RingBuffer::new(q);
        let (in_tx, in_rx) = RingBuffer::new(s.input_capacity.max(1));
        let (ev_tx, ev_rx) = RingBuffer::new(q);
        let (gb_tx, gb_rx) = RingBuffer::new(q);
        let (out_tx, out_rx) = RingBuffer::new(s.midi_out_queue.max(1));
        let telemetry = Arc::new(Telemetry::default());
        set::section(&telemetry, u32::MAX);
        set::pending(&telemetry, u32::MAX);
        let mut synth_settings = s.synth.clone();
        synth_settings.max_block = max_block;
        let mut synth = Synth::new(&synth_settings);
        for (part, insert) in KeyboardPart::ALL.into_iter().zip(&s.inserts) {
            synth.set_insert(keyboard::channel(part), insert);
        }
        let out = Output::new(
            synth,
            Buses::new(max_block),
            max_block,
            s.plugin_events.max(1),
            s.event_log,
            (ev_tx, gb_tx, out_tx),
        );
        let render = Render {
            out,
            effects: Effects::new(&s.effects, s.sample_rate, max_block),
            left: vec![0.0; max_block],
            right: vec![0.0; max_block],
            commands: cmd_rx,
            input: in_rx,
            telemetry: Arc::clone(&telemetry),
            rate: s.sample_rate.max(1),
            max_block,
            max_commands: s.max_commands_per_block.max(1),
            frames: 0,
            blocks: 0,
            sequencer: Sequencer::new(s.sample_rate, s.sounding_notes_per_part),
            song: SongSequencer::new(s.sample_rate, s.sounding_notes_per_part),
            pads: crate::pads::Pads::new(s.sample_rate),
            mic: None,
            voice: {
                let mut v = fk_synth::fx::VoiceChain::new(s.sample_rate);
                v.set(&s.voice);
                v
            },
            mic_on: false,
            mic_buf: vec![0.0; max_block],
            mic_primed: false,
            mic_low: usize::MAX,
            mic_seen: 0,
            mic_level: 0.0,
            mic_underruns: 0,
            style_ran: false,
            held: None,
            held_keys: HeldKeys::default(),
            key_touch: KeyTouch::default(),
            input_bend: 0,
            editor_part: None,
            editor_keys: HeldKeys::default(),
            touch: Box::new(s.touch.clone()),
            arranger: s.arranger.clone(),
            keyboard: Keyboard::new(&s.arranger, s.input_transpose, s.arp_notes),
            looper: ChordLooper::new(s.chord_loop),
            loop_loads: 0,
            transport: Transport::new(SectionSet::default(), DEFAULT_TEMPO, &s.arranger),
            plugin_deadline_ratio: s.plugin_deadline_ratio.clamp(0.0, 1.0),
            plugin_misses_to_drop: s.plugin_misses_to_drop.max(1),
        };
        set::transport(&telemetry, TransportView::of(&render.transport).bits());
        let stream = render
            .out
            .synth
            .rings()
            .and_then(|rings| StreamReader::spawn(rings, Arc::clone(&telemetry)));
        let handle = RenderHandle {
            commands: cmd_tx,
            input: in_tx,
            events: ev_rx,
            garbage: gb_rx,
            telemetry,
            stream,
            midi_out: Some(out_rx),
            sample_rate: s.sample_rate.max(1),
            max_block,
        };
        (render, handle)
    }

    /// The messages sent to the synth so far (up to the configured
    /// capacity).
    pub fn event_log(&self) -> &[LoggedEvent] {
        self.out.log()
    }

    /// The (group, channel, key) of every synth voice whose key is down,
    /// for tests.
    pub fn voices_held(&self) -> impl Iterator<Item = (usize, u8, u8)> + '_ {
        self.out.synth.held()
    }

    pub fn clear_event_log(&mut self) {
        self.out.clear_log();
    }

    /// The playing section, its bar and beat (from 1); `None` when
    /// stopped.
    pub fn position(&self) -> Option<(Section, u32, u32)> {
        self.sequencer.position()
    }

    /// The song's state.
    pub fn song_state(&self) -> SongState {
        self.song.state()
    }

    /// The song's bar and beat (from 1), `None` without a song.
    pub fn song_position(&self) -> Option<(u32, u32)> {
        self.song.position().map(|(_, bar, beat)| (bar, beat))
    }

    /// The instrument a synth channel plays, for tests.
    pub fn instrument(&self, group: usize, channel: u8) -> Option<&Arc<fk_synth::Instrument>> {
        self.out.synth.instrument(group, channel)
    }

    /// The chord the accompaniment follows.
    pub fn chord(&self) -> Option<Chord> {
        self.keyboard.chord()
    }

    /// One pass of at most `max_block` frames into `left`/`right`.
    fn chunk(&mut self, len: usize) {
        self.out.begin(self.frames, len);
        // Retired instruments go first: commands must not take every free
        // garbage slot and leave the retire list to overflow.
        self.out.hand_off();
        self.apply_commands();
        self.drain_input();
        self.chord_window(len);
        // The plugins start on this chunk while the rest is rendered.
        self.out.signal_plugins();
        self.out.hand_off();
        let feel = Feel {
            chord: self.keyboard.chord(),
            mutes: self.transport.silenced(),
            accompaniment: self.transport.accompaniment(),
            wait: self
                .keyboard
                .reading(&self.arranger, self.transport.transpose())
                // Keys landing one after another each restart the window.
                .then(|| self.window_frames().saturating_mul(2)),
        };
        let mut chords = Chords {
            looper: &mut self.looper,
            keyboard: &mut self.keyboard,
        };
        self.sequencer
            .advance(len, feel, &mut self.transport, &mut chords, &mut self.out);
        self.sequencer.tick_notes(len);
        self.sync_zones();
        self.send_loops();
        self.sequencer.tidy(&mut self.out);
        self.song
            .advance(len, self.transport.transpose(), &mut self.out);
        // Pads stop with the style (R39).
        let runs = self.transport.running();
        if self.style_ran && !runs {
            self.pads.stop_all(0, &mut self.out);
        }
        self.style_ran = runs;
        self.pads.advance(
            len,
            self.transport.tempo(),
            (self.keyboard.chord(), self.transport.transpose()),
            &mut self.out,
        );
        self.out.finish();
        self.out.mix_plugins(
            self.rate,
            self.plugin_deadline_ratio,
            self.plugin_misses_to_drop,
        );
        self.mic_pass(len);
        self.effects
            .process(&self.out.buses, len, &mut self.left, &mut self.right);
        self.out.record_audio(
            self.left.get(..len).unwrap_or(&[]),
            self.right.get(..len).unwrap_or(&[]),
        );
        self.frames += len as u64;
    }

    /// Reads a pass of the microphone, one pass behind its input: it
    /// starts once half the queue is filled, trims what the queue never
    /// used over a window of its length (so the wait does not grow with
    /// clock drift), and gives silence (counted) when the input is late. The voice joins
    /// the buses while it is switched on; the meter moves either way.
    fn mic_pass(&mut self, len: usize) {
        self.mic_level = 0.0;
        let Some(mic) = &mut self.mic else {
            return;
        };
        let q = &mut mic.samples;
        let cap = q.buffer().capacity();
        let half = (cap / 2).max(len);
        let waiting = q.slots();
        if !self.mic_primed {
            if waiting < half {
                return;
            }
            self.mic_primed = true;
            self.mic_low = usize::MAX;
            self.mic_seen = 0;
        }
        self.mic_low = self.mic_low.min(waiting);
        self.mic_seen += len;
        if self.mic_seen >= cap {
            // What the queue held all window long only delays the voice.
            let margin = len.max(cap / 8);
            if self.mic_low > 2 * margin
                && let Ok(chunk) = q.read_chunk(self.mic_low - margin)
            {
                chunk.commit_all();
            }
            self.mic_low = usize::MAX;
            self.mic_seen = 0;
        }
        let buf = self.mic_buf.get_mut(..len).unwrap_or(&mut []);
        let got = q.slots().min(buf.len());
        if let Ok(chunk) = q.read_chunk(got) {
            let (a, b) = chunk.as_slices();
            for (d, s) in buf.iter_mut().zip(a.iter().chain(b)) {
                *d = *s;
            }
            chunk.commit_all();
        }
        if got < buf.len() {
            if let Some(rest) = buf.get_mut(got..) {
                rest.fill(0.0);
            }
            self.mic_underruns += 1;
            self.mic_primed = false;
        }
        self.mic_level = buf
            .get(..got)
            .unwrap_or(&[])
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        if self.mic_on {
            self.voice.process(buf, &mut self.out.buses);
        }
    }

    /// How many garbage places applying `cmd` needs (it lets go of that
    /// many things), and whether it must wait anyway.
    fn needs(&self, cmd: &RenderCommand) -> (usize, bool) {
        match cmd {
            RenderCommand::SetInstrument { .. }
            | RenderCommand::SetTouch(_)
            | RenderCommand::SetPlugin { .. } => (1, false),
            RenderCommand::LoadStyle(_) => {
                let (room, wait) = self.sequencer.load_needs(self.transport.running());
                (usize::from(room), wait)
            }
            // The style it replaces; never while a spare waits.
            RenderCommand::ReplaceStyle(_) => (1, self.sequencer.load_needs(false).1),
            RenderCommand::LoadSong { .. } => (self.song.load_room(), false),
            RenderCommand::SetSongSounds(_) => (self.song.sounds_room(), false),
            // The old phrase or, when it is the same, the new one.
            RenderCommand::SetPad { .. } => (1, false),
            // The tap it replaces, if any.
            RenderCommand::Record(_) => (1, false),
            RenderCommand::SetMicInput(_) => (1, false),
            RenderCommand::LoadChordLoop(..) => (0, self.looper.has_unsent()),
            RenderCommand::SetLoopBlank(_) => (1, self.looper.has_unsent()),
            _ => (0, false),
        }
    }

    fn ready(&self, cmd: &RenderCommand) -> bool {
        let (room, wait) = self.needs(cmd);
        !wait && self.out.garbage_room() >= room
    }

    /// Step 1: commands, at most `max_commands` per pass. A command that
    /// would let go of something while the garbage queue is full is held
    /// back; while it waits, only transport commands pass it (Panic never
    /// waits), and everything else keeps its order behind it.
    fn apply_commands(&mut self) {
        for _ in 0..self.max_commands {
            if let Some(cmd) = self.held.take() {
                if self.ready(&cmd) {
                    self.apply(cmd);
                    continue;
                }
                self.held = Some(cmd);
                if !matches!(self.commands.peek(), Ok(RenderCommand::Transport(_))) {
                    break;
                }
            }
            let Ok(next) = self.commands.peek() else {
                break;
            };
            let ready = self.ready(next);
            let Ok(cmd) = self.commands.pop() else {
                break;
            };
            if ready {
                self.apply(cmd);
            } else {
                self.held = Some(cmd);
            }
        }
        if self.held.is_some() || !self.commands.is_empty() {
            self.out.counters.commands_deferred += 1;
        }
    }

    fn apply(&mut self, cmd: RenderCommand) {
        match cmd {
            RenderCommand::SetInstrument {
                group,
                channel,
                instrument,
                adjust,
            } => self
                .out
                .set_instrument(usize::from(group), channel, instrument, &adjust),
            RenderCommand::Channel { group, msg } => self.out.emit(0, usize::from(group), msg),
            RenderCommand::SetEffects(e) => self.effects.set(&e),
            RenderCommand::SetInsert { part, settings } => {
                self.out
                    .synth
                    .set_insert(keyboard::channel(part), &settings);
            }
            RenderCommand::SetRotaryFast(fast) => self.out.synth.set_rotary_fast(fast),
            RenderCommand::SetPlugin { part, link } => {
                self.out.set_plugin(keyboard::channel(part), link);
            }
            RenderCommand::SetGroupVolume { group, gain } => {
                self.out.synth.set_group_gain(usize::from(group), gain);
            }
            RenderCommand::SetMixVolume {
                group,
                channel,
                value,
            } => self.out.set_mix(0, usize::from(group), channel, value),
            RenderCommand::LoadStyle(style) => {
                self.sequencer
                    .load(style, &mut self.transport, &self.arranger, &mut self.out);
            }
            RenderCommand::ReplaceStyle(style) => self.sequencer.replace(style, &mut self.out),
            RenderCommand::SetTouch(touch) => {
                let old = std::mem::replace(&mut self.touch, touch);
                self.out.discard(Garbage::Touch(old));
            }
            RenderCommand::SetArranger(a) => self.arranger = a,
            RenderCommand::ChordLoop(r) => {
                self.looper.request(r);
                self.sync_zones();
            }
            RenderCommand::LoadChordLoop(l, n) => {
                self.looper.load(l);
                self.loop_loads = n;
            }
            RenderCommand::SetLoopBlank(l) => {
                if let Some(old) = self.looper.set_blank(l) {
                    self.out.discard(Garbage::ChordLoop(old));
                }
            }
            RenderCommand::SetLoopConfig(c) => self.looper.set_config(c),
            RenderCommand::SuspendLoop(on) => {
                self.looper.suspend(on);
                self.sync_zones();
            }
            RenderCommand::Record(tap) => self.out.set_tap(tap),
            RenderCommand::SetEditorTap(part) => {
                // Keys still held on the old part end there.
                if let Some(old) = self.editor_part {
                    let ch = FIRST_CHANNEL + (old & 7);
                    for key in 0..128u8 {
                        if self.editor_keys.held(key) {
                            let off = MidiMessage::NoteOff { ch, key, vel: 0 };
                            self.out.emit(0, ACCOMPANIMENT, off);
                        }
                    }
                }
                if self.editor_part.is_some() && part.is_none() {
                    let at = match self.sequencer.tick() {
                        Some((Section::Main(_), tick, lap)) => Some((tick, lap)),
                        _ => None,
                    };
                    self.out.event(RenderEvent::EditorTapEnded(at));
                }
                self.editor_keys = HeldKeys::default();
                self.editor_part = part;
            }
            RenderCommand::SetMidiOut(routes) => self.out.set_routes(routes),
            RenderCommand::SetMicInput(m) => {
                self.mic_primed = false;
                self.voice.reset();
                if let Some(old) = std::mem::replace(&mut self.mic, m) {
                    self.out.discard(Garbage::Mic(old));
                }
            }
            RenderCommand::SetMicOn(on) => {
                if on && !self.mic_on {
                    self.voice.reset();
                }
                self.mic_on = on;
            }
            RenderCommand::SetVoice(v) => self.voice.set(&v),
            RenderCommand::LoadSong { song, sounds } => self.song.load(song, sounds, &mut self.out),
            RenderCommand::SetSongSounds(sounds) => self.song.set_sounds(sounds, &mut self.out),
            RenderCommand::SetPad {
                pad,
                phrase,
                looped,
                transpose,
            } => self.pads.set(pad, phrase, looped, transpose, &mut self.out),
            RenderCommand::Pad(r) => {
                let to_beat = if self.transport.running() {
                    self.sequencer.frames_to_beat(self.transport.tempo())
                } else {
                    None
                };
                self.pads.request(r, to_beat, &mut self.out);
            }
            RenderCommand::Song(r) => {
                if self.song.starts(r) && self.transport.running() {
                    // R34: the style stops at once for the song.
                    let fraction = self.sequencer.bar_fraction();
                    let action = self
                        .transport
                        .request(Request::StopNow, fraction, &self.arranger);
                    self.act(action);
                }
                self.song.request(r, &mut self.out);
            }
            RenderCommand::SetChord(c) => {
                if self.keyboard.set_chord(c) {
                    self.chord_news(None);
                }
            }
            RenderCommand::SetZones(z) => {
                // A part switched off stops its arpeggio (a latched one
                // would play on with no key to reach it).
                for part in KeyboardPart::ALL {
                    if self.keyboard.zones.enabled.contains(part) && !z.enabled.contains(part) {
                        self.keyboard.stop_arp(part, 0, &mut self.out);
                    }
                }
                self.keyboard.zones = z;
                self.sync_zones();
            }
            RenderCommand::SetOctave { part, octave } => self.keyboard.set_octave(part, octave),
            RenderCommand::SetOrgan { part, settings } => {
                let ch = keyboard::channel(part);
                self.out.synth.set_organ(ch, settings.as_ref());
                self.out.set_organ_channel(ch, settings.is_some());
            }
            RenderCommand::SetArp { part, settings } => {
                self.keyboard.set_arp(part, settings, 0, &mut self.out);
            }
            RenderCommand::Transport(r) => {
                let (silenced, accompaniment) =
                    (self.transport.silenced(), self.transport.accompaniment());
                let transpose = self.transport.transpose();
                let fraction = self.sequencer.bar_fraction();
                let was_running = self.transport.running();
                let action = self.transport.request(r, fraction, &self.arranger);
                self.act(action);
                if !was_running && self.transport.running() {
                    // The style and the song never play together.
                    self.song.pause(0, &mut self.out);
                }
                // A part muted or left out of the solos now stops
                // sounding (R26, R72).
                let muted = self.transport.silenced() & !silenced;
                self.sequencer.release_parts(muted, 0, &mut self.out);
                if accompaniment && !self.transport.accompaniment() {
                    // Accompaniment off: only the rhythm plays, and the
                    // other parts wait for the next chord (R2b).
                    self.sequencer.release_parts(!0b11, 0, &mut self.out);
                    if self.keyboard.clear_chord() {
                        self.out.event(RenderEvent::ChordChanged(None));
                    }
                }
                // The chord being followed moves with the transpose (R25).
                let delta = self.transport.transpose() - transpose;
                if delta != 0 && self.keyboard.shift_chord(delta) {
                    self.chord_news(None);
                }
                if r == Request::Panic {
                    self.panic();
                    self.song.panic(&mut self.out);
                }
                self.sync_zones();
            }
        }
    }

    /// R27: every note and sound off on every channel, the controllers and
    /// pedals reset, the held keys and the chord forgotten. Settings stay.
    fn panic(&mut self) {
        self.held_keys = HeldKeys::default();
        self.key_touch = KeyTouch::default();
        self.input_bend = 0;
        self.keyboard.release_all(0, &mut self.out);
        self.sequencer.release_parts(u8::MAX, 0, &mut self.out);
        self.pads.stop_all(0, &mut self.out);
        for group in 0..GROUPS {
            for ch in 0..fk_synth::CHANNELS as u8 {
                for cc in [RESET_CONTROLLERS, ALL_NOTES_OFF, ALL_SOUND_OFF] {
                    self.out
                        .emit(0, group, MidiMessage::ControlChange { ch, cc, value: 0 });
                }
            }
        }
        if self.keyboard.clear_chord() {
            self.out.event(RenderEvent::ChordChanged(None));
        }
    }

    /// The chord changed: the UI hears of it and the sounding
    /// accompaniment follows (R29, R31).
    fn chord_news(&mut self, late: Option<Late>) {
        let chord = self.keyboard.chord();
        self.out.event(RenderEvent::ChordChanged(chord));
        self.sequencer.chord_changed(chord, late, 0, &mut self.out);
    }

    /// The hand changed the chord: a note that attacked a moment before its
    /// first key is corrected (R83).
    fn hand_changed_chord(&mut self, n: &KeyNews) {
        let late = self.frames(self.arranger.late_chord_ms);
        self.chord_news((late > 0).then(|| Late {
            frames: late.saturating_add(n.read_after),
            landing: n.landing,
        }));
        self.record_chord(n.read_after);
    }

    fn frames(&self, ms: u16) -> u32 {
        (u64::from(ms) * u64::from(self.rate) / 1000) as u32
    }

    /// The full-keyboard window in frames (R9).
    fn window_frames(&self) -> u32 {
        self.frames(self.arranger.chord_window_ms)
    }

    /// Frames in a quarter note: at the song's tempo while it plays, else
    /// at the style's (the arpeggiators', Phase 7).
    fn quarter_frames(&self) -> f64 {
        let song = if self.song.playing() {
            self.song.tempo()
        } else {
            0
        };
        let tempo = if song > 0 {
            song
        } else {
            self.transport.tempo()
        };
        // BPM × 100, in the transport's range: a broken file's tempo must
        // not make the arpeggiators step thousands of times a pass.
        let tempo = tempo.clamp(
            fk_model::transport::TEMPO_MIN,
            fk_model::transport::TEMPO_MAX,
        );
        f64::from(self.rate) * 6000.0 / f64::from(tempo)
    }

    /// Frames between echo repeats at the style's tempo (R36).
    fn echo_frames(&self) -> u32 {
        fk_model::harmony::echo_frames(
            self.rate,
            self.transport.tempo(),
            self.arranger.harmony.echo_value,
        )
    }

    /// Advances the full-keyboard window by this pass (R9).
    fn chord_window(&mut self, len: usize) {
        let window_frames = self.window_frames();
        let echo_frames = self.echo_frames();
        let quarter_frames = self.quarter_frames();
        let mut ctx = Context {
            out: &mut self.out,
            touch: &self.touch,
            arranger: &self.arranger,
            transpose: self.transport.transpose(),
            window_frames,
            echo_frames,
            quarter_frames,
        };
        let n = self.keyboard.tick(len as u32, &mut ctx);
        if n.chord_changed {
            self.hand_changed_chord(&n);
        }
        if !self.song.playing() {
            self.transport_news(n);
        }
    }

    /// The zones follow the transport's accompaniment switch (R2); while
    /// the chord loop plays the left hand is free (R78).
    fn sync_zones(&mut self) {
        let looping = self.looper.is_playing();
        self.keyboard.chord_locked = looping;
        self.keyboard.zones.accompaniment = self.transport.accompaniment() && !looping;
    }

    /// Carries out what the transport decided now; the chord loop follows.
    fn act(&mut self, action: Action) {
        let fraction = self.sequencer.bar_fraction();
        self.sequencer.act(action, 0, &mut self.out);
        let chord = self.played_chord();
        match action {
            Action::Start(s) => self.looper.started(s, chord),
            Action::Stop => self.looper.stopped(),
            Action::Restart => {
                if let Some((s, ..)) = self.sequencer.tick() {
                    self.looper.restarted(s, fraction, chord);
                }
            }
            Action::None | Action::Enter { .. } => return,
        }
        self.sync_zones();
    }

    /// The chord sounding, before the transpose.
    fn played_chord(&mut self) -> Option<Chord> {
        let chords = Chords {
            looper: &mut self.looper,
            keyboard: &mut self.keyboard,
        };
        chords.sounding(self.transport.transpose())
    }

    /// The keys gave a chord, struck `ago` frames before: a recording keeps
    /// it (R76).
    fn record_chord(&mut self, ago: u32) {
        if let Some(c) = self.played_chord() {
            let (at, bar) = self.sequencer.loop_position();
            let ago = self.sequencer.loop_units(ago, self.transport.tempo());
            self.looper.struck(c, at, ago, bar);
        }
    }

    /// Sends away the loops replaced and the one just recorded, while
    /// there is room.
    fn send_loops(&mut self) {
        while self.out.garbage_room() > 0 {
            if let Some(l) = self.looper.take_gone() {
                self.out.discard(Garbage::ChordLoop(l));
            } else if let Some(l) = self.looper.take_recorded() {
                self.out.discard(Garbage::RecordedLoop(l, self.loop_loads));
            } else {
                break;
            }
        }
    }

    /// The chord loop for the screen.
    fn loop_view(&self) -> LoopView {
        let (at, bar_len) = self.sequencer.loop_position();
        let (recording, looping) = (self.looper.recording(), self.looper.looping());
        let on = [recording, looping].contains(&LoopLight::On);
        LoopView {
            recording,
            looping,
            bar: if on { self.looper.bar() + 1 } else { 0 },
            bars: self.looper.bars(),
            next: chord_code(
                self.looper
                    .next_chord(at, bar_len)
                    .map(|c| c.transposed(self.transport.transpose())),
            ),
        }
    }

    /// Step 2: live input, each event at the start of the pass.
    fn drain_input(&mut self) {
        // What is queued now, not what keeps arriving while this runs: a
        // flooding port cannot hold the pass past its deadline.
        for _ in 0..self.input.slots() {
            let Ok(e) = self.input.pop() else {
                break;
            };
            let window_frames = self.window_frames();
            let echo_frames = self.echo_frames();
            let quarter_frames = self.quarter_frames();
            let mut ctx = Context {
                out: &mut self.out,
                touch: &self.touch,
                arranger: &self.arranger,
                transpose: self.transport.transpose(),
                window_frames,
                echo_frames,
                quarter_frames,
            };
            self.held_keys.note(e.message);
            self.key_touch.note(e.message);
            if let MidiMessage::PitchBend { value, .. } = e.message {
                self.input_bend = value.clamp(-8192, 8191);
            }
            // A key the part does not hold (pressed before the
            // recording began) is released where it sounds.
            if let Some(part) = self.editor_part
                && let Some(msg) = editor_note(e.message, part)
                && (is_note_on(msg) || self.editor_keys.held(note_key(msg)))
            {
                self.editor_keys.note(msg);
                self.out.emit(0, ACCOMPANIMENT, msg);
                if let Some((Section::Main(_), tick, lap)) = self.sequencer.tick() {
                    self.out.event(RenderEvent::EditorNote { tick, lap, msg });
                }
                continue;
            }
            let n = self.keyboard.input(e.message, 0, &mut ctx);
            if n.chord_changed {
                self.hand_changed_chord(&n);
            }
            // While a song plays, keys never start the style (R34).
            if !self.song.playing() {
                self.transport_news(n);
            }
        }
    }

    /// What the keys mean for the transport (R15, R18).
    fn transport_news(&mut self, n: KeyNews) {
        let mut actions = [Action::None; 3];
        // While the loop plays, letting go stops nothing (R78).
        if n.chord_zone_released && !self.looper.is_playing() {
            actions[0] = self.transport.chord_zone_released();
        }
        if n.chord_zone_pressed {
            actions[1] = self.transport.chord_zone_pressed();
        }
        if n.key_pressed {
            actions[2] = self.transport.key_pressed();
        }
        for a in actions {
            self.act(a);
        }
    }

    fn publish(&mut self, started: Instant, frames: usize) {
        let t = &self.telemetry;
        let c = &self.out.counters;
        set::voices(t, self.out.synth.active_voices() as u32);
        set::blocks(t, self.blocks);
        set::events_dropped(t, c.events_dropped);
        set::sysex_ignored(t, c.sysex_ignored);
        set::foreign_channel_events(t, c.foreign_channel_events);
        set::commands_deferred(t, c.commands_deferred);
        set::garbage_waiting(t, self.out.garbage_waiting() as u32);
        set::retire_overflows(t, self.out.synth.retire_overflows());
        set::chord(t, chord_code(self.keyboard.chord()));
        set::tempo(t, self.transport.tempo());
        set::chord_loop(t, self.loop_view().bits());
        set::pads(t, self.pads.bits());
        set::record_dropped(t, c.record_dropped);
        set::midi_out_dropped(t, c.midi_out_dropped);
        set::mic_level(t, (self.mic_level.min(1.0) * 1000.0) as u32);
        set::mic_underruns(t, self.mic_underruns);
        set::transport(t, TransportView::of(&self.transport).bits());
        let (section, bar, beat) = self
            .sequencer
            .position()
            .map_or((u32::MAX, 0, 0), |(s, bar, beat)| {
                (u32::from(s.index()), bar, beat)
            });
        set::section(t, section);
        set::pending(
            t,
            self.transport
                .next()
                .map_or(u32::MAX, |s| u32::from(s.index())),
        );
        set::keys_low(t, self.held_keys.0[0]);
        set::keys_high(t, self.held_keys.0[1]);
        set::input_bend_raw(
            t,
            u32::try_from(i32::from(self.input_bend) + 8192).unwrap_or(8192),
        );
        for key in 0..128 {
            let (velocity, pressure) = self.key_touch.of(key);
            set::key_touch(t, key as u8, velocity, pressure);
        }
        set::bar(t, bar);
        set::beat(t, beat);
        set::song_state(t, self.song.state() as u32);
        let (tick, bar, beat) = self.song.position().unwrap_or((0, 0, 0));
        set::song_tick(t, tick);
        set::song_bar(t, bar);
        set::song_beat(t, beat);
        set::song_beats(t, u32::from(self.song.beats()));
        set::song_tempo(t, self.song.tempo());
        let out = &self.out;
        let shown =
            |group: usize, first: u8| (first..first + 8).map(move |c| out.shown_volume(group, c));
        set::style_volumes(
            t,
            crate::telemetry::pack(shown(ACCOMPANIMENT, FIRST_CHANNEL)),
        );
        set::song_volumes_low(t, crate::telemetry::pack(shown(crate::SONG, 0)));
        set::song_volumes_high(t, crate::telemetry::pack(shown(crate::SONG, 8)));
        let budget = frames as f64 / f64::from(self.rate);
        if budget > 0.0 {
            let load = started.elapsed().as_secs_f64() / budget * 1000.0;
            set::load_permille(t, load.min(f64::from(u32::MAX)) as u32);
        }
    }
}

impl AudioCallback for Render {
    fn process(&mut self, out: &mut [f32], frames: usize, channels: usize) {
        let started = Instant::now();
        let channels = channels.max(1);
        let frames = frames.min(out.len() / channels);
        let mut done = 0;
        while done < frames {
            let len = (frames - done).min(self.max_block);
            self.chunk(len);
            let dst = out
                .get_mut(done * channels..(done + len) * channels)
                .unwrap_or(&mut []);
            for (f, frame) in dst.chunks_mut(channels).enumerate() {
                let l = self.left.get(f).copied().unwrap_or(0.0);
                let r = self.right.get(f).copied().unwrap_or(0.0);
                match frame {
                    [mono] => *mono = 0.5 * (l + r),
                    [a, b, rest @ ..] => {
                        *a = l;
                        *b = r;
                        rest.fill(0.0);
                    }
                    [] => {}
                }
            }
            done += len;
        }
        self.blocks += 1;
        self.publish(started, frames);
    }
}

/// The chord as one number: root · 64 + type index + 1, or 0 for none.
fn chord_code(c: Option<Chord>) -> u32 {
    c.map_or(0, |c| u32::from(c.root.get()) * 64 + c.kind as u32 + 1)
}
