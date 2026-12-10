//! The render's side of the keyboard parts that play a CLAP plugin
//! (Phase 4 spec §4.5): their MIDI goes into the plugin's link instead of
//! the synth, the plugin is asked for the block after the live input is
//! read, and its audio is mixed in after the synth with a deadline. A
//! block the plugin misses is silent for that part, never late; too many
//! misses in a row and the conductor is told to fall back to the sampler.
//! Nothing here allocates: every buffer is made with the render.

use std::sync::Arc;
use std::time::{Duration, Instant};

use fk_midi::MidiMessage;
use fk_plugins::link::{Link, RawEvent};
use fk_synth::Buses;
use fk_synth::voice::VoiceMods;

/// Events kept for a plugin that is still busy with a missed block.
const BACKLOG: usize = 512;

/// Where a message to a plugin part goes.
pub(crate) struct Route {
    pub plugin: bool,
    pub synth: bool,
}

/// Notes go to the plugin only; volume, expression, pan, the sends, bank
/// and program stay with the synth's channel, whose state the mix reads
/// (plan 4.5 ruling 4); the rest goes to both, so the channel's state
/// stays right for when the part falls back.
pub(crate) fn route(msg: &MidiMessage) -> Route {
    match msg {
        MidiMessage::NoteOn { .. } | MidiMessage::NoteOff { .. } => Route {
            plugin: true,
            synth: false,
        },
        MidiMessage::ControlChange {
            cc: 0 | 7 | 10 | 11 | 32 | 91 | 93,
            ..
        } => Route {
            plugin: false,
            synth: true,
        },
        MidiMessage::ProgramChange { .. } => Route {
            plugin: false,
            synth: true,
        },
        _ => Route {
            plugin: true,
            synth: true,
        },
    }
}

/// One keyboard part's plugin as the render sees it.
pub(crate) struct PluginSlot {
    link: Option<Arc<Link>>,
    /// The link takes this block's events (it was idle at its start).
    open: bool,
    /// The request made this block, and when.
    pending: Option<(u32, Instant)>,
    misses: u32,
    /// The conductor was told; the slot stays silent until replaced.
    dropped: bool,
    backlog: Vec<RawEvent>,
    l: Vec<f32>,
    r: Vec<f32>,
}

impl PluginSlot {
    pub fn new(max_block: usize) -> PluginSlot {
        PluginSlot {
            link: None,
            open: false,
            pending: None,
            misses: 0,
            dropped: false,
            backlog: Vec::with_capacity(BACKLOG),
            l: vec![0.0; max_block],
            r: vec![0.0; max_block],
        }
    }

    pub fn is_plugin(&self) -> bool {
        self.link.is_some()
    }

    /// Replaces the link; returns the old one for the garbage queue.
    pub fn set(&mut self, link: Option<Arc<Link>>) -> Option<Arc<Link>> {
        self.open = false;
        self.pending = None;
        self.misses = 0;
        self.dropped = false;
        self.backlog.clear();
        std::mem::replace(&mut self.link, link)
    }

    /// The block starts: the link opens for events if the plugin is idle,
    /// with what waited first.
    pub fn begin(&mut self) {
        self.open = false;
        let Some(link) = &self.link else {
            return;
        };
        if self.dropped || !link.is_idle() {
            return;
        }
        link.begin();
        for e in self.backlog.drain(..) {
            link.push_event(RawEvent { frame: 0, ..e });
        }
        self.open = true;
    }

    /// A message for the plugin at `frame` of the block.
    pub fn push(&mut self, frame: usize, msg: &MidiMessage) {
        let ([a, b, c], len) = msg.to_bytes();
        let e = RawEvent {
            frame: frame as u32,
            bytes: [a, b, c],
            len: len as u8,
        };
        let sent = self.open && self.link.as_ref().is_some_and(|l| l.push_event(e));
        if !sent && self.backlog.len() < self.backlog.capacity() {
            self.backlog.push(e);
        }
    }

    /// Asks the plugin for `frames` frames.
    pub fn signal(&mut self, frames: usize) {
        if let (true, Some(link)) = (self.open, &self.link) {
            self.pending = Some((link.request(frames as u32), Instant::now()));
            self.open = false;
        }
    }

    /// Waits for the block until `ratio` of its duration has passed since
    /// the request, and mixes it into `buses` at the channel's levels.
    /// Returns true when this miss reaches `misses_to_drop`.
    pub fn mix(
        &mut self,
        buses: &mut Buses,
        frames: usize,
        block: Duration,
        ratio: f32,
        misses_to_drop: u32,
        mods: &VoiceMods,
    ) -> bool {
        let Some(link) = &self.link else {
            return false;
        };
        // No request this block: the plugin is still busy with a missed
        // one, and this block is missed too.
        let missed = match self.pending.take() {
            Some((seq, at)) => !link.wait(seq, at + block.mul_f32(ratio)),
            None => !link.is_idle(),
        };
        if missed {
            self.misses = self.misses.saturating_add(1);
            if !self.dropped && self.misses >= misses_to_drop {
                self.dropped = true;
                return true;
            }
            return false;
        }
        self.misses = 0;
        let (Some(l), Some(r)) = (self.l.get_mut(..frames), self.r.get_mut(..frames)) else {
            return false;
        };
        link.read_audio(l, r);
        let angle = (mods.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        let (gl, gr) = (angle.cos() * mods.gain, angle.sin() * mods.gain);
        let [dl, dr] = &mut buses.dry;
        let [rl, rr] = &mut buses.reverb;
        let [cl, cr] = &mut buses.chorus;
        for (bl, br, send) in [(dl, dr, 1.0), (rl, rr, mods.reverb), (cl, cr, mods.chorus)] {
            if send <= 0.0 {
                continue;
            }
            for (o, x) in bl.iter_mut().zip(l.iter()) {
                *o += x * gl * send;
            }
            for (o, x) in br.iter_mut().zip(r.iter()) {
                *o += x * gr * send;
            }
        }
        false
    }
}
