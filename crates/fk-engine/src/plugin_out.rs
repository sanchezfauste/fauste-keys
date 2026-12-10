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
    /// This block made no request: the plugin was still busy at its start.
    skipped: bool,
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
    /// `backlog`: events kept while the plugin is busy with a missed block.
    pub fn new(max_block: usize, backlog: usize) -> PluginSlot {
        PluginSlot {
            link: None,
            open: false,
            skipped: false,
            pending: None,
            misses: 0,
            dropped: false,
            backlog: Vec::with_capacity(backlog),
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
        self.skipped = false;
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
        self.skipped = false;
        let Some(link) = &self.link else {
            return;
        };
        if self.dropped {
            return;
        }
        if !link.is_idle() {
            self.skipped = true;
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
        // A block that was not asked for is never mixed: what the link
        // holds is an older block, already mixed or missed.
        let missed = match self.pending.take() {
            Some((seq, at)) => !link.wait(seq, at + block.mul_f32(ratio)),
            None if self.dropped || !self.skipped => return false,
            None => true,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A block the render did not ask for is never mixed: a dropped slot
    /// whose plugin finishes late stays silent (it used to replay the
    /// late block every chunk).
    #[test]
    fn a_dropped_slot_never_mixes_a_late_block() {
        let Ok(dir) = tempfile::tempdir() else {
            return;
        };
        let path = dir.path().join("link");
        let Ok(app) = Link::create(&path, 64, 8) else {
            return;
        };
        let Ok(host) = Link::open(&path) else {
            return;
        };
        let mut slot = PluginSlot::new(64, 16);
        slot.set(Some(Arc::new(app)));
        let mut buses = Buses::new(64);
        let mods = VoiceMods {
            gain: 1.0,
            ..VoiceMods::default()
        };
        let block = Duration::from_millis(1);
        slot.begin();
        slot.signal(64);
        // The host does not answer in time: with a limit of one miss the
        // slot is dropped.
        assert!(slot.mix(&mut buses, 64, block, 0.1, 1, &mods));
        // The host finishes that block late.
        let mut seq = Vec::new();
        host.events(&mut seq);
        host.write_audio(&[1.0; 64], &[1.0; 64]);
        let stop = std::sync::atomic::AtomicBool::new(false);
        if let Some((s, _)) = host.next_request(&stop) {
            host.complete(s);
        }
        for _ in 0..3 {
            buses.clear(64);
            slot.begin();
            slot.signal(64);
            assert!(!slot.mix(&mut buses, 64, block, 0.1, 1, &mods));
            assert!(
                buses.dry[0].iter().all(|x| *x == 0.0),
                "a late block was mixed"
            );
        }
    }

    /// A block skipped because the plugin was still busy at its start is
    /// a miss even when the plugin is done by the end of it: a plugin
    /// a bit slower than a block every time falls back.
    #[test]
    fn a_block_skipped_while_busy_is_a_miss() {
        let Ok(dir) = tempfile::tempdir() else {
            return;
        };
        let path = dir.path().join("link");
        let Ok(app) = Link::create(&path, 64, 8) else {
            return;
        };
        let Ok(host) = Link::open(&path) else {
            return;
        };
        let mut slot = PluginSlot::new(64, 16);
        slot.set(Some(Arc::new(app)));
        let mut buses = Buses::new(64);
        let mods = VoiceMods::default();
        let block = Duration::from_millis(1);
        slot.begin();
        slot.signal(64);
        assert!(
            !slot.mix(&mut buses, 64, block, 0.1, 2, &mods),
            "first miss"
        );
        // The next block starts while the plugin is busy...
        slot.begin();
        slot.signal(64);
        // ...which ends before the block is mixed.
        let stop = std::sync::atomic::AtomicBool::new(false);
        if let Some((s, _)) = host.next_request(&stop) {
            host.complete(s);
        }
        assert!(
            slot.mix(&mut buses, 64, block, 0.1, 2, &mods),
            "second miss drops"
        );
    }
}
