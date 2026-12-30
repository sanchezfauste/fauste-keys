//! Live input (spec §3.2, §3.3): touch, zones and parts, octave and
//! transpose, pedals, and chord recognition. Allocation-free.

use fk_midi::MidiMessage;
use fk_model::arpeggio::{Arp, ArpNote, ArpSettings};
use fk_model::chord::Chord;
use fk_model::config::{ArrangerConfig, ChordMode};
use fk_model::harmony::{HarmonyType, echo_velocity, harmony_notes, harmony_velocity};
use fk_model::note::KeySet;
use fk_model::recognize::{ChordWindow, Recognition, is_full_triad, recognize, recognize_full};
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
    /// Frames from the first key of that chord to its reading (R83).
    pub read_after: u32,
    /// The hand may still be landing: a note is not to attack again for
    /// each finger (R83).
    pub landing: bool,
}

pub(crate) struct Keyboard {
    router: KeyboardRouter,
    pub zones: ZoneSettings,
    /// The chord loop plays: the keys leave the chord alone (R78).
    pub chord_locked: bool,
    /// The chord loop changed the chord: [`Self::tick`] voices the harmony
    /// of the keys just pressed again.
    revoice_due: bool,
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
    /// The harmony keys each held Right 1 key sounds (R35, R37).
    harmony: [[u8; 3]; 128],
    /// The echo of each held Right 1 key (R36).
    echo: [Echo; 128],
    /// Each held Right 1 key's velocity and frames since its press: a key
    /// pressed within a chord window is voiced again when the chord the
    /// hands struck with it is read (R35).
    melody: [(u8, u32); 128],
    /// The right-hand parts' arpeggiators and their settings (R60).
    arps: [Arp; 3],
    arp_settings: [ArpSettings; 3],
    /// The held keys each right-hand part gave its arpeggiator, by the key
    /// they sound: their release goes to it too.
    via_arp: [u128; 3],
    /// Note-offs held back a pass: an arpeggiated note that starts and
    /// ends within one pass would otherwise end where it starts.
    deferred: Vec<(u8, u8)>,
}

/// The repeats a held key has left (R36).
#[derive(Clone, Copy, Default)]
struct Echo {
    left: u8,
    /// Frames until the next repeat, from the start of the pass.
    wait: u32,
    vel: u8,
}

impl Keyboard {
    pub fn new(arranger: &ArrangerConfig, input_transpose: i8, arp_notes: usize) -> Keyboard {
        let arp_notes = arp_notes.max(1);
        Keyboard {
            router: KeyboardRouter::default(),
            zones: ZoneSettings::new(arranger.split_point),
            chord_locked: false,
            revoice_due: false,
            octave: [0; 4],
            input_transpose,
            sounding: [[NONE; 128]; 4],
            chord: None,
            window: ChordWindow::default(),
            zone_pending: false,
            harmony: [[NONE; 3]; 128],
            echo: [Echo::default(); 128],
            melody: [(0, u32::MAX); 128],
            arps: std::array::from_fn(|_| Arp::new(arp_notes)),
            arp_settings: [ArpSettings::default(); 3],
            via_arp: [0; 3],
            deferred: Vec::with_capacity(3 * arp_notes),
        }
    }

    /// The arpeggiator settings of a right-hand part, if it has one on.
    fn arp_on(&self, part: KeyboardPart) -> bool {
        self.arp_settings
            .get(part_index(part))
            .is_some_and(|s| s.on)
    }

    /// A right-hand part's arpeggiator (R60). Switched off, its sounding
    /// notes end; latch switched off lets go of the keys no longer held.
    pub fn set_arp(&mut self, part: KeyboardPart, s: ArpSettings, frame: usize, out: &mut Output) {
        let i = part_index(part);
        let mut s = s;
        s.sanitize();
        let (Some(arp), Some(old)) = (self.arps.get_mut(i), self.arp_settings.get_mut(i)) else {
            return;
        };
        let was = *old;
        *old = s;
        if was.on && !s.on {
            self.stop_arp(part, frame, out);
        } else if was.latch && !s.latch {
            arp.unlatch(&s);
        }
    }

    /// Ends a part's arpeggio: what sounds, the note-offs waiting for the
    /// next pass (a key played now must not meet them) and the held keys.
    pub fn stop_arp(&mut self, part: KeyboardPart, frame: usize, out: &mut Output) {
        let ch = channel(part);
        let Some(arp) = self.arps.get_mut(part_index(part)) else {
            return;
        };
        arp.stop(&mut |n| {
            if let ArpNote::Off { key } = n {
                out.emit(frame, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
            }
        });
        self.deferred.retain(|&(c, key)| {
            if c == ch {
                out.emit(frame, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
            }
            c != ch
        });
    }

    /// Steps the arpeggiators through a pass of `frames`, every note at
    /// the pass's first frame (as the echo).
    fn arpeggiate(&mut self, frames: u32, ctx: &mut Context<'_>) {
        for (ch, key) in self.deferred.drain(..) {
            ctx.out
                .emit(0, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
        }
        let deferred = &mut self.deferred;
        for (i, (arp, s)) in self.arps.iter_mut().zip(self.arp_settings).enumerate() {
            if !s.on && arp.is_idle() {
                continue;
            }
            let ch = i as u8;
            let step = ctx.quarter_frames / s.rate.steps_per_quarter();
            if !(step.is_finite() && step > 0.0) {
                continue;
            }
            let mut started = 0u128;
            let out = &mut *ctx.out;
            arp.advance(&s, f64::from(frames) / step, &mut |_, n| match n {
                ArpNote::On { key, vel } => {
                    started |= 1 << (key & 127);
                    out.emit(0, KEYBOARD, MidiMessage::NoteOn { ch, key, vel });
                }
                ArpNote::Off { key } => {
                    if started & (1 << (key & 127)) != 0 && deferred.len() < deferred.capacity() {
                        deferred.push((ch, key));
                    } else {
                        out.emit(0, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
                    }
                }
            });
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

    /// The chord loop changed the chord, in the middle of a pass; whether
    /// it did. Harmony follows on the next pass.
    pub fn follow_loop(&mut self, c: Option<Chord>) -> bool {
        let changed = self.set_chord(c);
        self.revoice_due |= changed;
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
            let i = part_index(part);
            let arp_on = self.arp_on(part);
            let Some(slot) = self
                .sounding
                .get_mut(i)
                .and_then(|s| s.get_mut(usize::from(key)))
            else {
                continue;
            };
            let via = self.via_arp.get_mut(i);
            let was_arp = via.as_ref().is_some_and(|v| **v & (1 << key) != 0);
            if *slot != NONE && was_arp {
                if let (Some(arp), Some(s)) = (self.arps.get_mut(i), self.arp_settings.get(i)) {
                    arp.release(*slot, s);
                }
            } else if *slot != NONE {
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
            if let Some(v) = self.via_arp.get_mut(i) {
                if arp_on {
                    *v |= 1 << key;
                } else {
                    *v &= !(1 << key);
                }
            }
            if arp_on {
                if let (Some(arp), Some(s)) = (self.arps.get_mut(i), self.arp_settings.get(i)) {
                    arp.press(out, vel, s);
                }
                continue;
            }
            ctx.out
                .emit(frame, KEYBOARD, MidiMessage::NoteOn { ch, key: out, vel });
        }
        // In full-keyboard mode the keys below the split make the chord:
        // they get no harmony.
        // An arpeggiated melody takes no harmony.
        if parts.contains(KeyboardPart::Right1)
            && !self.arp_on(KeyboardPart::Right1)
            && !(full && key < self.zones.split_point)
        {
            if let Some(m) = self.melody.get_mut(usize::from(key)) {
                *m = (vel, 0);
            }
            self.add_harmony(key, vel, frame, ctx);
        }
        let mut news = self.chord_zone(before, Some(key), ctx);
        news.key_pressed = true;
        if news.chord_changed {
            self.revoice(frame, ctx);
        }
        news
    }

    /// The chord changed: keys pressed within the last chord window take
    /// the new chord's harmony (R35).
    fn revoice(&mut self, frame: usize, ctx: &mut Context<'_>) {
        if ctx.arranger.harmony.kind == HarmonyType::Echo {
            return;
        }
        for key in 0..=127u8 {
            let Some(&(vel, age)) = self.melody.get(usize::from(key)) else {
                continue;
            };
            // The chord is read a window after its last key, and the hands
            // land up to a window apart.
            if age <= ctx.window_frames.saturating_mul(2) && self.right1_sounds(key) {
                self.add_harmony(key, vel, frame, ctx);
            }
        }
    }

    /// Right 1 sounds a melody note for `key`.
    fn right1_sounds(&self, key: u8) -> bool {
        self.sounding
            .first()
            .and_then(|s| s.get(usize::from(key)))
            .is_some_and(|k| *k != NONE)
    }

    /// Some held key sounds `out` on Right 1's channel: as its melody note
    /// or as one of its harmony notes.
    fn on_right1(&self, out: u8) -> bool {
        self.sounding.first().is_some_and(|s| s.contains(&out))
            || self.harmony.iter().any(|h| h.contains(&out))
    }

    /// Harmony or echo for Right 1's `key` (R35, R36).
    fn add_harmony(&mut self, key: u8, vel: u8, frame: usize, ctx: &mut Context<'_>) {
        self.end_harmony(key, frame, ctx.out);
        let h = &ctx.arranger.harmony;
        if !h.enabled {
            return;
        }
        if h.kind == HarmonyType::Echo {
            if let Some(e) = self.echo.get_mut(usize::from(key)) {
                *e = Echo {
                    left: h.echo_repeats,
                    wait: ctx.echo_frames,
                    vel,
                };
            }
            return;
        }
        let Some(chord) = self.chord else {
            return;
        };
        if h.volume == 0 {
            return;
        }
        // The chord follows the transpose; the octave shift comes after.
        let octave = i16::from(self.octave.first().copied().unwrap_or(0)) * 12;
        let notes = harmony_notes(offset(key, ctx.transpose), chord, h.kind);
        let vel = harmony_velocity(vel, h.volume);
        let ch = channel(KeyboardPart::Right1);
        let mut i = 0;
        for n in notes.iter() {
            // A note off the keyboard is left out, not folded onto another;
            // one already sounding on Right 1 is not struck again (R37).
            let Ok(out) = u8::try_from(i16::from(n) + octave) else {
                continue;
            };
            if out > 127 || self.on_right1(out) {
                continue;
            }
            let Some(slot) = self
                .harmony
                .get_mut(usize::from(key))
                .and_then(|s| s.get_mut(i))
            else {
                break;
            };
            *slot = out;
            i += 1;
            ctx.out
                .emit(frame, KEYBOARD, MidiMessage::NoteOn { ch, key: out, vel });
        }
    }

    /// Ends what Right 1's `key` added: its harmony notes and echo (R37).
    fn end_harmony(&mut self, key: u8, frame: usize, out: &mut Output) {
        if let Some(e) = self.echo.get_mut(usize::from(key)) {
            e.left = 0;
        }
        let ch = channel(KeyboardPart::Right1);
        let Some(&slots) = self.harmony.get(usize::from(key)) else {
            return;
        };
        if let Some(s) = self.harmony.get_mut(usize::from(key)) {
            *s = [NONE; 3];
        }
        for note in slots.into_iter().filter(|s| *s != NONE) {
            // Another key still sounding this note keeps it (R37).
            if !self.on_right1(note) {
                out.emit(
                    frame,
                    KEYBOARD,
                    MidiMessage::NoteOff {
                        ch,
                        key: note,
                        vel: 0,
                    },
                );
            }
        }
    }

    /// Plays the echo repeats due in this pass of `frames` (R36), each at
    /// the pass's first frame (at most one pass early).
    fn echo_repeats(&mut self, frames: u32, ctx: &mut Context<'_>) {
        let ch = channel(KeyboardPart::Right1);
        let sounding = self.sounding.first();
        for (key, e) in self.echo.iter_mut().enumerate() {
            // One repeat a pass: two at the same frame would cut each other.
            if e.left > 0 && e.wait < frames {
                let out = sounding.and_then(|s| s.get(key)).copied().unwrap_or(NONE);
                if out == NONE {
                    e.left = 0;
                    break;
                }
                // At the start of the pass, as live input: a frame inside
                // it would render the synth ahead of the style's events,
                // which the sequencer writes after this.
                let frame = 0;
                e.vel = echo_velocity(e.vel);
                ctx.out.emit(
                    frame,
                    KEYBOARD,
                    MidiMessage::NoteOff {
                        ch,
                        key: out,
                        vel: 0,
                    },
                );
                ctx.out.emit(
                    frame,
                    KEYBOARD,
                    MidiMessage::NoteOn {
                        ch,
                        key: out,
                        vel: e.vel,
                    },
                );
                e.left -= 1;
                e.wait = e.wait.saturating_add(ctx.echo_frames.max(1)).max(frames);
            }
            if e.left > 0 {
                e.wait -= frames;
            }
        }
    }

    fn release(&mut self, key: u8, frame: usize, ctx: &mut Context<'_>) -> KeyNews {
        let key = self.shifted(key);
        let before = self.router.chord_keys();
        self.end_harmony(key, frame, ctx.out);
        let parts = self.router.note_off(key);
        for part in parts.iter() {
            let ch = channel(part);
            let i = part_index(part);
            let Some(slot) = self
                .sounding
                .get_mut(i)
                .and_then(|s| s.get_mut(usize::from(key)))
            else {
                continue;
            };
            if let Some(v) = self.via_arp.get_mut(i)
                && *v & (1 << key) != 0
            {
                *v &= !(1 << key);
                let out = std::mem::replace(slot, NONE);
                if out != NONE
                    && let (Some(arp), Some(s)) = (self.arps.get_mut(i), self.arp_settings.get(i))
                {
                    arp.release(out, s);
                }
                continue;
            }
            if *slot != NONE {
                let out = std::mem::replace(slot, NONE);
                // A note another key's harmony still sounds goes on (R37).
                let kept =
                    part == KeyboardPart::Right1 && self.harmony.iter().any(|h| h.contains(&out));
                if !kept {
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
            let age = self.read_after(ctx);
            let fresh = self.window.flush();
            if ctx.arranger.chord_mode == ChordMode::SingleFinger
                && let Some(fresh) = fresh
            {
                // A tap shorter than the window still plays its chord:
                // read the keys it struck (R8).
                news.read_after = age;
                news.chord_changed = self.read_chord(fresh, ctx);
                news.chord_zone_pressed = std::mem::take(&mut self.zone_pending);
            }
            if std::mem::take(&mut self.zone_pending) {
                // The press was never reported: neither is the release.
                return news;
            }
            news.chord_zone_released = true;
            if !ctx.arranger.left_hold && !self.chord_locked && self.chord.take().is_some() {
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
            let fresh = self.window.fresh();
            let together = now.iter().all(|k| fresh.contains(k));
            if ctx.arranger.chord_mode == ChordMode::SingleFinger && together && is_full_triad(now)
            {
                // Struck together: nothing to wait for (R81).
                news.read_after = self.read_after(ctx);
                self.window.settle();
                news.chord_zone_pressed = std::mem::take(&mut self.zone_pending);
                news.chord_changed = self.read_chord(now, ctx);
            }
            return news;
        }
        news.landing = now.pitch_classes().count_ones() < 3;
        news.chord_changed = self.read_chord(now, ctx);
        news
    }

    /// Counts `frames` of time; reads the held keys when a full-keyboard
    /// window ends (R9).
    pub fn tick(&mut self, frames: u32, ctx: &mut Context<'_>) -> KeyNews {
        self.echo_repeats(frames, ctx);
        self.arpeggiate(frames, ctx);
        if std::mem::take(&mut self.revoice_due) {
            self.revoice(0, ctx);
        }
        for m in &mut self.melody {
            m.1 = m.1.saturating_add(frames);
        }
        let mut news = KeyNews::default();
        let age = self.read_after(ctx);
        if let Some(fresh) = self.window.advance(frames) {
            news.read_after = age;
            let keys = self.router.chord_keys();
            let (mode, inversion) = (ctx.arranger.chord_mode, ctx.arranger.bass_inversion);
            let read = match mode {
                ChordMode::FullKeyboard => recognize_full(keys, fresh, inversion),
                _ => recognize(keys, mode, inversion),
            };
            if let Recognition::Chord(c) = read {
                news.chord_changed = self.take_chord(c, ctx);
            }
            if news.chord_changed {
                self.revoice(0, ctx);
            }
            news.chord_zone_pressed = std::mem::take(&mut self.zone_pending);
        }
        news
    }

    /// How long ago the chord being read began: a run of melody notes before
    /// it does not count for ever.
    fn read_after(&self, ctx: &Context<'_>) -> u32 {
        self.window.age().min(ctx.window_frames.saturating_mul(2))
    }

    /// Whether the hand is landing on a chord other than the one that
    /// sounds: the accompaniment's notes wait for it (R82).
    pub fn reading(&self, arranger: &ArrangerConfig, transpose: i8) -> bool {
        if self.chord_locked || !self.window.unread() {
            return false;
        }
        let keys = self.router.chord_keys();
        let (mode, inversion) = (arranger.chord_mode, arranger.bass_inversion);
        let so_far = match mode {
            ChordMode::Fingered => return false,
            ChordMode::SingleFinger => recognize(keys, mode, inversion),
            ChordMode::FullKeyboard => recognize_full(keys, self.window.fresh(), inversion),
        };
        match so_far {
            Recognition::Chord(c) => self.chord != Some(c.transposed(transpose)),
            // Part of a larger chord, or just a melody.
            Recognition::NoChange => mode == ChordMode::SingleFinger,
        }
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
        if self.chord_locked || self.chord == Some(c) {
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
        for key in 0..=127u8 {
            self.end_harmony(key, frame, out);
        }
        for (ch, key) in self.deferred.drain(..) {
            out.emit(frame, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
        }
        for (ch, arp) in self.arps.iter_mut().enumerate() {
            let ch = ch as u8;
            arp.stop(&mut |n| {
                if let ArpNote::Off { key } = n {
                    out.emit(frame, KEYBOARD, MidiMessage::NoteOff { ch, key, vel: 0 });
                }
            });
        }
        self.via_arp = [0; 3];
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
    /// Frames between echo repeats at the style's tempo (R36).
    pub echo_frames: u32,
    /// Frames in a quarter note, for the arpeggiators (R60).
    pub quarter_frames: f64,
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
