//! Where the render's MIDI goes: the synth, rendered up to each event's
//! frame (sample-accurate events, spec §4.1 step 6), the event log, and the
//! queues back to the conductor.

use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_synth::{Buses, Instrument, Synth, SynthEvent};
use rtrb::Producer;

use crate::command::{Garbage, LoggedEvent, RenderEvent};

/// Counters the render publishes once per block.
#[derive(Debug, Default)]
pub(crate) struct Counters {
    pub events_dropped: u64,
    pub sysex_ignored: u64,
    pub foreign_channel_events: u64,
    pub commands_deferred: u64,
}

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
}

impl Output {
    pub fn new(
        synth: Synth,
        buses: Buses,
        log: usize,
        events: Producer<RenderEvent>,
        garbage: Producer<Garbage>,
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
        }
    }

    /// Starts a chunk of `len` frames at `origin`.
    pub fn begin(&mut self, origin: u64, len: usize) {
        self.buses.clear(len);
        self.cursor = 0;
        self.len = len;
        self.origin = origin;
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
        self.render_to(frame);
        if self.log.len() < self.log.capacity() {
            self.log.push(LoggedEvent {
                frame: self.origin + self.cursor as u64,
                group: group as u8,
                msg,
            });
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
    pub fn set_instrument(&mut self, group: usize, channel: u8, inst: Option<Arc<Instrument>>) {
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
