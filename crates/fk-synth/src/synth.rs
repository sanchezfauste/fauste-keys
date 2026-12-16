//! The synth (spec §4.2, §4.4): a fixed voice pool playing the
//! instruments of `groups × 16` MIDI channels into stereo dry, reverb and
//! chorus buses. Everything after `Synth::new` is allocation-free.

use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::config::Config;
use fk_model::insert::InsertSettings;

use crate::channel::{ChannelChange, ChannelState};
use crate::fx::Insert;
use crate::instrument::{Instrument, Trigger};
use crate::stream::Rings;
use crate::voice::{BusSlices, StartParams, Voice};

/// Channels per group.
pub const CHANNELS: usize = 16;
/// The soft pedal lowers new notes by 3 dB.
const SOFT_GAIN: f32 = 0.707_945_8;
/// Damper values at or above this hold released notes.
const DAMPER_HOLD: u8 = 64;

/// What the synth is built with; fixed for its lifetime.
#[derive(Clone, Debug, PartialEq)]
pub struct SynthSettings {
    pub sample_rate: u32,
    pub max_voices: usize,
    /// Channel groups of 16 channels.
    pub groups: usize,
    /// Most frames one `render` call writes.
    pub max_block: usize,
    pub steal_fade_ms: f32,
    pub release_tail_limit_ms: u32,
    /// Frames of each voice's streaming ring; 0 builds no rings.
    pub stream_buffer_frames: usize,
    /// Group 0's first channels that get an insert effect (the keyboard
    /// parts); 0 builds none.
    pub insert_channels: usize,
}

impl SynthSettings {
    pub fn from_config(
        cfg: &Config,
        sample_rate: u32,
        max_block: usize,
        groups: usize,
    ) -> SynthSettings {
        SynthSettings {
            sample_rate,
            max_voices: cfg.sound.max_voices as usize,
            groups,
            max_block,
            steal_fade_ms: cfg.tuning.voice_steal_fade_ms,
            release_tail_limit_ms: cfg.tuning.release_tail_limit_ms,
            stream_buffer_frames: cfg.sound.stream_buffer_frames as usize,
            insert_channels: cfg.sound.inserts.len(),
        }
    }
}

/// The buses one render adds into.
#[derive(Clone, Debug)]
pub struct Buses {
    pub dry: [Vec<f32>; 2],
    pub reverb: [Vec<f32>; 2],
    pub chorus: [Vec<f32>; 2],
}

impl Buses {
    pub fn new(max_block: usize) -> Buses {
        let z = || [vec![0.0; max_block], vec![0.0; max_block]];
        Buses {
            dry: z(),
            reverb: z(),
            chorus: z(),
        }
    }

    /// Zeroes the first `frames` frames of every bus.
    pub fn clear(&mut self, frames: usize) {
        for b in self
            .dry
            .iter_mut()
            .chain(&mut self.reverb)
            .chain(&mut self.chorus)
        {
            let n = frames.min(b.len());
            if let Some(s) = b.get_mut(..n) {
                s.fill(0.0);
            }
        }
    }
}

/// Something the caller must act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthEvent {
    /// A channel asked for another sound: resolve it (sound map) and call
    /// [`Synth::set_instrument`].
    ProgramChange {
        group: usize,
        channel: u8,
        bank: u16,
        program: u8,
    },
}

/// What a channel remembers about its keys between note-on and note-off.
#[derive(Clone, Copy, Debug)]
struct Keys {
    /// Note-on velocity per key; 0 while the key is up.
    vel: [u8; 128],
    /// Frame of each key's note-on.
    since: [u64; 128],
    /// Note-ons so far, for round robin.
    seq: u32,
    /// The last key switch pressed.
    switch: Option<u8>,
    /// Note-on velocity of each key released under the damper, whose
    /// release regions wait for it to lift; 0 when none waits.
    pending: [u8; 128],
    /// Frame each waiting key went up.
    up_at: [u64; 128],
}

impl Default for Keys {
    fn default() -> Self {
        Keys {
            vel: [0; 128],
            since: [0; 128],
            seq: 0,
            switch: None,
            pending: [0; 128],
            up_at: [0; 128],
        }
    }
}

/// Seed of the per-note random value (spec facts of plan 3b).
const RANDOM_SEED: u32 = 0x9E37_79B9;

pub struct Synth {
    rate: f32,
    keys: Vec<Keys>,
    /// Frames rendered so far.
    clock: u64,
    rng: u32,
    voices: Vec<Voice>,
    /// Stolen voices fading out.
    fading: Vec<Voice>,
    channels: Vec<ChannelState>,
    instruments: Vec<Option<Arc<Instrument>>>,
    group_gain: Vec<f32>,
    /// Per channel, on top of the group's (the sound map's volume offset).
    channel_gain: Vec<f32>,
    /// Instruments taken from ended voices, dropped by the caller.
    retired: Vec<Arc<Instrument>>,
    /// Instruments the full retire list had to let go of.
    retire_overflows: u64,
    age: u64,
    steal_fade: u32,
    tail_limit: u64,
    /// One streaming ring per voice slot, when streaming is on.
    rings: Option<Arc<Rings>>,
    inserts: Vec<InsertSlot>,
    /// The drawbar organ of each insert channel, whether the channel
    /// plays it, and the buffer it renders into (Phase 7).
    organs: Vec<(crate::organ::Organ, bool)>,
    organ_buf: Vec<f32>,
    rotary_fast: bool,
    /// Scratch for finding a free ring.
    ring_busy: Vec<bool>,
}

impl Synth {
    pub fn new(s: &SynthSettings) -> Synth {
        let rate = s.sample_rate.max(1) as f32;
        let voices = s.max_voices.max(1);
        // One fade slot per voice: a whole pool can be stolen at once
        // without a cut.
        let fades = voices;
        let channels = s.groups * CHANNELS;
        let ms_to_frames = |ms: f32| {
            let f = (ms.max(0.0) * rate / 1000.0).round();
            if f.is_finite() {
                f.min(u32::MAX as f32) as u32
            } else {
                0
            }
        };
        Synth {
            rate,
            keys: vec![Keys::default(); channels],
            clock: 0,
            rng: RANDOM_SEED,
            voices: vec![Voice::default(); voices],
            fading: vec![Voice::default(); fades],
            channels: vec![ChannelState::default(); channels],
            instruments: vec![None; channels],
            group_gain: vec![1.0; s.groups],
            channel_gain: vec![1.0; channels],
            // Every voice, every fade and every channel's instrument can
            // retire before the caller hands the list off.
            retired: Vec::with_capacity(voices + fades + channels),
            retire_overflows: 0,
            age: 0,
            steal_fade: ms_to_frames(s.steal_fade_ms),
            tail_limit: u64::from(s.release_tail_limit_ms) * u64::from(s.sample_rate) / 1000,
            inserts: (0..s.insert_channels.min(CHANNELS))
                .map(|_| InsertSlot::new(s.sample_rate, s.max_block))
                .collect(),
            organs: (0..s.insert_channels.min(CHANNELS))
                .map(|_| (crate::organ::Organ::new(s.sample_rate, s.max_block), false))
                .collect(),
            organ_buf: vec![0.0; s.max_block],
            rotary_fast: false,
            rings: (s.stream_buffer_frames > 0)
                .then(|| Rings::new(voices, s.stream_buffer_frames))
                .flatten()
                .map(Arc::new),
            ring_busy: vec![
                false;
                if s.stream_buffer_frames > 0 {
                    voices
                } else {
                    0
                }
            ],
        }
    }

    /// The insert effect of group 0's `channel` (ignored past the
    /// configured insert channels).
    pub fn set_insert(&mut self, channel: u8, s: &InsertSettings) {
        if let Some(slot) = self.inserts.get_mut(usize::from(channel)) {
            slot.fx.set(s);
        }
    }

    /// Group 0's `channel` plays the drawbar organ with `s` (`None`: its
    /// sampler sound). The sampler's notes on it end when the organ takes
    /// over; the organ's notes end when it hands back.
    pub fn set_organ(&mut self, channel: u8, s: Option<&fk_model::organ::OrganSettings>) {
        let Some((organ, on)) = self.organs.get_mut(usize::from(channel)) else {
            return;
        };
        match s {
            Some(s) => {
                organ.set(s);
                let starts = !*on;
                *on = true;
                if starts {
                    let fade = self.steal_fade;
                    for v in self
                        .voices
                        .iter_mut()
                        .filter(|v| v.group == 0 && v.channel == channel)
                    {
                        v.fade_out(fade);
                    }
                }
            }
            None => {
                organ.all_off();
                *on = false;
            }
        }
    }

    fn plays_organ(&self, group: usize, ch: u8) -> bool {
        group == 0 && self.organs.get(usize::from(ch)).is_some_and(|o| o.1)
    }

    /// The rotary inserts' shared speed switch (the modulation wheel at
    /// 64 or above also makes a part's rotary fast).
    pub fn set_rotary_fast(&mut self, fast: bool) {
        self.rotary_fast = fast;
    }

    /// The streaming rings, for the reader thread.
    pub fn rings(&self) -> Option<Arc<Rings>> {
        self.rings.clone()
    }

    /// Takes a free ring for voice slot `slot` when region `region` plays
    /// a streamed sample, and asks for its frames past the preload.
    fn claim_ring(
        &mut self,
        slot: usize,
        inst: &Instrument,
        region: usize,
    ) -> Option<(usize, u32, u64)> {
        let rings = self.rings.as_ref()?;
        let r = inst.regions.get(region)?;
        let sample = inst.samples.get(r.sample)?;
        let source = sample.stream.as_ref()?;
        self.ring_busy.fill(false);
        let others = self
            .voices
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != slot)
            .map(|(_, v)| v)
            .chain(self.fading.iter());
        for v in others.filter(|v| v.is_active()) {
            if let Some(b) = v.ring.and_then(|(i, _, _)| self.ring_busy.get_mut(i)) {
                *b = true;
            }
        }
        let free = self.ring_busy.iter().position(|b| !b)?;
        // Two frames before the region's start, for the interpolation.
        let start = (sample.resident_frames() as u64).max((r.start as u64).saturating_sub(2));
        let generation = rings
            .get(free)?
            .ask(source.id, start, sample.frames() as u64);
        Some((free, generation, start))
    }

    fn index(&self, group: usize, channel: u8) -> Option<usize> {
        let c = usize::from(channel);
        (c < CHANNELS && group < self.group_gain.len()).then_some(group * CHANNELS + c)
    }

    /// The instrument a channel plays.
    pub fn instrument(&self, group: usize, channel: u8) -> Option<&Arc<Instrument>> {
        self.instruments.get(self.index(group, channel)?)?.as_ref()
    }

    pub fn channel(&self, group: usize, channel: u8) -> Option<&ChannelState> {
        self.channels.get(self.index(group, channel)?)
    }

    /// Gives a channel its instrument; returns the previous one for the
    /// caller to drop off the audio thread. Sounding voices keep playing
    /// the instrument they started with.
    pub fn set_instrument(
        &mut self,
        group: usize,
        channel: u8,
        instrument: Option<Arc<Instrument>>,
    ) -> Option<Arc<Instrument>> {
        let i = self.index(group, channel)?;
        let same = match (self.instruments.get(i), &instrument) {
            (Some(Some(old)), Some(new)) => Arc::ptr_eq(old, new),
            _ => false,
        };
        if let Some(k) = self.keys.get_mut(i) {
            // Held keys belong to the old sound: no release samples from
            // the new one.
            if !same {
                k.vel = [0; 128];
                k.pending = [0; 128];
            }
            k.switch = instrument
                .as_ref()
                .and_then(|x| x.keyswitch)
                .and_then(|s| s.default);
        }
        let slot = self.instruments.get_mut(i)?;
        std::mem::replace(slot, instrument)
    }

    /// The gain of one channel, on top of its group's; a bad value
    /// silences it.
    pub fn set_channel_gain(&mut self, group: usize, channel: u8, gain: f32) {
        if let Some(i) = self.index(group, channel)
            && let Some(g) = self.channel_gain.get_mut(i)
        {
            *g = if gain.is_finite() { gain.max(0.0) } else { 0.0 };
        }
    }

    /// A group's gain.
    pub fn group_gain(&self, group: usize) -> f32 {
        self.group_gain.get(group).copied().unwrap_or(1.0)
    }

    pub fn set_group_gain(&mut self, group: usize, gain: f32) {
        if let Some(g) = self.group_gain.get_mut(group) {
            *g = if gain.is_finite() { gain.max(0.0) } else { 0.0 };
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices
            .iter()
            .chain(&self.fading)
            .filter(|v| v.is_active())
            .count()
    }

    /// The (group, channel, key) of every voice that is not fading out.
    pub fn sounding(&self) -> impl Iterator<Item = (usize, u8, u8)> + '_ {
        self.voices
            .iter()
            .filter(|v| v.is_active() && !v.is_fading())
            .map(|v| (v.group, v.channel, v.key))
    }

    /// The (group, channel, key) of every voice whose key is still down.
    pub fn held(&self) -> impl Iterator<Item = (usize, u8, u8)> + '_ {
        self.voices
            .iter()
            .filter(|v| v.is_active() && !v.is_fading() && !v.key_up)
            .map(|v| (v.group, v.channel, v.key))
    }

    /// The (key, region index) of every voice that is not fading out.
    pub fn sounding_regions(&self) -> impl Iterator<Item = (u8, usize)> + '_ {
        self.voices
            .iter()
            .filter(|v| v.is_active() && !v.is_fading())
            .map(|v| (v.key, v.region_index()))
    }

    /// Instruments whose voices ended; drop them off the audio thread.
    pub fn drain_retired(&mut self) -> std::vec::Drain<'_, Arc<Instrument>> {
        self.retired.drain(..)
    }

    /// Hands retired instruments to `push` until it refuses one: that one
    /// and the rest stay for the next call. Real-time safe (the list never
    /// reallocates), for a render whose garbage queue may be full.
    pub fn retire_into(
        &mut self,
        push: &mut dyn FnMut(Arc<Instrument>) -> Result<(), Arc<Instrument>>,
    ) {
        while let Some(inst) = self.retired.pop() {
            if let Err(back) = push(inst) {
                self.retired.push(back);
                return;
            }
        }
    }

    /// Takes an instrument the caller must not drop on this thread into
    /// the retire list (it leaves with the next [`Self::retire_into`]).
    pub fn keep(&mut self, inst: Arc<Instrument>) {
        retire(&mut self.retired, &mut self.retire_overflows, inst);
    }

    /// Instruments a full retire list had to drop, on the audio thread:
    /// a sign that the caller does not hand the list off often enough.
    pub fn retire_overflows(&self) -> u64 {
        self.retire_overflows
    }

    /// Moves the notes sounding for `from` on a channel to `to` without a
    /// new attack: their pitch follows, and the key is `to` from now on
    /// (a note-off for `to` ends them, one for `from` does nothing).
    pub fn shift_note(&mut self, group: usize, ch: u8, from: u8, to: u8) {
        self.shift_notes(group, ch, &[(from, to)]);
    }

    /// [`Self::shift_note`] for several keys at once: every voice moves by
    /// the key it had before any of them, so chains (60→64, 64→68) and
    /// swaps keep their notes apart. A repeated `from` uses its first pair.
    pub fn shift_notes(&mut self, group: usize, ch: u8, pairs: &[(u8, u8)]) {
        let Some(i) = self.index(group, ch) else {
            return;
        };
        let mut map: [Option<u8>; 128] = [None; 128];
        for &(from, to) in pairs {
            if let Some(slot) = map.get_mut(usize::from(from.min(127)))
                && slot.is_none()
            {
                *slot = Some(to.min(127));
            }
        }
        if let Some(keys) = self.keys.get_mut(i) {
            let (vel, since) = (keys.vel, keys.since);
            for (from, to) in map.iter().enumerate() {
                if to.is_some()
                    && let Some(v) = keys.vel.get_mut(from)
                {
                    *v = 0;
                }
            }
            for (from, to) in map.iter().enumerate() {
                let Some(to) = to else {
                    continue;
                };
                let t = usize::from(*to);
                if let (Some(v), Some(s), Some(ov), Some(os)) = (
                    keys.vel.get_mut(t),
                    keys.since.get_mut(t),
                    vel.get(from),
                    since.get(from),
                ) {
                    // A key that is also a target keeps the note moved in.
                    if *ov != 0 || *v == 0 {
                        (*v, *s) = (*ov, *os);
                    }
                }
            }
        }
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.is_active() && v.group == group && v.channel == ch && !v.key_up)
        {
            if let Some(Some(to)) = map.get(usize::from(v.key)) {
                v.shift(*to);
            }
        }
    }

    /// Applies a channel message to group `group`.
    pub fn handle(&mut self, group: usize, msg: &MidiMessage) -> Option<SynthEvent> {
        let ch = msg_channel(msg);
        let i = self.index(group, ch)?;
        if self.plays_organ(group, ch)
            && let Some((organ, _)) = self.organs.get_mut(usize::from(ch))
        {
            match *msg {
                MidiMessage::NoteOn { key, vel, .. } if vel > 0 => {
                    organ.note_on(key);
                    return None;
                }
                MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                    organ.note_off(key);
                    return None;
                }
                MidiMessage::ControlChange { cc: 123, .. } => organ.all_off(),
                MidiMessage::ControlChange { cc: 120, .. } => organ.silence(),
                _ => {}
            }
        }
        match *msg {
            MidiMessage::NoteOn { key, vel, .. } if vel > 0 => {
                self.note_on(group, ch, i, key, vel);
                None
            }
            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                self.note_off(group, ch, i, Some(key));
                None
            }
            _ => {
                let state = self.channels.get_mut(i)?;
                let change = state.apply(msg);
                let (bank, program, damper, sostenuto) = (
                    state.bank(),
                    state.program(),
                    state.damper(),
                    state.sostenuto(),
                );
                match change {
                    ChannelChange::Program => {
                        return Some(SynthEvent::ProgramChange {
                            group,
                            channel: ch,
                            bank,
                            program,
                        });
                    }
                    ChannelChange::NotesOff => self.note_off(group, ch, i, None),
                    ChannelChange::SoundOff => {
                        if group == 0
                            && let Some(slot) = self.inserts.get_mut(usize::from(ch))
                        {
                            slot.fx.silence();
                        }
                        if let Some(k) = self.keys.get_mut(i) {
                            k.vel = [0; 128];
                            k.pending = [0; 128];
                        }
                        let fade = self.steal_fade;
                        for v in self
                            .voices
                            .iter_mut()
                            .filter(|v| v.group == group && v.channel == ch)
                        {
                            v.fade_out(fade);
                        }
                    }
                    ChannelChange::Damper if damper < DAMPER_HOLD => {
                        self.release_held(group, ch, damper, sostenuto);
                    }
                    ChannelChange::Sostenuto if sostenuto => {
                        for v in self.voices.iter_mut().filter(|v| {
                            v.is_active() && v.group == group && v.channel == ch && !v.key_up
                        }) {
                            v.sostenuto = true;
                        }
                    }
                    ChannelChange::Sostenuto => self.release_held(group, ch, damper, false),
                    ChannelChange::ResetControllers => self.release_held(group, ch, 0, false),
                    _ => {}
                }
                None
            }
        }
    }

    /// The release-time factor of a damper value (half pedal, R4).
    fn damper_scale(damper: u8) -> f32 {
        1.0 + 8.0 * f32::from(damper.min(DAMPER_HOLD)) / 64.0
    }

    /// Lets go the held notes of a channel the pedals no longer hold, and
    /// starts the release regions that waited for the damper.
    fn release_held(&mut self, group: usize, ch: u8, damper: u8, sostenuto: bool) {
        if damper < DAMPER_HOLD
            && let Some(i) = self.index(group, ch)
        {
            for key in 0..128u8 {
                let k = usize::from(key);
                let Some(keys) = self.keys.get_mut(i) else {
                    break;
                };
                let vel = keys.pending.get(k).copied().unwrap_or(0);
                if vel == 0 {
                    continue;
                }
                if let Some(p) = keys.pending.get_mut(k) {
                    *p = 0;
                }
                let since = keys.since.get(k).copied().unwrap_or(0);
                let up = keys.up_at.get(k).copied().unwrap_or(since);
                let held = up.saturating_sub(since) as f32 / self.rate;
                self.fire_release(group, ch, i, key, vel, held, Fire::Waiting);
            }
        }
        let scale = Self::damper_scale(damper);
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.is_active() && v.group == group && v.channel == ch)
        {
            if !sostenuto {
                v.sostenuto = false;
            }
            if v.key_up && v.held && !v.sostenuto && damper < DAMPER_HOLD {
                v.release(scale);
            }
        }
    }

    fn note_off(&mut self, group: usize, ch: u8, i: usize, key: Option<u8>) {
        let Some(state) = self.channels.get(i) else {
            return;
        };
        let (damper, sostenuto) = (state.damper(), state.sostenuto());
        match key {
            Some(k) => self.release_trigger(group, ch, i, k, damper >= DAMPER_HOLD),
            None => {
                if let Some(keys) = self.keys.get_mut(i) {
                    keys.vel = [0; 128];
                    keys.pending = [0; 128];
                }
            }
        }
        for v in self.voices.iter_mut().filter(|v| {
            v.is_active()
                && v.group == group
                && v.channel == ch
                && !v.key_up
                && key.is_none_or(|k| v.key == k)
        }) {
            if damper >= DAMPER_HOLD || (sostenuto && v.sostenuto) {
                v.key_up = true;
                v.held = true;
            } else {
                v.release(Self::damper_scale(damper));
            }
        }
    }

    /// A key that had a note-on went up: starts its release regions, or,
    /// under the damper (`wait`), keeps them for when it lifts.
    fn release_trigger(&mut self, group: usize, ch: u8, i: usize, key: u8, wait: bool) {
        let clock = self.clock;
        let Some(keys) = self.keys.get_mut(i) else {
            return;
        };
        let k = usize::from(key.min(127));
        let vel = keys.vel.get(k).copied().unwrap_or(0);
        if vel == 0 {
            return;
        }
        let since = keys.since.get(k).copied().unwrap_or(clock);
        if let Some(v) = keys.vel.get_mut(k) {
            *v = 0;
        }
        let held = clock.saturating_sub(since) as f32 / self.rate;
        if wait {
            if let (Some(p), Some(u)) = (keys.pending.get_mut(k), keys.up_at.get_mut(k)) {
                *p = vel;
                *u = clock;
            }
            // Regions gated on the damper handle the pedal themselves:
            // judged now, at key-up.
            self.fire_release(group, ch, i, key, vel, held, Fire::DamperGated);
            return;
        }
        self.fire_release(group, ch, i, key, vel, held, Fire::All);
    }

    /// Starts the release regions of `key` that `fire` selects, struck at
    /// `vel` and held `held` seconds.
    #[allow(clippy::too_many_arguments)]
    fn fire_release(
        &mut self,
        group: usize,
        ch: u8,
        i: usize,
        key: u8,
        vel: u8,
        held: f32,
        fire: Fire,
    ) {
        let Some(Some(inst)) = self.instruments.get(i).cloned() else {
            return;
        };
        let switch = self.keys.get(i).and_then(|k| k.switch);
        let r = self.next_random();
        let first = self.age;
        let state = self.channels.get(i).copied().unwrap_or_default();
        // At most a pool's worth of layers per note: more would only
        // steal this note's own voices.
        let mut started = 0;
        for (region, reg) in inst.matching(key, vel) {
            if started >= self.voices.len() {
                break;
            }
            let gated = reg.cc_ranges.iter().any(|&(n, _, _)| n == DAMPER_CC);
            let selected = match fire {
                Fire::All => true,
                Fire::DamperGated => gated,
                Fire::Waiting => !gated,
            };
            if reg.trigger != Trigger::Release
                || !selected
                || !rand_ok(reg.rand, r)
                || !switch_ok(reg.sw_last, switch)
                || !cc_ok(&reg.cc_ranges, &state)
            {
                continue;
            }
            let decay = 10f32.powf(-reg.rt_decay_db.max(0.0) * held / 20.0);
            if let Some(v) = self.start_region(group, ch, i, &inst, region, key, vel, decay, first)
            {
                started += 1;
                // No note-off will come for it: play the sample out.
                v.play_as_one_shot();
            }
        }
    }

    fn next_random(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    fn note_on(&mut self, group: usize, ch: u8, i: usize, key: u8, vel: u8) {
        let Some(Some(inst)) = self.instruments.get(i).cloned() else {
            return;
        };
        let clock = self.clock;
        let is_switch = inst.keyswitch.is_some_and(|s| (s.lo..=s.hi).contains(&key));
        let Some(keys) = self.keys.get_mut(i) else {
            return;
        };
        if is_switch {
            keys.switch = Some(key);
        }
        let k = usize::from(key.min(127));
        // Struck again: the earlier strike's release no longer waits.
        if let Some(p) = keys.pending.get_mut(k) {
            *p = 0;
        }
        // Other keys of the channel down, for first and legato regions.
        let others = keys.vel.iter().enumerate().any(|(j, v)| *v > 0 && j != k);
        if let (Some(v), Some(t)) = (keys.vel.get_mut(k), keys.since.get_mut(k)) {
            *v = vel;
            *t = clock;
        }
        let seq = keys.seq;
        keys.seq = keys.seq.wrapping_add(1);
        let switch = keys.switch;
        let r = self.next_random();
        // Voices newer than this belong to this note: its own layers.
        let first = self.age;
        let state = self.channels.get(i).copied().unwrap_or_default();
        // At most a pool's worth of layers per note: more would only
        // steal this note's own voices.
        let mut started = 0;
        for (region, reg) in inst.matching(key, vel) {
            if started >= self.voices.len() {
                break;
            }
            let (len, pos) = reg.seq;
            let seq_ok = len <= 1 || seq % len + 1 == pos;
            let trigger_ok = match reg.trigger {
                Trigger::Attack => true,
                Trigger::First => !others,
                Trigger::Legato => others,
                Trigger::Release => false,
            };
            if !trigger_ok
                || !seq_ok
                || !cc_ok(&reg.cc_ranges, &state)
                || !rand_ok(reg.rand, r)
                || !switch_ok(reg.sw_last, switch)
            {
                continue;
            }
            if self
                .start_region(group, ch, i, &inst, region, key, vel, 1.0, first)
                .is_some()
            {
                started += 1;
            }
        }
    }

    /// Starts one region: chokes what its group turns off, takes a slot.
    #[allow(clippy::too_many_arguments)]
    fn start_region(
        &mut self,
        group: usize,
        ch: u8,
        i: usize,
        inst: &Arc<Instrument>,
        region: usize,
        key: u8,
        vel: u8,
        gain: f32,
        first: u64,
    ) -> Option<&mut Voice> {
        let r = inst.regions.get(region)?;
        if r.group != 0 {
            let fade = self.steal_fade;
            for v in self.voices.iter_mut().filter(|v| {
                v.is_active()
                    && v.age <= first
                    && v.group == group
                    && v.channel == ch
                    && v.off_by() == r.group
            }) {
                v.choke(fade);
            }
        }
        if let Some(n) = r.polyphony {
            self.limit(group, ch, r.group, None, n);
        }
        if let Some(n) = r.note_polyphony {
            self.limit(group, ch, r.group, Some(key), n);
        }
        let soft = self.channels.get(i).is_some_and(ChannelState::soft);
        let params = StartParams {
            out_rate: self.rate,
            gain: gain * if soft { SOFT_GAIN } else { 1.0 },
        };
        let slot = self.free_slot(first);
        let ring = self.claim_ring(slot, inst, region);
        let v = self.voices.get_mut(slot)?;
        if let Some(old) = v.start(inst, region, key, vel, params) {
            retire(&mut self.retired, &mut self.retire_overflows, old);
        }
        v.ring = ring;
        v.group = group;
        v.channel = ch;
        self.age += 1;
        v.age = self.age;
        Some(v)
    }

    /// Fades the oldest voices of region group `region_group` on the channel
    /// (of `key` only, when given) until fewer than `max` sound, leaving
    /// room for one more.
    fn limit(&mut self, group: usize, ch: u8, region_group: u32, key: Option<u8>, max: u32) {
        let fade = self.steal_fade;
        loop {
            let mine = |v: &&mut Voice| {
                v.is_active()
                    && !v.is_fading()
                    && v.group == group
                    && v.channel == ch
                    && v.region_group() == region_group
                    && key.is_none_or(|k| v.key == k)
            };
            let count = self.voices.iter_mut().filter(mine).count();
            if count < max as usize {
                return;
            }
            match self.voices.iter_mut().filter(mine).min_by_key(|v| v.age) {
                Some(v) => v.fade_out(fade.max(1)),
                None => return,
            }
        }
    }

    /// A slot for a new voice: a free one, else a stolen one moved to a
    /// fade slot. Voices newer than `first` (this note's other layers) are
    /// stolen only when nothing else is left.
    fn free_slot(&mut self, first: u64) -> usize {
        if let Some(i) = self.voices.iter().position(|v| !v.is_active()) {
            return i;
        }
        // Oldest released (or fading) voice, else the quietest, else the
        // oldest.
        let released = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.age <= first && (v.is_fading() || v.is_released()))
            .min_by_key(|(_, v)| v.age)
            .map(|(i, _)| i);
        let quietest = |older: bool| {
            self.voices
                .iter()
                .enumerate()
                .filter(|(_, v)| !older || v.age <= first)
                .min_by(|(_, a), (_, b)| {
                    a.steal_level()
                        .total_cmp(&b.steal_level())
                        .then(a.age.cmp(&b.age))
                })
                .map(|(i, _)| i)
        };
        let victim = released
            .or_else(|| quietest(true))
            .or_else(|| quietest(false))
            .unwrap_or(0);
        let fade = self.steal_fade;
        // A free fade slot, else the one closest to the end of its fade.
        let slot = self.fading.iter().position(|v| !v.is_active()).or_else(|| {
            self.fading
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| v.fade_left())
                .map(|(j, _)| j)
        });
        match slot {
            Some(j) if fade > 0 => {
                if let (Some(a), Some(b)) = (self.voices.get_mut(victim), self.fading.get_mut(j)) {
                    // The fade slot's old voice lands in `victim`, which the
                    // caller restarts after retiring its instrument.
                    std::mem::swap(a, b);
                    b.fade_out(fade);
                }
            }
            _ => {
                if let Some(v) = self.voices.get_mut(victim) {
                    v.fade_out(0);
                }
            }
        }
        victim
    }

    /// Adds `frames` frames of every voice into `buses`, from `start`.
    pub fn render(&mut self, buses: &mut Buses, start: usize, frames: usize) {
        let end = start.saturating_add(frames);
        let [dl, dr] = &mut buses.dry;
        let [rl, rr] = &mut buses.reverb;
        let [cl, cr] = &mut buses.chorus;
        let (Some(dl), Some(dr), Some(rl), Some(rr), Some(cl), Some(cr)) = (
            dl.get_mut(start..end),
            dr.get_mut(start..end),
            rl.get_mut(start..end),
            rr.get_mut(start..end),
            cl.get_mut(start..end),
            cr.get_mut(start..end),
        ) else {
            return;
        };
        self.clock = self.clock.wrapping_add(frames as u64);
        let Synth {
            voices,
            fading,
            channels,
            group_gain,
            channel_gain,
            retired,
            retire_overflows,
            steal_fade,
            tail_limit,
            rings,
            inserts,
            organs,
            organ_buf,
            rotary_fast,
            ..
        } = self;
        for slot in inserts.iter_mut().filter(|s| s.fx.is_active()) {
            slot.clear(frames);
        }
        for v in voices.iter_mut().chain(fading.iter_mut()) {
            if !v.is_active() {
                continue;
            }
            if v.is_released() && v.release_frames > *tail_limit {
                v.fade_out(*steal_fade);
            }
            let ci = v.group * CHANNELS + usize::from(v.channel);
            let mut mods = channels.get(ci).map(ChannelState::mods).unwrap_or_default();
            mods.gain *= group_gain.get(v.group).copied().unwrap_or(1.0)
                * channel_gain.get(ci).copied().unwrap_or(1.0);
            let slot = if v.group == 0 {
                inserts
                    .get_mut(usize::from(v.channel))
                    .filter(|s| s.fx.is_active())
            } else {
                None
            };
            let mut bus = match slot.and_then(|s| s.slices(frames)) {
                Some(b) => b,
                None => BusSlices {
                    dry: [&mut *dl, &mut *dr],
                    reverb: [&mut *rl, &mut *rr],
                    chorus: [&mut *cl, &mut *cr],
                },
            };
            v.render_streamed(&mut bus, &mods, rings.as_deref());
            if !v.is_active()
                && let Some(old) = v.take_instrument()
            {
                retire(retired, retire_overflows, old);
            }
        }
        // The organs, at their channels' levels, into the insert or the
        // buses as the voices go.
        for (ch, (organ, _)) in organs.iter_mut().enumerate() {
            if !organ.is_active() {
                continue;
            }
            let Some(buf) = organ_buf.get_mut(..frames) else {
                continue;
            };
            organ.render(buf);
            let mut mods = channels.get(ch).map(ChannelState::mods).unwrap_or_default();
            mods.gain *= group_gain.first().copied().unwrap_or(1.0)
                * channel_gain.get(ch).copied().unwrap_or(1.0);
            let angle = (mods.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
            let (gl, gr) = (angle.cos() * mods.gain, angle.sin() * mods.gain);
            let slot = inserts.get_mut(ch).filter(|s| s.fx.is_active());
            let sends: [([&mut [f32]; 2], f32); 3] = match slot {
                Some(slot) => {
                    let [sl, sr] = &mut slot.dry;
                    let (Some(sl), Some(sr)) = (sl.get_mut(..frames), sr.get_mut(..frames)) else {
                        continue;
                    };
                    [
                        ([sl, sr], 1.0),
                        ([&mut [], &mut []], 0.0),
                        ([&mut [], &mut []], 0.0),
                    ]
                }
                None => [
                    ([&mut *dl, &mut *dr], 1.0),
                    ([&mut *rl, &mut *rr], mods.reverb),
                    ([&mut *cl, &mut *cr], mods.chorus),
                ],
            };
            for ([bl, br], send) in sends {
                if send <= 0.0 {
                    continue;
                }
                for ((l, r), x) in bl.iter_mut().zip(br.iter_mut()).zip(buf.iter()) {
                    *l += x * gl * send;
                    *r += x * gr * send;
                }
            }
        }
        for (ch, slot) in inserts.iter_mut().enumerate() {
            if !slot.fx.is_active() {
                continue;
            }
            let state = channels.get(ch);
            let mods = state.map(ChannelState::mods).unwrap_or_default();
            let fast = *rotary_fast || state.is_some_and(|c| c.controller(1) >= 64);
            let [sl, sr] = &mut slot.dry;
            let (Some(sl), Some(sr)) = (sl.get_mut(..frames), sr.get_mut(..frames)) else {
                continue;
            };
            slot.fx.process(sl, sr, fast);
            for (bus, gain) in [
                ([&mut *dl, &mut *dr], 1.0),
                ([&mut *rl, &mut *rr], mods.reverb),
                ([&mut *cl, &mut *cr], mods.chorus),
            ] {
                if gain <= 0.0 {
                    continue;
                }
                let [bl, br] = bus;
                for (o, x) in bl.iter_mut().zip(sl.iter()) {
                    *o += x * gain;
                }
                for (o, x) in br.iter_mut().zip(sr.iter()) {
                    *o += x * gain;
                }
            }
        }
    }
}

/// One insert effect with the buffers its channel's voices render into.
struct InsertSlot {
    fx: Insert,
    dry: [Vec<f32>; 2],
    /// The voices' own sends, unused: the channel's levels apply after
    /// the effect.
    reverb: [Vec<f32>; 2],
    chorus: [Vec<f32>; 2],
}

impl InsertSlot {
    fn new(rate: u32, max_block: usize) -> InsertSlot {
        let buf = || [vec![0.0; max_block], vec![0.0; max_block]];
        InsertSlot {
            fx: Insert::new(rate, max_block),
            dry: buf(),
            reverb: buf(),
            chorus: buf(),
        }
    }

    fn clear(&mut self, frames: usize) {
        for b in self
            .dry
            .iter_mut()
            .chain(&mut self.reverb)
            .chain(&mut self.chorus)
        {
            if let Some(b) = b.get_mut(..frames) {
                b.fill(0.0);
            }
        }
    }

    fn slices(&mut self, frames: usize) -> Option<BusSlices<'_>> {
        let [dl, dr] = &mut self.dry;
        let [rl, rr] = &mut self.reverb;
        let [cl, cr] = &mut self.chorus;
        Some(BusSlices {
            dry: [dl.get_mut(..frames)?, dr.get_mut(..frames)?],
            reverb: [rl.get_mut(..frames)?, rr.get_mut(..frames)?],
            chorus: [cl.get_mut(..frames)?, cr.get_mut(..frames)?],
        })
    }
}

/// A region's random range holds `r` (`hi = 1` includes 1).
fn rand_ok((lo, hi): (f32, f32), r: f32) -> bool {
    r >= lo && (r < hi || hi >= 1.0)
}

/// The damper pedal's controller.
const DAMPER_CC: u8 = 64;

/// Which release regions of a key to start.
#[derive(Clone, Copy)]
enum Fire {
    /// Every one: the key went up with the damper up.
    All,
    /// Those gated on the damper (`loccN`/`hiccN` with N = 64): at key-up
    /// under the damper.
    DamperGated,
    /// The others, which waited for the damper to lift.
    Waiting,
}

/// Every controller condition of a region holds on the channel.
fn cc_ok(ranges: &[(u8, u8, u8)], state: &ChannelState) -> bool {
    ranges
        .iter()
        .all(|&(n, lo, hi)| (lo..=hi).contains(&state.controller(n)))
}

/// A region's key-switch condition holds for the channel's last switch.
fn switch_ok(need: Option<u8>, last: Option<u8>) -> bool {
    need.is_none() || need == last
}

/// Keeps `old` for the caller to drop. An instrument already listed is
/// dropped here, which only lowers its count (the list holds it). With no
/// room left (the caller never drains) it is dropped here too, which frees
/// it on the audio thread if it was the last reference: the engine drains
/// the list every block.
fn retire(retired: &mut Vec<Arc<Instrument>>, overflows: &mut u64, old: Arc<Instrument>) {
    if retired.iter().any(|r| Arc::ptr_eq(r, &old)) {
        return;
    }
    if retired.len() < retired.capacity() {
        retired.push(old);
    } else {
        // Dropped here: freed on this thread if it was the last owner.
        *overflows = overflows.saturating_add(1);
    }
}

fn msg_channel(msg: &MidiMessage) -> u8 {
    match *msg {
        MidiMessage::NoteOff { ch, .. }
        | MidiMessage::NoteOn { ch, .. }
        | MidiMessage::PolyPressure { ch, .. }
        | MidiMessage::ControlChange { ch, .. }
        | MidiMessage::ProgramChange { ch, .. }
        | MidiMessage::ChannelPressure { ch, .. }
        | MidiMessage::PitchBend { ch, .. } => ch & 0x0F,
    }
}
