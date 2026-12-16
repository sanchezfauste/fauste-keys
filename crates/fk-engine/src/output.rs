//! Where the render's MIDI goes: the synth, rendered up to each event's
//! frame (sample-accurate events, spec §4.1 step 6), the event log, and the
//! queues back to the conductor.

use crate::recorder::{RecEvent, RecordTap};
use fk_model::config::MidiOutRoute;
use std::sync::Arc;
use std::time::Duration;

use fk_midi::MidiMessage;
use fk_synth::{Buses, Instrument, Synth, SynthEvent};
use rtrb::Producer;

use fk_model::mixer::ChannelMix;
use fk_model::zones::KeyboardPart;
use fk_plugins::link::Link;

use crate::command::{Garbage, LoggedEvent, RenderEvent, SoundAdjust};
use crate::plugin_out::{self, PluginSlot};

/// Counters the render publishes once per block.
#[derive(Debug, Default)]
pub(crate) struct Counters {
    pub events_dropped: u64,
    pub sysex_ignored: u64,
    pub foreign_channel_events: u64,
    pub commands_deferred: u64,
    pub record_dropped: u64,
    pub midi_out_dropped: u64,
}

/// A note-on a velocity zone dropped.
const DROPPED: u8 = u8::MAX;
/// The velocity a recording gives a note moved without an attack.
const SHIFTED_VELOCITY: u8 = 64;

pub(crate) struct Output {
    pub synth: Synth,
    pub buses: Buses,
    /// Frames of the current chunk already rendered.
    cursor: usize,
    /// Frames in the current chunk.
    len: usize,
    /// The chunk's first frame since the render started.
    origin: u64,
    log: Vec<LoggedEvent>,
    events: Producer<RenderEvent>,
    garbage: Producer<Garbage>,
    pub counters: Counters,
    /// Per (group, channel): the sound map's adjustment.
    adjusts: Vec<SoundAdjust>,
    /// The keyboard channels playing the drawbar organ: the sound map's
    /// adjustments of their sampler sound do not apply (R59).
    organ_channels: u16,
    /// Per (group, channel, key): the key its note-on played, plus one
    /// (0 = none, [`DROPPED`] = dropped by a velocity zone).
    played: Vec<[u8; 128]>,
    /// The keyboard parts' plugins, by channel of the keyboard group.
    plugins: Vec<PluginSlot>,
    /// The recording in progress and the frame it began at (R41).
    tap: Option<(Box<RecordTap>, u64)>,
    /// The MIDI output queue and each group's route (R44, R45).
    midi_out: Producer<MidiMessage>,
    routes: [MidiOutRoute; crate::GROUPS],
    /// Per group: the file's channel volumes and the part mixer's
    /// overrides (R69); the keyboard group's stays unused.
    mixes: [ChannelMix; crate::GROUPS],
}

impl Output {
    pub fn new(
        synth: Synth,
        buses: Buses,
        max_block: usize,
        plugin_events: usize,
        log: usize,
        (events, garbage, midi_out): (
            Producer<RenderEvent>,
            Producer<Garbage>,
            Producer<MidiMessage>,
        ),
    ) -> Output {
        Output {
            synth,
            buses,
            cursor: 0,
            len: 0,
            origin: 0,
            log: Vec::with_capacity(log),
            events,
            garbage,
            counters: Counters::default(),
            adjusts: vec![SoundAdjust::NEUTRAL; crate::GROUPS * fk_synth::CHANNELS],
            organ_channels: 0,
            played: vec![[0; 128]; crate::GROUPS * fk_synth::CHANNELS],
            plugins: (0..KeyboardPart::ALL.len())
                .map(|_| PluginSlot::new(max_block, plugin_events))
                .collect(),
            tap: None,
            midi_out,
            routes: [MidiOutRoute::Off; crate::GROUPS],
            mixes: [ChannelMix::default(); crate::GROUPS],
        }
    }

    /// Starts a chunk of `len` frames at `origin`.
    pub fn begin(&mut self, origin: u64, len: usize) {
        self.buses.clear(len);
        self.cursor = 0;
        self.len = len;
        self.origin = origin;
        for p in &mut self.plugins {
            p.begin();
        }
    }

    /// Asks the plugin parts for this chunk.
    pub fn signal_plugins(&mut self) {
        for p in &mut self.plugins {
            p.signal(self.len);
        }
    }

    /// Mixes what the plugin parts rendered (after [`Self::finish`]),
    /// waiting at most `ratio` of the chunk's duration for each.
    pub fn mix_plugins(&mut self, rate: u32, ratio: f32, misses_to_drop: u32) {
        let block = Duration::from_secs_f64(self.len as f64 / f64::from(rate.max(1)));
        let group_gain = self.synth.group_gain(crate::KEYBOARD);
        for (ch, part) in KeyboardPart::ALL.into_iter().enumerate() {
            let mut mods = self
                .synth
                .channel(crate::KEYBOARD, ch as u8)
                .map(fk_synth::channel::ChannelState::mods)
                .unwrap_or_default();
            mods.gain *= group_gain;
            let Some(p) = self.plugins.get_mut(ch) else {
                continue;
            };
            if p.mix(
                &mut self.buses,
                self.len,
                block,
                ratio,
                misses_to_drop,
                &mods,
            ) {
                self.event(RenderEvent::PluginDropped(part));
            }
        }
    }

    /// Whether a keyboard channel plays a plugin.
    fn plays_plugin(&self, channel: u8) -> bool {
        self.plugins
            .get(usize::from(channel))
            .is_some_and(PluginSlot::is_plugin)
    }

    /// A keyboard channel plays `link` (`None`: its sampler sound). The
    /// sampler's notes on it end when a plugin takes over; the old link
    /// goes to the garbage queue (the caller checked there is room).
    pub fn set_plugin(&mut self, channel: u8, link: Option<Arc<Link>>) {
        let Some(p) = self.plugins.get_mut(usize::from(channel)) else {
            if let Some(link) = link {
                self.discard(Garbage::PluginLink(link));
            }
            return;
        };
        let starts = link.is_some();
        if let Some(old) = p.set(link) {
            self.discard(Garbage::PluginLink(old));
        }
        if starts {
            self.render_to(self.cursor);
            self.synth.handle(
                crate::KEYBOARD,
                &MidiMessage::ControlChange {
                    ch: channel,
                    cc: 123,
                    value: 0,
                },
            );
        }
    }

    /// Sets each group's MIDI output route; a group that stops going out
    /// gets all notes off and its sustain pedal up on every channel (R46).
    pub fn set_routes(&mut self, routes: [MidiOutRoute; crate::GROUPS]) {
        let was = self.routes;
        // A group going out only stops sounding here: its notes inside
        // would otherwise never hear their note-offs.
        for (g, (old, new)) in was.iter().zip(routes).enumerate() {
            if new == MidiOutRoute::OutOnly && *old != MidiOutRoute::OutOnly {
                if let Some(r) = self.routes.get_mut(g) {
                    // Inside only, for these messages.
                    *r = MidiOutRoute::Off;
                }
                for ch in 0..fk_synth::CHANNELS as u8 {
                    for cc in [64, 123, 120] {
                        self.emit(0, g, MidiMessage::ControlChange { ch, cc, value: 0 });
                    }
                }
            }
        }
        self.routes = routes;
        for (old, new) in was.iter().zip(routes) {
            if *old != MidiOutRoute::Off && new == MidiOutRoute::Off {
                for ch in 0..fk_synth::CHANNELS as u8 {
                    for cc in [123, 64] {
                        self.send_out(MidiMessage::ControlChange { ch, cc, value: 0 });
                    }
                }
            }
        }
    }

    fn send_out(&mut self, msg: MidiMessage) {
        if self.midi_out.push(msg).is_err() {
            self.counters.midi_out_dropped += 1;
        }
    }

    /// Starts recording into `tap`, or stops; the tap it replaces goes to
    /// the garbage queue. The caller checked there is room.
    pub fn set_tap(&mut self, tap: Option<Box<RecordTap>>) {
        let start = self.origin;
        if let Some((old, _)) = std::mem::replace(&mut self.tap, tap.map(|t| (t, start))) {
            self.discard(Garbage::Tap(old));
        }
    }

    /// Copies a message the synth received into the recording.
    fn record(&mut self, group: usize, msg: MidiMessage) {
        if let Some((tap, start)) = &mut self.tap {
            let frame = (self.origin + self.cursor as u64).saturating_sub(*start);
            let e = RecEvent {
                frame,
                group: group as u8,
                msg,
            };
            if tap.midi.push(e).is_err() {
                self.counters.record_dropped += 1;
            }
        }
    }

    /// Copies a pass of the master output into the recording, whole or
    /// not at all.
    pub fn record_audio(&mut self, left: &[f32], right: &[f32]) {
        let Some((tap, _)) = &mut self.tap else {
            return;
        };
        let len = left.len().min(right.len());
        match tap.audio.write_chunk_uninit(2 * len) {
            Ok(chunk) => {
                let samples = left.iter().zip(right).take(len).flat_map(|(l, r)| [*l, *r]);
                chunk.fill_from_iter(samples);
            }
            Err(_) => self.counters.record_dropped += 1,
        }
    }

    /// Renders the synth to the chunk's end.
    pub fn finish(&mut self) {
        self.render_to(self.len);
        self.hand_off();
    }

    fn render_to(&mut self, frame: usize) {
        let frame = frame.min(self.len);
        if frame > self.cursor {
            self.synth
                .render(&mut self.buses, self.cursor, frame - self.cursor);
            self.cursor = frame;
        }
    }

    /// Sends `msg` to synth group `group` at `frame` of the chunk (clamped
    /// to frames not rendered yet).
    pub fn emit(&mut self, frame: usize, group: usize, msg: MidiMessage) {
        // The output gets the message as played, the part mixer's volume
        // included: the sound map's adjustments are for the app's own
        // sounds.
        let route = self.routes.get(group).copied().unwrap_or_default();
        let msg = self.mixed(group, msg);
        if route != MidiOutRoute::Off {
            self.send_out(msg);
        }
        self.play(frame, group, route, msg);
    }

    /// R69: a file's channel volume on the style or song group is
    /// recorded, and replaced while the part mixer overrides it.
    fn mixed(&mut self, group: usize, msg: MidiMessage) -> MidiMessage {
        match msg {
            MidiMessage::ControlChange { ch, cc: 7, value } if group != crate::KEYBOARD => {
                let value = self
                    .mixes
                    .get_mut(group)
                    .map_or(value, |m| m.file_volume(ch, value));
                MidiMessage::ControlChange { ch, cc: 7, value }
            }
            other => other,
        }
    }

    /// Sets or clears the part mixer's override of a style or song
    /// channel (R69), and plays the volume it gives at `frame`.
    pub fn set_mix(&mut self, frame: usize, group: usize, ch: u8, value: Option<u8>) {
        if group == crate::KEYBOARD {
            return;
        }
        let Some(m) = self.mixes.get_mut(group) else {
            return;
        };
        let value = m.set_override(ch, value);
        let route = self.routes.get(group).copied().unwrap_or_default();
        if route != MidiOutRoute::Off {
            self.send_out(MidiMessage::ControlChange { ch, cc: 7, value });
        }
        self.play(
            frame,
            group,
            route,
            MidiMessage::ControlChange { ch, cc: 7, value },
        );
    }

    /// The volume a style or song channel's fader shows.
    pub fn shown_volume(&self, group: usize, ch: u8) -> u8 {
        self.mixes
            .get(group)
            .map_or(fk_model::mixer::FILE_DEFAULT_VOLUME, |m| m.shown(ch))
    }

    /// Plays `msg` on the app's own sounds (and the log, the recording and
    /// the plugins): [`Self::emit`] past the MIDI output and the mixer.
    fn play(&mut self, frame: usize, group: usize, route: MidiOutRoute, msg: MidiMessage) {
        let Some(msg) = self.adjust(group, msg) else {
            return;
        };
        self.render_to(frame);
        if self.log.len() < self.log.capacity() {
            self.log.push(LoggedEvent {
                frame: self.origin + self.cursor as u64,
                group: group as u8,
                msg,
                shifted_to: None,
            });
        }
        self.record(group, msg);
        if route == MidiOutRoute::OutOnly {
            return;
        }
        if group == crate::KEYBOARD
            && let Some(p) = self
                .plugins
                .get_mut(usize::from(msg.channel()))
                .filter(|p| p.is_plugin())
        {
            let route = plugin_out::route(&msg);
            if route.plugin {
                p.push(self.cursor, &msg);
            }
            if !route.synth {
                return;
            }
        }
        if let Some(SynthEvent::ProgramChange {
            group,
            channel,
            bank,
            program,
        }) = self.synth.handle(group, &msg)
        {
            self.event(RenderEvent::ProgramChange {
                group: group as u8,
                channel,
                bank,
                program,
            });
        }
    }

    /// Moves the notes sounding for each `(from, to)` on a channel to `to`
    /// without a new attack (R31), all at once, at `frame`. Both keys go
    /// through the channel's sound adjustment as a note-on did; a note a
    /// velocity zone dropped stays dropped under its new key. Each move is
    /// logged as a note-off of the key it left with `shifted_to` set.
    pub fn shift(&mut self, frame: usize, group: usize, ch: u8, pairs: &[(u8, u8)]) {
        // A MIDI output has no move without an attack: the note it holds
        // ends and the new key starts (R44). Every note-off goes before any
        // note-on: notes may move onto each other's keys, and a key one of
        // them moves onto must not be cut.
        if self
            .routes
            .get(group)
            .is_some_and(|r| *r != MidiOutRoute::Off)
        {
            for &(from, _) in pairs {
                self.send_out(MidiMessage::NoteOff {
                    ch,
                    key: from,
                    vel: 0,
                });
            }
            for &(_, to) in pairs {
                self.send_out(MidiMessage::NoteOn {
                    ch,
                    key: to,
                    vel: SHIFTED_VELOCITY,
                });
            }
        }
        if group == crate::KEYBOARD && self.plays_plugin(ch) {
            // A plugin's notes are not moved.
            return;
        }
        let i = group * fk_synth::CHANNELS + usize::from(ch);
        let Some(transpose) = self.adjusts.get(i).map(|a| a.transpose) else {
            return;
        };
        let Some(record) = self.played.get_mut(i) else {
            return;
        };
        let before = *record;
        let key = |k: u8| (i16::from(k) + i16::from(transpose)).clamp(0, 127) as u8;
        // The synth's keys, at most one move per key.
        let mut actual = [(0u8, 0u8); 128];
        let mut n = 0;
        for &(from, _) in pairs {
            if let Some(slot) = record.get_mut(usize::from(from)) {
                *slot = 0;
            }
        }
        self.render_to(frame);
        for &(from, to) in pairs {
            let was = before.get(usize::from(from)).copied().unwrap_or(0);
            let Some(slot) = self
                .played
                .get_mut(i)
                .and_then(|r| r.get_mut(usize::from(to)))
            else {
                continue;
            };
            let actual_from = match was {
                DROPPED => {
                    *slot = DROPPED;
                    continue;
                }
                0 => key(from),
                p => p - 1,
            };
            let actual_to = key(to);
            *slot = actual_to + 1;
            if let Some(a) = actual.get_mut(n) {
                *a = (actual_from, actual_to);
                n += 1;
            }
            if self.log.len() < self.log.capacity() {
                self.log.push(LoggedEvent {
                    frame: self.origin + self.cursor as u64,
                    group: group as u8,
                    msg: MidiMessage::NoteOff {
                        ch,
                        key: actual_from,
                        vel: 0,
                    },
                    shifted_to: Some(actual_to),
                });
            }
            // A file has no move without an attack: the note ends and the
            // new key starts at a middle velocity.
            self.record(
                group,
                MidiMessage::NoteOff {
                    ch,
                    key: actual_from,
                    vel: 0,
                },
            );
            self.record(
                group,
                MidiMessage::NoteOn {
                    ch,
                    key: actual_to,
                    vel: SHIFTED_VELOCITY,
                },
            );
        }
        self.synth
            .shift_notes(group, ch, actual.get(..n).unwrap_or(&[]));
    }

    /// Applies the channel's sound adjustment to a note; `None` drops it.
    /// The key a note-on played is recorded, so its note-off ends that key
    /// whatever the adjustment is by then.
    fn adjust(&mut self, group: usize, msg: MidiMessage) -> Option<MidiMessage> {
        let i = group * fk_synth::CHANNELS + usize::from(msg.channel());
        let organ =
            group == crate::KEYBOARD && self.organ_channels & (1 << (msg.channel() & 15)) != 0;
        match msg {
            MidiMessage::NoteOn { ch, key, vel } if vel > 0 => {
                let a = if organ {
                    &SoundAdjust::NEUTRAL
                } else {
                    self.adjusts.get(i)?
                };
                let vel = if a.plays_key(key) {
                    a.velocity.get(usize::from(vel)).copied().unwrap_or(0)
                } else {
                    0
                };
                let played = (i16::from(key) + i16::from(a.transpose)).clamp(0, 127) as u8;
                let slot = self.played.get_mut(i)?.get_mut(usize::from(key))?;
                if vel == 0 {
                    *slot = DROPPED;
                    return None;
                }
                *slot = played + 1;
                Some(MidiMessage::NoteOn {
                    ch,
                    key: played,
                    vel,
                })
            }
            MidiMessage::NoteOn { ch, key, vel } | MidiMessage::NoteOff { ch, key, vel } => {
                let transpose = self.adjusts.get(i)?.transpose;
                let slot = self.played.get_mut(i)?.get_mut(usize::from(key))?;
                let played = match std::mem::take(slot) {
                    // Its note-on was dropped: nothing to end.
                    DROPPED => return None,
                    // Not recorded (the key sounded twice and the first
                    // note-off took the record): the key as it plays now.
                    0 => (i16::from(key) + i16::from(transpose)).clamp(0, 127) as u8,
                    p => p - 1,
                };
                Some(MidiMessage::NoteOff {
                    ch,
                    key: played,
                    vel,
                })
            }
            other => Some(other),
        }
    }

    pub fn event(&mut self, e: RenderEvent) {
        if self.events.push(e).is_err() {
            self.counters.events_dropped += 1;
        }
    }

    /// Free places in the garbage queue.
    pub fn garbage_room(&self) -> usize {
        self.garbage.slots()
    }

    /// Items the conductor has not collected yet.
    pub fn garbage_waiting(&self) -> usize {
        self.garbage.buffer().capacity() - self.garbage.slots()
    }

    /// Puts `g` in the garbage queue. The caller checked
    /// [`Self::garbage_room`]; with no room it comes back.
    pub fn throw(&mut self, g: Garbage) -> Result<(), Garbage> {
        self.garbage.push(g).map_err(|rtrb::PushError::Full(g)| g)
    }

    /// Puts `g` in the garbage queue; the caller checked there is room.
    pub fn discard(&mut self, g: Garbage) {
        if let Err(g) = self.throw(g) {
            // Not reachable (room was checked and this is the only
            // producer); leaking beats freeing on the audio thread.
            std::mem::forget(g);
        }
    }

    /// Replaces a channel's instrument; the old one goes to the garbage
    /// queue. The caller checked there is room.
    /// Whether keyboard channel `ch` plays the drawbar organ.
    pub fn set_organ_channel(&mut self, ch: u8, on: bool) {
        let bit = 1u16 << (ch & 15);
        if on {
            self.organ_channels |= bit;
        } else {
            self.organ_channels &= !bit;
        }
    }

    pub fn set_instrument(
        &mut self,
        group: usize,
        channel: u8,
        inst: Option<Arc<Instrument>>,
        adjust: &SoundAdjust,
    ) {
        if group >= crate::GROUPS || usize::from(channel) >= fk_synth::CHANNELS {
            // No such channel: the instrument leaves unused, never dropped
            // here.
            if let Some(inst) = inst
                && let Err(Garbage::Instrument(inst)) = self.throw(Garbage::Instrument(inst))
            {
                self.synth.keep(inst);
            }
            return;
        }
        if let Some(a) = self
            .adjusts
            .get_mut(group * fk_synth::CHANNELS + usize::from(channel))
        {
            *a = *adjust;
        }
        self.synth.set_channel_gain(group, channel, adjust.gain);
        if let Some(old) = self.synth.set_instrument(group, channel, inst)
            && let Err(Garbage::Instrument(old)) = self.throw(Garbage::Instrument(old))
        {
            // No room after all: the synth keeps it until the next
            // hand-off (never dropped here).
            self.synth.keep(old);
        }
        self.hand_off();
    }

    /// Moves the synth's retired instruments into the garbage queue while
    /// it has room.
    pub fn hand_off(&mut self) {
        let garbage = &mut self.garbage;
        self.synth.retire_into(&mut |inst| {
            if garbage.slots() == 0 {
                return Err(inst);
            }
            match garbage.push(Garbage::Instrument(inst)) {
                Ok(()) => Ok(()),
                Err(rtrb::PushError::Full(Garbage::Instrument(inst))) => Err(inst),
                // Not reachable: what goes in comes back.
                Err(rtrb::PushError::Full(_)) => Ok(()),
            }
        });
    }

    pub fn log(&self) -> &[LoggedEvent] {
        &self.log
    }

    pub fn clear_log(&mut self) {
        self.log.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes moving onto each other's keys (R31) leave the module playing
    /// what the app plays (Phase 6, R44).
    #[test]
    fn a_chained_move_keeps_every_note_on_the_module() {
        let cfg = fk_model::config::Config::default();
        let synth = Synth::new(&fk_synth::SynthSettings::from_config(
            &cfg,
            48_000,
            128,
            crate::GROUPS,
        ));
        let (ev, _ev_rx) = rtrb::RingBuffer::new(64);
        let (gb, _gb_rx) = rtrb::RingBuffer::new(64);
        let (mo, mut mo_rx) = rtrb::RingBuffer::new(256);
        let mut out = Output::new(synth, Buses::new(128), 128, 8, 0, (ev, gb, mo));
        out.begin(0, 128);
        out.set_routes([MidiOutRoute::Off, MidiOutRoute::Out, MidiOutRoute::Off]);
        let g = crate::ACCOMPANIMENT;
        for key in [48, 52] {
            out.emit(
                0,
                g,
                MidiMessage::NoteOn {
                    ch: 10,
                    key,
                    vel: 100,
                },
            );
        }
        out.shift(10, g, 10, &[(48, 52), (52, 55)]);
        let mut sounding = std::collections::BTreeSet::new();
        while let Ok(m) = mo_rx.pop() {
            match m {
                MidiMessage::NoteOn { key, vel, .. } if vel > 0 => {
                    sounding.insert(key);
                }
                MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                    sounding.remove(&key);
                }
                _ => {}
            }
        }
        assert_eq!(sounding.into_iter().collect::<Vec<_>>(), vec![52, 55]);
    }
}
