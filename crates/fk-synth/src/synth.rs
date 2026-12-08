//! The synth (spec §4.2, §4.4): a fixed voice pool playing the
//! instruments of `groups × 16` MIDI channels into stereo dry, reverb and
//! chorus buses. Everything after `Synth::new` is allocation-free.

use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::config::Config;

use crate::channel::{ChannelChange, ChannelState};
use crate::instrument::Instrument;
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

pub struct Synth {
    rate: f32,
    voices: Vec<Voice>,
    /// Stolen voices fading out.
    fading: Vec<Voice>,
    channels: Vec<ChannelState>,
    instruments: Vec<Option<Arc<Instrument>>>,
    group_gain: Vec<f32>,
    /// Instruments taken from ended voices, dropped by the caller.
    retired: Vec<Arc<Instrument>>,
    age: u64,
    steal_fade: u32,
    tail_limit: u64,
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
            voices: vec![Voice::default(); voices],
            fading: vec![Voice::default(); fades],
            channels: vec![ChannelState::default(); channels],
            instruments: vec![None; channels],
            group_gain: vec![1.0; s.groups],
            retired: Vec::with_capacity(voices + fades),
            age: 0,
            steal_fade: ms_to_frames(s.steal_fade_ms),
            tail_limit: u64::from(s.release_tail_limit_ms) * u64::from(s.sample_rate) / 1000,
        }
    }

    fn index(&self, group: usize, channel: u8) -> Option<usize> {
        let c = usize::from(channel);
        (c < CHANNELS && group < self.group_gain.len()).then_some(group * CHANNELS + c)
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
        let slot = self.instruments.get_mut(i)?;
        std::mem::replace(slot, instrument)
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

    /// Instruments whose voices ended; drop them off the audio thread.
    pub fn drain_retired(&mut self) -> std::vec::Drain<'_, Arc<Instrument>> {
        self.retired.drain(..)
    }

    /// Applies a channel message to group `group`.
    pub fn handle(&mut self, group: usize, msg: &MidiMessage) -> Option<SynthEvent> {
        let ch = msg_channel(msg);
        let i = self.index(group, ch)?;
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

    /// Lets go the held notes of a channel the pedals no longer hold.
    fn release_held(&mut self, group: usize, ch: u8, damper: u8, sostenuto: bool) {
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

    fn note_on(&mut self, group: usize, ch: u8, i: usize, key: u8, vel: u8) {
        let Some(Some(inst)) = self.instruments.get(i).cloned() else {
            return;
        };
        let soft = self.channels.get(i).is_some_and(ChannelState::soft);
        let params = StartParams {
            out_rate: self.rate,
            gain: if soft { SOFT_GAIN } else { 1.0 },
        };
        // Voices newer than this belong to this note: its own layers.
        let first = self.age;
        for (region, r) in inst.matching(key, vel) {
            if r.exclusive_class != 0 {
                let fade = self.steal_fade;
                for v in self.voices.iter_mut().filter(|v| {
                    v.is_active()
                        && v.age <= first
                        && v.group == group
                        && v.channel == ch
                        && v.exclusive_class() == r.exclusive_class
                }) {
                    v.fade_out(fade);
                }
            }
            let slot = self.free_slot(first);
            let Some(v) = self.voices.get_mut(slot) else {
                continue;
            };
            if let Some(old) = v.take_instrument() {
                retire(&mut self.retired, old);
            }
            v.start(&inst, region, key, vel, params);
            v.group = group;
            v.channel = ch;
            self.age += 1;
            v.age = self.age;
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
        let Synth {
            voices,
            fading,
            channels,
            group_gain,
            retired,
            steal_fade,
            tail_limit,
            ..
        } = self;
        for v in voices.iter_mut().chain(fading.iter_mut()) {
            if !v.is_active() {
                continue;
            }
            if v.is_released() && v.release_frames > *tail_limit {
                v.fade_out(*steal_fade);
            }
            let ci = v.group * CHANNELS + usize::from(v.channel);
            let mut mods = channels.get(ci).map(ChannelState::mods).unwrap_or_default();
            mods.gain *= group_gain.get(v.group).copied().unwrap_or(1.0);
            let mut bus = BusSlices {
                dry: [&mut *dl, &mut *dr],
                reverb: [&mut *rl, &mut *rr],
                chorus: [&mut *cl, &mut *cr],
            };
            v.render(&mut bus, &mods);
            if !v.is_active()
                && let Some(old) = v.take_instrument()
            {
                retire(retired, old);
            }
        }
    }
}

/// Keeps `old` for the caller to drop. An instrument already listed is
/// dropped here, which only lowers its count (the list holds it). With no
/// room left (the caller never drains) it is dropped here too, which frees
/// it on the audio thread if it was the last reference: the engine drains
/// the list every block.
fn retire(retired: &mut Vec<Arc<Instrument>>, old: Arc<Instrument>) {
    if retired.iter().any(|r| Arc::ptr_eq(r, &old)) {
        return;
    }
    if retired.len() < retired.capacity() {
        retired.push(old);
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
