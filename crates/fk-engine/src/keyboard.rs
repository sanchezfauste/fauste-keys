//! Live input (spec §3.2, §3.3): touch, zones and parts, octave and
//! transpose, pedals, and chord recognition. Allocation-free.

use fk_midi::MidiMessage;
use fk_model::chord::Chord;
use fk_model::config::{ArrangerConfig, ChordMode};
use fk_model::note::KeySet;
use fk_model::recognize::{ChordWindow, Recognition, recognize, recognize_full};
use fk_model::touch::VelocityCurve;
use fk_model::zones::{KeyboardPart, KeyboardRouter, ZoneSettings};

use crate::KEYBOARD;
use crate::output::Output;

/// Marks a key with no sounding note.
const NONE: u8 = u8::MAX;
/// Damper, sostenuto and soft pedal (R4).
const PEDALS: [u8; 3] = [64, 66, 67];

/// The keyboard group's channel for a part.
pub(crate) fn channel(part: KeyboardPart) -> u8 {
    match part {
        KeyboardPart::Right1 => 0,
        KeyboardPart::Right2 => 1,
        KeyboardPart::Right3 => 2,
        KeyboardPart::Left => 3,
    }
}

fn part_index(part: KeyboardPart) -> usize {
    usize::from(channel(part))
}

/// What an input message meant for the transport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct KeyNews {
    /// A key went down.
    pub key_pressed: bool,
    /// The chord zone went from empty to held.
    pub chord_zone_pressed: bool,
    /// The chord zone went from held to empty.
    pub chord_zone_released: bool,
    /// The chord changed.
    pub chord_changed: bool,
}

pub(crate) struct Keyboard {
    router: KeyboardRouter,
    pub zones: ZoneSettings,
    /// Octave shift per part (R3), −2..=2.
    octave: [i8; 4],
    input_transpose: i8,
    /// The key each part sounds for each held (input-transposed) key, so
    /// the note-off finds it whatever changed in between (R3).
    sounding: [[u8; 128]; 4],
    chord: Option<Chord>,
    /// Full-keyboard mode: the keys are read when this ends (R9).
    window: ChordWindow,
    /// The chord zone went from empty to held in a pending window: the
    /// press is reported when the window ends (R9).
    zone_pending: bool,
}

impl Keyboard {
    pub fn new(arranger: &ArrangerConfig, input_transpose: i8) -> Keyboard {
        Keyboard {
            router: KeyboardRouter::default(),
            zones: ZoneSettings::new(arranger.split_point),
            octave: [0; 4],
            input_transpose,
            sounding: [[NONE; 128]; 4],
            chord: None,
            window: ChordWindow::default(),
            zone_pending: false,
        }
    }

    pub fn chord(&self) -> Option<Chord> {
        self.chord
    }

    pub fn set_octave(&mut self, part: KeyboardPart, octave: i8) {
        if let Some(o) = self.octave.get_mut(part_index(part)) {
            *o = octave.clamp(-2, 2);
        }
    }

    /// Sets the chord from outside the keys (a preview); whether it
    /// changed.
    pub fn set_chord(&mut self, c: Option<Chord>) -> bool {
        let changed = self.chord != c;
        self.chord = c;
        changed
    }

    /// Forgets the chord (accompaniment off, Panic); whether there was
    /// one.
    pub fn clear_chord(&mut self) -> bool {
        self.chord.take().is_some()
    }

    /// Moves the chord by `semitones`; whether there was one.
    pub fn shift_chord(&mut self, semitones: i8) -> bool {
        match self.chord.as_mut() {
            Some(c) => {
                *c = c.transposed(semitones);
                true
            }
            None => false,
        }
    }

    /// Plays one input message at `frame`; `transpose` is the transport's.
    pub fn input(&mut self, msg: MidiMessage, frame: usize, ctx: &mut Context<'_>) -> KeyNews {
        match msg {
            MidiMessage::NoteOn { key, vel, .. } if vel > 0 => {
                self.press(key, ctx.touch.apply(vel), frame, ctx)
            }
            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                self.release(key, frame, ctx)
            }
            MidiMessage::ControlChange { cc, value, .. } if PEDALS.contains(&cc) => {
                for part in KeyboardPart::ALL {
                    let ch = channel(part);
                    ctx.out.emit(
                        frame,
                        KEYBOARD,
                        MidiMessage::ControlChange { ch, cc, value },
                    );
                }
                KeyNews::default()
            }
            other => {
                ctx.out.emit(frame, KEYBOARD, with_channel(other, 0));
                KeyNews::default()
            }
        }
    }

    fn shifted(&self, key: u8) -> u8 {
        offset(key, self.input_transpose)
    }

    fn press(&mut self, key: u8, vel: u8, frame: usize, ctx: &mut Context<'_>) -> KeyNews {
        let key = self.shifted(key);
        let before = self.router.chord_keys();
        let full = ctx.arranger.chord_mode == ChordMode::FullKeyboard;
        let parts = self.router.note_on_mode(key, &self.zones, full);
        for part in parts.iter() {
            let ch = channel(part);
            let octave = self.octave.get(part_index(part)).copied().unwrap_or(0);
            let out = offset(key, ctx.transpose.saturating_add(octave.saturating_mul(12)));
            let Some(slot) = self
                .sounding
                .get_mut(part_index(part))
                .and_then(|s| s.get_mut(usize::from(key)))
            else {
                continue;
            };
            if *slot != NONE {
                let old = *slot;
                ctx.out.emit(
                    frame,
                    KEYBOARD,
                    MidiMessage::NoteOff {
                        ch,
                        key: old,
                        vel: 0,
                    },
                );
            }
            *slot = out;
            ctx.out
                .emit(frame, KEYBOARD, MidiMessage::NoteOn { ch, key: out, vel });
        }
        let mut news = self.chord_zone(before, Some(key), ctx);
        news.key_pressed = true;
        news
    }

    fn release(&mut self, key: u8, frame: usize, ctx: &mut Context<'_>) -> KeyNews {
        let key = self.shifted(key);
        let before = self.router.chord_keys();
        let parts = self.router.note_off(key);
        for part in parts.iter() {
            let ch = channel(part);
            let Some(slot) = self
                .sounding
                .get_mut(part_index(part))
                .and_then(|s| s.get_mut(usize::from(key)))
            else {
                continue;
            };
            if *slot != NONE {
                let out = std::mem::replace(slot, NONE);
                ctx.out.emit(
                    frame,
                    KEYBOARD,
                    MidiMessage::NoteOff {
                        ch,
                        key: out,
                        vel: 0,
                    },
                );
            }
        }
        self.chord_zone(before, None, ctx)
    }

    /// Chord recognition after the chord-zone keys changed (R6–R12).
    /// `pressed` is the key that went down, if one did.
    fn chord_zone(&mut self, before: KeySet, pressed: Option<u8>, ctx: &Context<'_>) -> KeyNews {
        let now = self.router.chord_keys();
        let mut news = KeyNews::default();
        if now == before {
            return news;
        }
        if now.is_empty() {
            let fresh = self.window.flush();
            if ctx.arranger.chord_mode == ChordMode::SingleFinger
                && let Some(fresh) = fresh
            {
                // A tap shorter than the window still plays its chord:
                // read the keys it struck (R8).
                news.chord_changed = self.read_chord(fresh, ctx);
                news.chord_zone_pressed = std::mem::take(&mut self.zone_pending);
            }
            if std::mem::take(&mut self.zone_pending) {
                // The press was never reported: neither is the release.
                return news;
            }
            news.chord_zone_released = true;
            if !ctx.arranger.left_hold && self.chord.take().is_some() {
                news.chord_changed = true;
            }
            return news;
        }
        news.chord_zone_pressed = before.is_empty();
        // Only a key going down changes the chord: lifting the fingers of a
        // chord one by one would otherwise walk through the chords the
        // remaining keys form, ending on the last key's major (R6, R11).
        if now.len() < before.len() {
            return news;
        }
        if ctx.arranger.chord_mode != ChordMode::Fingered {
            // The hand lands over a few milliseconds: read the keys once
            // it has, so a struck chord never passes through one-finger
            // shapes (R8, R9). The press waits too, so sync start begins
            // with the chord.
            if let Some(key) = pressed {
                self.window.key_down(key, ctx.window_frames);
            }
            self.zone_pending |= std::mem::take(&mut news.chord_zone_pressed);
            return news;
        }
        news.chord_changed = self.read_chord(now, ctx);
        news
    }

    /// Counts `frames` of time; reads the held keys when a full-keyboard
    /// window ends (R9).
    pub fn tick(&mut self, frames: u32, ctx: &Context<'_>) -> KeyNews {
        let mut news = KeyNews::default();
        if let Some(fresh) = self.window.advance(frames) {
            let keys = self.router.chord_keys();
            let (mode, inversion) = (ctx.arranger.chord_mode, ctx.arranger.bass_inversion);
            let read = match mode {
                ChordMode::FullKeyboard => recognize_full(keys, fresh, inversion),
                _ => recognize(keys, mode, inversion),
            };
            if let Recognition::Chord(c) = read {
                news.chord_changed = self.take_chord(c, ctx);
            }
            news.chord_zone_pressed = std::mem::take(&mut self.zone_pending);
        }
        news
    }

    /// Recognizes `keys`; `true` when the chord changed.
    fn read_chord(&mut self, keys: KeySet, ctx: &Context<'_>) -> bool {
        if let Recognition::Chord(c) =
            recognize(keys, ctx.arranger.chord_mode, ctx.arranger.bass_inversion)
        {
            return self.take_chord(c, ctx);
        }
        false
    }

    /// `c`, read from the keys, becomes the chord; `true` when it changed.
    fn take_chord(&mut self, c: Chord, ctx: &Context<'_>) -> bool {
        let c = c.transposed(ctx.transpose);
        if self.chord == Some(c) {
            return false;
        }
        self.chord = Some(c);
        true
    }
}

impl Keyboard {
    /// Releases every sounding note and forgets every held key and the
    /// chord (Panic, R27).
    pub fn release_all(&mut self, frame: usize, out: &mut Output) {
        for part in KeyboardPart::ALL {
            let ch = channel(part);
            if let Some(keys) = self.sounding.get_mut(part_index(part)) {
                for slot in keys.iter_mut().filter(|s| **s != NONE) {
                    let key = std::mem::replace(slot, NONE);
                    out.emit(frame, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
                }
            }
        }
        self.router.clear();
        self.window.cancel();
        self.zone_pending = false;
    }
}

/// What the keyboard reads from the rest of the render.
pub(crate) struct Context<'a> {
    pub out: &'a mut Output,
    pub touch: &'a VelocityCurve,
    pub arranger: &'a ArrangerConfig,
    /// The transport's transpose (R25).
    pub transpose: i8,
    /// The full-keyboard window, in frames (R9).
    pub window_frames: u32,
}

fn offset(key: u8, by: i8) -> u8 {
    (i16::from(key) + i16::from(by)).clamp(0, 127) as u8
}

/// `msg` moved to channel `ch`.
pub(crate) fn with_channel(msg: MidiMessage, ch: u8) -> MidiMessage {
    match msg {
        MidiMessage::NoteOff { key, vel, .. } => MidiMessage::NoteOff { ch, key, vel },
        MidiMessage::NoteOn { key, vel, .. } => MidiMessage::NoteOn { ch, key, vel },
        MidiMessage::PolyPressure { key, value, .. } => {
            MidiMessage::PolyPressure { ch, key, value }
        }
        MidiMessage::ControlChange { cc, value, .. } => {
            MidiMessage::ControlChange { ch, cc, value }
        }
        MidiMessage::ProgramChange { program, .. } => MidiMessage::ProgramChange { ch, program },
        MidiMessage::ChannelPressure { value, .. } => MidiMessage::ChannelPressure { ch, value },
        MidiMessage::PitchBend { value, .. } => MidiMessage::PitchBend { ch, value },
    }
}
