//! The song sequencer (Phase 3 design §3.1): plays a [`Song`] on the song
//! channel group at the file's tempo map scaled by the tempo ratio, with
//! transpose, mute and solo, pause, stop and bar seek. Program changes take
//! the instrument the conductor resolved for them, at their tick.
//! Allocation-free after construction.

use std::sync::Arc;

use fk_midi::{Chase, MidiMessage, Song, Timebase};
use fk_synth::Instrument;

use crate::SONG;
use crate::command::{Garbage, SoundAdjust};
use crate::output::Output;

/// The tempo ratio's range, percent.
pub const SONG_RATIO_MIN: u16 = 25;
pub const SONG_RATIO_MAX: u16 = 400;

const CHANNELS: usize = 16;
const PERCUSSION_CHANNEL: u8 = 9;
const RESET_CONTROLLERS: u8 = 121;
const ALL_NOTES_OFF: u8 = 123;
const PEDALS: [u8; 3] = [64, 66, 67];

/// The sound the conductor resolved for one (channel kind, bank, program).
#[derive(Clone, Debug)]
pub struct SongSound {
    /// Resolved for the percussion channel (channel 10).
    pub percussion_channel: bool,
    pub bank: u16,
    pub program: u8,
    /// A drum kit: its notes are never transposed.
    pub drum: bool,
    pub instrument: Option<Arc<Instrument>>,
    pub adjust: SoundAdjust,
}

/// Every sound a song asks for.
#[derive(Clone, Debug, Default)]
pub struct SongSounds {
    pub sounds: Vec<SongSound>,
}

impl SongSounds {
    /// The sound for a program change on channel `ch` (from 0).
    pub fn find(&self, ch: u8, bank: u16, program: u8) -> Option<&SongSound> {
        let perc = ch == PERCUSSION_CHANNEL;
        self.sounds
            .iter()
            .find(|s| s.percussion_channel == perc && s.bank == bank && s.program == program)
    }
}

/// What the song player is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum SongState {
    /// No song loaded.
    #[default]
    None = 0,
    /// At its start.
    Stopped = 1,
    Playing = 2,
    /// At a position.
    Paused = 3,
}

impl SongState {
    pub fn from_u32(v: u32) -> SongState {
        match v {
            1 => SongState::Stopped,
            2 => SongState::Playing,
            3 => SongState::Paused,
            _ => SongState::None,
        }
    }
}

/// The song transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongRequest {
    /// Play from the position, or pause.
    PlayPause,
    /// Stop and go back to the start.
    Stop,
    /// To bar `n` (from 1).
    Seek(u32),
    BarBack,
    BarForward,
    /// Percent, 25–400.
    SetTempoRatio(u16),
    SetMute(u8, bool),
    SetSolo(u8, bool),
}

/// A sounding note: the key the song wrote and the key that plays.
#[derive(Clone, Copy, Debug, Default)]
struct Note {
    source: u8,
    played: u8,
}

pub(crate) struct SongSequencer {
    song: Option<Arc<Song>>,
    sounds: Option<Arc<SongSounds>>,
    state: SongState,
    /// Ticks from the start.
    pos: f64,
    /// The next event to play.
    next: usize,
    ratio: u16,
    mutes: u16,
    solos: u16,
    /// Per channel: bank select (MSB, LSB), the program, and whether its
    /// sound is a drum kit.
    banks: [(u8, u8); CHANNELS],
    programs: [u8; CHANNELS],
    drums: [bool; CHANNELS],
    /// Channels whose new sound waits for room in the garbage queue (the
    /// sound it replaces leaves through it), bit n = channel n.
    pending: u16,
    chase: Chase,
    notes: Vec<Note>,
    lens: [usize; CHANNELS],
    per_channel: usize,
    rate: f64,
}

impl SongSequencer {
    pub fn new(rate: u32, per_channel: usize) -> SongSequencer {
        let per_channel = per_channel.max(1);
        SongSequencer {
            song: None,
            sounds: None,
            state: SongState::None,
            pos: 0.0,
            next: 0,
            ratio: 100,
            mutes: 0,
            solos: 0,
            banks: [(0, 0); CHANNELS],
            programs: [0; CHANNELS],
            drums: [false; CHANNELS],
            pending: 0,
            chase: Chase::default(),
            notes: vec![Note::default(); per_channel * CHANNELS],
            lens: [0; CHANNELS],
            per_channel,
            rate: f64::from(rate.max(1)),
        }
    }

    pub fn state(&self) -> SongState {
        self.state
    }

    pub fn playing(&self) -> bool {
        self.state == SongState::Playing
    }

    /// Garbage places a load needs (the song and its sounds it replaces).
    pub fn load_room(&self) -> usize {
        usize::from(self.song.is_some()) + usize::from(self.sounds.is_some())
    }

    /// Garbage places a new sound table needs.
    pub fn sounds_room(&self) -> usize {
        usize::from(self.sounds.is_some())
    }

    /// A new song, stopped at its start (rule 10). The caller checked
    /// [`Self::load_room`].
    pub fn load(&mut self, song: Arc<Song>, sounds: Arc<SongSounds>, out: &mut Output) {
        self.release_all(0, out);
        if let Some(old) = self.song.replace(song) {
            out.discard(Garbage::Song(old));
        }
        if let Some(old) = self.sounds.replace(sounds) {
            out.discard(Garbage::SongSounds(old));
        }
        self.ratio = 100;
        self.mutes = 0;
        self.solos = 0;
        self.rewind(0, out);
    }

    /// A new sound table (the sources or the sound map changed); each
    /// channel takes its sound again. The caller checked
    /// [`Self::sounds_room`].
    pub fn set_sounds(&mut self, sounds: Arc<SongSounds>, out: &mut Output) {
        if let Some(old) = self.sounds.replace(sounds) {
            out.discard(Garbage::SongSounds(old));
        }
        if self.song.is_some() {
            for ch in 0..CHANNELS as u8 {
                self.install(ch, out);
            }
        }
    }

    /// Back to the start, stopped: controllers reset, each channel on the
    /// sound of its first note.
    fn rewind(&mut self, frame: usize, out: &mut Output) {
        let Some(song) = self.song.clone() else {
            return;
        };
        self.state = SongState::Stopped;
        self.pos = 0.0;
        self.next = 0;
        self.chase.clear();
        drop(song);
        self.reset_channels(frame, out);
    }

    /// Every channel's controllers reset and its sound back to the one of
    /// its first note (what the song starts from).
    fn reset_channels(&mut self, frame: usize, out: &mut Output) {
        let Some(song) = self.song.clone() else {
            return;
        };
        for (ch, info) in (0u8..).zip(song.channels.iter()) {
            for cc in [RESET_CONTROLLERS, ALL_NOTES_OFF] {
                out.emit(frame, SONG, MidiMessage::ControlChange { ch, cc, value: 0 });
            }
            let i = usize::from(ch);
            if let Some(b) = self.banks.get_mut(i) {
                *b = ((info.bank >> 7) as u8, (info.bank & 0x7F) as u8);
            }
            if let Some(p) = self.programs.get_mut(i) {
                *p = info.program;
            }
            self.install(ch, out);
        }
        // `song` is a second reference, dropped here without freeing.
        drop(song);
    }

    /// Gives channel `ch` the sound of its bank and program.
    fn install(&mut self, ch: u8, out: &mut Output) {
        let i = usize::from(ch);
        let (Some(&(msb, lsb)), Some(&program)) = (self.banks.get(i), self.programs.get(i)) else {
            return;
        };
        let bank = u16::from(msb & 0x7F) * 128 + u16::from(lsb & 0x7F);
        let Some(sound) = self
            .sounds
            .as_deref()
            .and_then(|s| s.find(ch, bank, program))
        else {
            return;
        };
        if let Some(d) = self.drums.get_mut(i) {
            *d = sound.drum;
        }
        let bit = 1u16 << (ch & 15);
        if out.garbage_room() == 0 {
            // Never dropped here: the swap waits for the conductor to
            // empty the queue.
            self.pending |= bit;
            return;
        }
        self.pending &= !bit;
        out.set_instrument(SONG, ch, sound.instrument.clone(), &sound.adjust);
    }

    /// Installs the sounds that waited for garbage room, while there is
    /// room.
    fn flush_pending(&mut self, out: &mut Output) {
        for ch in 0..CHANNELS as u8 {
            if self.pending == 0 || out.garbage_room() == 0 {
                return;
            }
            if self.pending & (1 << ch) != 0 {
                self.install(ch, out);
            }
        }
    }

    /// Carries out a request. `true` when the song starts playing (the
    /// caller stops the style first, R34).
    pub fn starts(&self, r: SongRequest) -> bool {
        r == SongRequest::PlayPause && matches!(self.state, SongState::Stopped | SongState::Paused)
    }

    pub fn request(&mut self, r: SongRequest, out: &mut Output) {
        if self.song.is_none() {
            return;
        }
        match r {
            SongRequest::PlayPause => match self.state {
                SongState::Playing => self.pause(0, out),
                SongState::Stopped | SongState::Paused => {
                    self.replay(0, out);
                    self.state = SongState::Playing;
                }
                SongState::None => {}
            },
            SongRequest::Stop => {
                self.silence(0, out);
                self.rewind(0, out);
            }
            SongRequest::Seek(bar) => self.seek(bar, out),
            SongRequest::BarBack => {
                let bar = self.bar();
                self.seek(bar.saturating_sub(1).max(1), out);
            }
            SongRequest::BarForward => {
                let bar = self.bar();
                let bars = self.song.as_deref().map_or(1, Song::bars);
                if bar < bars {
                    self.seek(bar + 1, out);
                }
            }
            SongRequest::SetTempoRatio(r) => {
                self.ratio = r.clamp(SONG_RATIO_MIN, SONG_RATIO_MAX);
            }
            SongRequest::SetMute(ch, on) => {
                set_bit(&mut self.mutes, ch, on);
                self.release_silent(out);
            }
            SongRequest::SetSolo(ch, on) => {
                set_bit(&mut self.solos, ch, on);
                self.release_silent(out);
            }
        }
    }

    /// The bar (from 1) of the position.
    fn bar(&self) -> u32 {
        self.song
            .as_deref()
            .map_or(1, |s| s.position(self.pos as u64).0)
    }

    /// Pauses at the position: sounding notes and pedals released.
    pub fn pause(&mut self, frame: usize, out: &mut Output) {
        if self.state == SongState::Playing {
            self.silence(frame, out);
            self.state = SongState::Paused;
        }
    }

    /// Panic: stopped at the start, the sounding notes forgotten (the
    /// render has silenced every channel).
    pub fn panic(&mut self, out: &mut Output) {
        if self.song.is_none() {
            return;
        }
        self.lens = [0; CHANNELS];
        self.rewind(0, out);
    }

    fn seek(&mut self, bar: u32, out: &mut Output) {
        let Some(song) = self.song.clone() else {
            return;
        };
        let bar = bar.clamp(1, song.bars());
        let target = song.bar_start(bar - 1);
        self.silence(0, out);
        // The controllers in force at the target: from the checkpoint
        // before it, at most `CHASE_STRIDE` events.
        let next = song.events.partition_point(|e| e.tick < target);
        let (from, checkpoint) = song.chase_before(next);
        self.chase.clone_from(checkpoint);
        for e in song.events.get(from..next).unwrap_or(&[]) {
            self.chase.apply(&e.msg);
        }
        self.next = next;
        self.pos = target as f64;
        drop(song);
        // What a later part of the song set must not stay: start from the
        // song's own start, then replay what the target has in force.
        self.reset_channels(0, out);
        if self.state == SongState::Playing {
            self.replay(0, out);
        } else {
            self.state = SongState::Paused;
        }
    }

    /// Restores every channel's controllers, bank and program from the
    /// chase state.
    fn replay(&mut self, frame: usize, out: &mut Output) {
        for ch in 0..CHANNELS as u8 {
            let chase = &self.chase;
            let banks = &mut self.banks;
            let programs = &mut self.programs;
            let mut installs = false;
            chase.replay(ch, &mut |m| match m {
                MidiMessage::ProgramChange { program, .. } => {
                    if let Some(p) = programs.get_mut(usize::from(ch)) {
                        *p = program;
                    }
                    installs = true;
                }
                MidiMessage::ControlChange { cc, value, .. } => {
                    if let Some(b) = banks.get_mut(usize::from(ch)) {
                        match cc {
                            0 => b.0 = value,
                            32 => b.1 = value,
                            _ => {}
                        }
                    }
                    out.emit(frame, SONG, m);
                }
                other => out.emit(frame, SONG, other),
            });
            if installs {
                self.install(ch, out);
            }
        }
    }

    /// Releases the sounding notes and lifts the pedals.
    fn silence(&mut self, frame: usize, out: &mut Output) {
        self.release_all(frame, out);
        for ch in 0..CHANNELS as u8 {
            for cc in PEDALS {
                out.emit(frame, SONG, MidiMessage::ControlChange { ch, cc, value: 0 });
            }
        }
    }

    fn sounds(&self, ch: u8) -> bool {
        let bit = 1u16 << (ch & 15);
        self.mutes & bit == 0 && (self.solos == 0 || self.solos & bit != 0)
    }

    fn release_silent(&mut self, out: &mut Output) {
        for ch in 0..CHANNELS as u8 {
            if !self.sounds(ch) {
                self.release(ch, 0, out);
                // Notes the damper holds would keep ringing.
                for cc in PEDALS {
                    out.emit(0, SONG, MidiMessage::ControlChange { ch, cc, value: 0 });
                }
            }
        }
    }

    fn release_all(&mut self, frame: usize, out: &mut Output) {
        for ch in 0..CHANNELS as u8 {
            self.release(ch, frame, out);
        }
    }

    fn release(&mut self, ch: u8, frame: usize, out: &mut Output) {
        let i = usize::from(ch);
        let start = i * self.per_channel;
        let len = self.lens.get(i).copied().unwrap_or(0);
        for n in self.notes.get(start..start + len).unwrap_or(&[]) {
            out.emit(
                frame,
                SONG,
                MidiMessage::NoteOff {
                    ch,
                    key: n.played,
                    vel: 0,
                },
            );
        }
        if let Some(l) = self.lens.get_mut(i) {
            *l = 0;
        }
    }

    fn note_on(&mut self, ch: u8, key: u8, vel: u8, transpose: i8, frame: usize, out: &mut Output) {
        let i = usize::from(ch);
        if !self.sounds(ch) {
            return;
        }
        let drum = self.drums.get(i).copied().unwrap_or(false);
        let played = if drum {
            key
        } else {
            (i16::from(key) + i16::from(transpose)).clamp(0, 127) as u8
        };
        let start = i * self.per_channel;
        let per = self.per_channel;
        let (Some(slice), Some(len)) =
            (self.notes.get_mut(start..start + per), self.lens.get_mut(i))
        else {
            return;
        };
        if *len == per {
            if let Some(oldest) = slice.first().copied() {
                out.emit(
                    frame,
                    SONG,
                    MidiMessage::NoteOff {
                        ch,
                        key: oldest.played,
                        vel: 0,
                    },
                );
            }
            slice.copy_within(1.., 0);
            *len -= 1;
        }
        if let Some(n) = slice.get_mut(*len) {
            *n = Note {
                source: key,
                played,
            };
            *len += 1;
        }
        out.emit(
            frame,
            SONG,
            MidiMessage::NoteOn {
                ch,
                key: played,
                vel,
            },
        );
    }

    fn note_off(&mut self, ch: u8, key: u8, frame: usize, out: &mut Output) {
        let i = usize::from(ch);
        let start = i * self.per_channel;
        let per = self.per_channel;
        let (Some(slice), Some(len)) =
            (self.notes.get_mut(start..start + per), self.lens.get_mut(i))
        else {
            return;
        };
        let used = slice.get_mut(..*len).unwrap_or(&mut []);
        let Some(at) = used.iter().position(|n| n.source == key) else {
            return;
        };
        let played = used.get(at).map_or(key, |n| n.played);
        used.copy_within(at + 1.., at);
        *len -= 1;
        out.emit(
            frame,
            SONG,
            MidiMessage::NoteOff {
                ch,
                key: played,
                vel: 0,
            },
        );
    }

    fn play(&mut self, msg: MidiMessage, transpose: i8, frame: usize, out: &mut Output) {
        match msg {
            MidiMessage::NoteOn { ch, key, vel } if vel > 0 => {
                self.note_on(ch, key, vel, transpose, frame, out);
            }
            MidiMessage::NoteOn { ch, key, .. } | MidiMessage::NoteOff { ch, key, .. } => {
                self.note_off(ch, key, frame, out);
            }
            MidiMessage::ProgramChange { ch, program } => {
                self.chase.apply(&msg);
                if let Some(p) = self.programs.get_mut(usize::from(ch)) {
                    *p = program;
                }
                self.install(ch, out);
            }
            MidiMessage::ControlChange { ch, cc, value } => {
                self.chase.apply(&msg);
                if let Some(b) = self.banks.get_mut(usize::from(ch)) {
                    match cc {
                        0 => b.0 = value,
                        32 => b.1 = value,
                        _ => {}
                    }
                }
                out.emit(frame, SONG, msg);
            }
            other => {
                self.chase.apply(&other);
                out.emit(frame, SONG, other);
            }
        }
    }

    /// Ticks per frame at the tempo in force at `pos`, and the tick of the
    /// next tempo change.
    fn speed(&self, song: &Song) -> (f64, Option<u64>) {
        let ratio = f64::from(self.ratio) / 100.0;
        match song.timebase {
            Timebase::Quarter(tpq) => {
                let i = song
                    .tempos
                    .partition_point(|t| (t.tick as f64) <= self.pos)
                    .max(1);
                let us = song
                    .tempos
                    .get(i - 1)
                    .map_or(500_000, |t| t.us_per_quarter.max(1));
                let tpf = f64::from(tpq) * 1e6 / f64::from(us) / self.rate * ratio;
                (tpf, song.tempos.get(i).map(|t| t.tick))
            }
            Timebase::Seconds(tps) => (f64::from(tps) / self.rate * ratio, None),
        }
    }

    /// BPM × 100 at the position, the ratio applied; 0 without a song or
    /// under an SMPTE time base.
    pub fn tempo(&self) -> u32 {
        let Some(song) = self.song.as_deref() else {
            return 0;
        };
        match song.timebase {
            Timebase::Quarter(_) => {
                let i = song
                    .tempos
                    .partition_point(|t| (t.tick as f64) <= self.pos)
                    .max(1);
                let us = song
                    .tempos
                    .get(i - 1)
                    .map_or(500_000, |t| t.us_per_quarter.max(1));
                (6_000_000_000.0 / f64::from(us) * f64::from(self.ratio) / 100.0) as u32
            }
            Timebase::Seconds(_) => 0,
        }
    }

    /// The beats in the bar at the position; 0 without a song.
    pub fn beats(&self) -> u8 {
        self.song
            .as_deref()
            .map_or(0, |s| s.beats_at(self.pos.max(0.0) as u64))
    }

    /// The position: tick, and bar and beat from 1.
    pub fn position(&self) -> Option<(u64, u32, u32)> {
        let song = self.song.as_deref()?;
        let tick = self.pos.max(0.0) as u64;
        let (bar, beat) = song.position(tick);
        Some((tick, bar, beat))
    }

    /// Plays `len` frames.
    pub fn advance(&mut self, len: usize, transpose: i8, out: &mut Output) {
        self.flush_pending(out);
        if self.state != SongState::Playing {
            return;
        }
        let Some(song) = self.song.clone() else {
            return;
        };
        let mut f = 0;
        while f < len {
            let (tpf, change) = self.speed(&song);
            if tpf <= 0.0 || !tpf.is_finite() {
                break;
            }
            let left = len - f;
            let end = self.pos + left as f64 * tpf;
            let (until, frames) = match change {
                Some(c) if (c as f64) < end => {
                    let n = ((c as f64 - self.pos) / tpf).ceil().max(1.0);
                    (c as f64, n as usize)
                }
                _ => (end, left),
            };
            while let Some(e) = song.events.get(self.next) {
                let tick = e.tick as f64;
                if tick >= until {
                    break;
                }
                let at = f + ((tick - self.pos) / tpf).ceil().max(0.0) as usize;
                self.play(e.msg, transpose, at.min(len.saturating_sub(1)), out);
                self.next += 1;
            }
            self.pos = if until < end {
                until.max(self.pos + frames as f64 * tpf)
            } else {
                end
            };
            f += frames.min(left);
            if self.next >= song.events.len() && self.pos >= song.length as f64 {
                let at = f.min(len.saturating_sub(1));
                self.silence(at, out);
                self.rewind(at, out);
                break;
            }
        }
        drop(song);
    }
}

fn set_bit(bits: &mut u16, ch: u8, on: bool) {
    let bit = 1u16 << (ch & 15);
    if on {
        *bits |= bit;
    } else {
        *bits &= !bit;
    }
}
