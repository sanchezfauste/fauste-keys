//! Phrase pads (Phase 5 design §5.4, R38, R39): four phrases played on the
//! keyboard group's channels 5–8 (4–7 counted from 0), moved to the held
//! chord. The phrases are read off the render; playing them here is
//! allocation-free.

use std::sync::Arc;

use fk_midi::{MidiMessage, Song, Timebase};
use fk_model::chord::Chord;
use fk_model::pads::pad_key;

use crate::KEYBOARD;
use crate::command::Garbage;
use crate::keyboard::with_channel;
use crate::output::Output;

/// How many pads there are.
pub const PADS: usize = 4;
/// The keyboard group channel of pad 0; pad n plays on this plus n.
pub const FIRST_CHANNEL: u8 = 4;
/// Marks a key with no sounding note.
const NONE: u8 = u8::MAX;
const SUSTAIN: u8 = 64;
const RESET_CONTROLLERS: u8 = 121;

/// A pad's phrase: one channel of a Standard MIDI File, made ready on the
/// loader.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    /// Ticks per quarter note.
    pub tpq: u16,
    /// Ticks per bar, from the file's first time signature.
    pub bar: u64,
    /// The phrase's length rounded up to whole bars, at least one.
    pub length: u64,
    /// The channel's events, on channel 0, in tick order: notes,
    /// controllers, pressure and pitch bend.
    pub events: Vec<(u64, MidiMessage)>,
    /// The bank (MSB · 128 + LSB) and program in force at the first note.
    pub bank: u16,
    pub program: u8,
    /// The phrase is on the drum channel (10): never moved (R38).
    pub drum: bool,
}

impl Phrase {
    /// The phrase of `song`: its first channel with notes. `None` without
    /// notes or with an SMPTE time base.
    pub fn from_song(song: &Song) -> Option<Phrase> {
        let Timebase::Quarter(tpq) = song.timebase else {
            return None;
        };
        let tpq = tpq.max(1);
        let ch = song.channels.iter().position(|c| c.has_notes)?;
        let info = song.channels.get(ch)?;
        let ch = u8::try_from(ch).ok()?;
        let (num, den) = song
            .meters
            .first()
            .map_or((4, 4), |m| (m.num.max(1), m.den.max(1)));
        let bar = (u64::from(tpq) * 4 * u64::from(num) / u64::from(den)).max(1);
        let events = song
            .events
            .iter()
            .filter(|e| e.msg.channel() == ch)
            .filter(|e| {
                matches!(
                    e.msg,
                    MidiMessage::NoteOn { .. }
                        | MidiMessage::NoteOff { .. }
                        | MidiMessage::ControlChange { .. }
                        | MidiMessage::PolyPressure { .. }
                        | MidiMessage::ChannelPressure { .. }
                        | MidiMessage::PitchBend { .. }
                )
            })
            .map(|e| (e.tick, with_channel(e.msg, 0)))
            .collect();
        Some(Phrase {
            tpq,
            bar,
            length: song.length.max(1).div_ceil(bar).saturating_mul(bar),
            events,
            bank: info.bank,
            program: info.program,
            drum: ch == 9,
        })
    }
}

/// What a pad was asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadRequest {
    /// Starts a stopped pad (on the next beat while the style runs), stops
    /// a playing one at the end of its bar, cancels a waiting one (R39).
    Press(u8),
    /// Stops every pad at once.
    StopAll,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Off,
    /// Starts this many frames into the next pass.
    Waiting(u32),
    Playing,
    /// Playing until this tick.
    Stopping(f64),
}

struct Pad {
    phrase: Option<Arc<Phrase>>,
    looped: bool,
    transpose: bool,
    state: State,
    /// Ticks from the phrase's start.
    pos: f64,
    /// The next event to play.
    next: usize,
    /// The key each phrase key sounds, so its note-off finds it.
    sounding: [u8; 128],
}

impl Pad {
    fn new() -> Pad {
        Pad {
            phrase: None,
            looped: false,
            transpose: true,
            state: State::Off,
            pos: 0.0,
            next: 0,
            sounding: [NONE; 128],
        }
    }

    /// Ends the pad's notes, lifts its pedal and resets its controllers,
    /// so a stop or a new start never leaves the channel held or bent.
    fn release(&mut self, ch: u8, frame: usize, out: &mut Output) {
        for slot in self.sounding.iter_mut().filter(|s| **s != NONE) {
            let key = std::mem::replace(slot, NONE);
            out.emit(frame, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
        }
        for cc in [SUSTAIN, RESET_CONTROLLERS] {
            out.emit(
                frame,
                KEYBOARD,
                MidiMessage::ControlChange { ch, cc, value: 0 },
            );
        }
    }

    /// Plays `msg`. A note follows the chord (which carries the
    /// transpose), or else the transpose alone; drums never move.
    fn play(
        &mut self,
        msg: MidiMessage,
        ch: u8,
        (chord, transpose): (Option<Chord>, i8),
        frame: usize,
        out: &mut Output,
    ) {
        let drum = self.phrase.as_deref().is_some_and(|p| p.drum);
        match msg {
            MidiMessage::NoteOn { key, vel, .. } if vel > 0 => {
                let played = match chord {
                    _ if drum => key,
                    Some(c) if self.transpose => pad_key(key, Some(c)),
                    _ => (i16::from(key) + i16::from(transpose)).clamp(0, 127) as u8,
                };
                let Some(slot) = self.sounding.get_mut(usize::from(key)) else {
                    return;
                };
                if *slot != NONE {
                    let old = *slot;
                    out.emit(
                        frame,
                        KEYBOARD,
                        MidiMessage::NoteOff {
                            ch,
                            key: old,
                            vel: 0,
                        },
                    );
                }
                *slot = played;
                out.emit(
                    frame,
                    KEYBOARD,
                    MidiMessage::NoteOn {
                        ch,
                        key: played,
                        vel,
                    },
                );
            }
            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                if let Some(slot) = self.sounding.get_mut(usize::from(key))
                    && *slot != NONE
                {
                    let key = std::mem::replace(slot, NONE);
                    out.emit(frame, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
                }
            }
            other => out.emit(frame, KEYBOARD, with_channel(other, ch)),
        }
    }
}

/// The four pads.
pub(crate) struct Pads {
    pads: [Pad; PADS],
    rate: f64,
}

fn channel(n: usize) -> u8 {
    FIRST_CHANNEL + n as u8
}

impl Pads {
    pub fn new(rate: u32) -> Pads {
        Pads {
            pads: [Pad::new(), Pad::new(), Pad::new(), Pad::new()],
            rate: f64::from(rate.max(1)),
        }
    }

    /// Gives pad `n` its phrase and settings; a new phrase stops it.
    pub fn set(
        &mut self,
        n: u8,
        phrase: Option<Arc<Phrase>>,
        looped: bool,
        transpose: bool,
        out: &mut Output,
    ) {
        let ch = channel(usize::from(n));
        let Some(p) = self.pads.get_mut(usize::from(n)) else {
            if let Some(phrase) = phrase {
                out.discard(Garbage::Phrase(phrase));
            }
            return;
        };
        p.looped = looped;
        p.transpose = transpose;
        let same = match (&p.phrase, &phrase) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            if let Some(phrase) = phrase {
                out.discard(Garbage::Phrase(phrase));
            }
            return;
        }
        p.release(ch, 0, out);
        p.state = State::Off;
        if let Some(old) = std::mem::replace(&mut p.phrase, phrase) {
            out.discard(Garbage::Phrase(old));
        }
    }

    /// Carries out `r`; `to_beat` is the frames to the style's next beat
    /// when it runs (R39).
    pub fn request(&mut self, r: PadRequest, to_beat: Option<u32>, out: &mut Output) {
        match r {
            PadRequest::StopAll => self.stop_all(0, out),
            PadRequest::Press(n) => {
                let Some(p) = self.pads.get_mut(usize::from(n)) else {
                    return;
                };
                let Some(bar) = p.phrase.as_deref().map(|ph| ph.bar as f64) else {
                    return;
                };
                p.state = match p.state {
                    State::Off => {
                        p.pos = 0.0;
                        p.next = 0;
                        State::Waiting(to_beat.unwrap_or(0))
                    }
                    State::Waiting(_) => State::Off,
                    State::Playing => State::Stopping(((p.pos / bar).floor() + 1.0) * bar),
                    s @ State::Stopping(_) => s,
                };
            }
        }
    }

    /// Stops every pad at once (Panic, the style stopping).
    pub fn stop_all(&mut self, frame: usize, out: &mut Output) {
        for (n, p) in self.pads.iter_mut().enumerate() {
            p.release(channel(n), frame, out);
            p.state = State::Off;
        }
    }

    /// Bit n: pad n plays; bit 4 + n: it waits for its beat.
    pub fn bits(&self) -> u32 {
        self.pads
            .iter()
            .enumerate()
            .fold(0, |bits, (n, p)| match p.state {
                State::Off => bits,
                State::Waiting(_) => bits | 1 << (4 + n),
                State::Playing | State::Stopping(_) => bits | 1 << n,
            })
    }

    /// Plays this pass of `len` frames at `tempo` (BPM × 100) over `chord`
    /// and the transport's transpose.
    pub fn advance(
        &mut self,
        len: usize,
        tempo: u32,
        (chord, transpose): (Option<Chord>, i8),
        out: &mut Output,
    ) {
        let rate = self.rate;
        for (n, p) in self.pads.iter_mut().enumerate() {
            let ch = channel(n);
            let mut f = match p.state {
                State::Off => continue,
                State::Waiting(w) if w as usize >= len => {
                    p.state = State::Waiting(w - len as u32);
                    continue;
                }
                State::Waiting(w) => {
                    p.state = State::Playing;
                    f64::from(w)
                }
                State::Playing | State::Stopping(_) => 0.0,
            };
            let Some(phrase) = p.phrase.clone() else {
                p.state = State::Off;
                continue;
            };
            let tpf = (f64::from(tempo.max(100)) / 6000.0 * f64::from(phrase.tpq) / rate).max(1e-9);
            let length = phrase.length as f64;
            // A pass holds at most a few loops of a phrase a bar long.
            for _ in 0..8 {
                let end = p.pos + (len as f64 - f) * tpf;
                let limit = match p.state {
                    State::Stopping(at) => at.min(length),
                    _ => length,
                };
                let stop = end.min(limit);
                while let Some(&(tick, msg)) = phrase.events.get(p.next) {
                    let tick = tick as f64;
                    if tick >= stop {
                        break;
                    }
                    let frame = (f + (tick - p.pos).max(0.0) * tpf.recip()) as usize;
                    let frame = frame.min(len.saturating_sub(1));
                    p.play(msg, ch, (chord, transpose), frame, out);
                    p.next += 1;
                }
                if end < limit {
                    p.pos = end;
                    break;
                }
                f += (limit - p.pos) / tpf;
                let frame = (f as usize).min(len.saturating_sub(1));
                p.release(ch, frame, out);
                if matches!(p.state, State::Stopping(_)) || !p.looped {
                    p.state = State::Off;
                    break;
                }
                p.pos = 0.0;
                p.next = 0;
            }
        }
    }
}
