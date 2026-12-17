//! A Standard MIDI File made ready to play (Phase 3 design §3.1): every
//! channel event of every track in one tick-sorted array, the tempo and
//! meter maps, and what each channel starts with. Total: any [`Smf`] gives a
//! song.

use crate::message::MidiMessage;
use crate::smf::{Division, EventKind, MetaEvent, Smf};

/// The tempo when a file names none: 120 BPM.
const DEFAULT_US_PER_QUARTER: u32 = 500_000;
/// Ticks counted as a quarter for bars and beats under an SMPTE time base.
const SMPTE_QUARTER: u64 = 480;

/// Events between two chase checkpoints: a seek replays at most this
/// many.
pub const CHASE_STRIDE: usize = 1024;

/// A channel event at an absolute tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SongEvent {
    pub tick: u64,
    pub msg: MidiMessage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TempoChange {
    pub tick: u64,
    pub us_per_quarter: u32,
}

/// A time signature from `tick`, which starts bar `bar` (from 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeterChange {
    pub tick: u64,
    pub bar: u32,
    pub num: u8,
    pub den: u8,
}

/// What a channel holds: whether it plays notes, and the bank (MSB · 128 +
/// LSB) and program in force at its first note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChannelInfo {
    pub has_notes: bool,
    pub bank: u16,
    pub program: u8,
}

/// How ticks become time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timebase {
    /// Ticks per quarter note; the tempo map gives the quarter's length.
    Quarter(u16),
    /// SMPTE: a fixed number of ticks per second; tempo events do not
    /// apply.
    Seconds(u32),
}

/// A key signature: sharps (positive) or flats (negative), and the mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyChange {
    pub tick: u64,
    /// −7..=7.
    pub fifths: i8,
    pub minor: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub timebase: Timebase,
    pub events: Vec<SongEvent>,
    /// Never empty; the first change is at tick 0.
    pub tempos: Vec<TempoChange>,
    /// Never empty; the first change is at tick 0, bar 0.
    pub meters: Vec<MeterChange>,
    /// The last tick of any track event, end of track included.
    pub length: u64,
    pub channels: [ChannelInfo; 16],
    /// The key signatures, in tick order; empty when the file gives none.
    pub keys: Vec<KeyChange>,
    /// The chase state before event `k · CHASE_STRIDE`, for each `k`.
    checkpoints: Vec<Chase>,
}

/// Within each tick, a note-off that ends a note started at an earlier
/// tick comes first (a key ending and starting again at one tick, from two
/// tracks); a note started and ended at one tick keeps its order.
fn closing_offs_first(events: &mut [SongEvent]) {
    let mut open = vec![0u32; 16 * 128];
    let slot = |m: &MidiMessage| match *m {
        MidiMessage::NoteOn { ch, key, .. } | MidiMessage::NoteOff { ch, key, .. } => {
            Some(usize::from(ch & 15) * 128 + usize::from(key & 127))
        }
        _ => None,
    };
    let mut start = 0;
    while start < events.len() {
        let tick = events.get(start).map_or(0, |e| e.tick);
        let end = start
            + events
                .get(start..)
                .map_or(0, |rest| rest.iter().take_while(|e| e.tick == tick).count());
        if let Some(group) = events.get_mut(start..end) {
            // How many notes of each key were open before this tick.
            let mut closing = vec![false; group.len()];
            let mut left = open.clone();
            for (e, c) in group.iter().zip(closing.iter_mut()) {
                if is_note_off(&e.msg)
                    && let Some(n) = slot(&e.msg).and_then(|i| left.get_mut(i))
                    && *n > 0
                {
                    *n -= 1;
                    *c = true;
                }
            }
            let mut ordered: Vec<SongEvent> = Vec::with_capacity(group.len());
            ordered.extend(
                group
                    .iter()
                    .zip(&closing)
                    .filter(|(_, c)| **c)
                    .map(|(e, _)| *e),
            );
            ordered.extend(
                group
                    .iter()
                    .zip(&closing)
                    .filter(|(_, c)| !**c)
                    .map(|(e, _)| *e),
            );
            group.copy_from_slice(&ordered);
            for e in group.iter() {
                if let Some(n) = slot(&e.msg).and_then(|i| open.get_mut(i)) {
                    if is_note_off(&e.msg) {
                        *n = n.saturating_sub(1);
                    } else if matches!(e.msg, MidiMessage::NoteOn { .. }) {
                        *n += 1;
                    }
                }
            }
        }
        start = end.max(start + 1);
    }
}

fn is_note_off(msg: &MidiMessage) -> bool {
    matches!(
        msg,
        MidiMessage::NoteOff { .. } | MidiMessage::NoteOn { vel: 0, .. }
    )
}

impl Song {
    pub fn from_smf(smf: &Smf) -> Song {
        let timebase = match smf.division {
            Division::TicksPerQuarter(t) => Timebase::Quarter(t.max(1)),
            Division::Smpte {
                fps,
                ticks_per_frame,
            } => Timebase::Seconds(
                (u32::from(fps.unsigned_abs()) * u32::from(ticks_per_frame)).max(1),
            ),
        };
        let mut events = Vec::new();
        let mut tempos = Vec::new();
        let mut meters = Vec::new();
        let mut keys = Vec::new();
        let mut length = 0;
        for track in &smf.tracks {
            for e in &track.events {
                length = length.max(e.tick);
                match &e.kind {
                    EventKind::Channel(msg) => events.push(SongEvent {
                        tick: e.tick,
                        msg: *msg,
                    }),
                    EventKind::Meta(MetaEvent::Tempo(us)) if *us > 0 => tempos.push(TempoChange {
                        tick: e.tick,
                        us_per_quarter: *us,
                    }),
                    EventKind::Meta(MetaEvent::TimeSignature {
                        num, denom_pow2, ..
                    }) if *num > 0 && *denom_pow2 <= 6 => {
                        meters.push((e.tick, *num, 1u8 << denom_pow2));
                    }
                    EventKind::Meta(MetaEvent::KeySignature { sharps, minor })
                        if (-7..=7).contains(sharps) =>
                    {
                        keys.push(KeyChange {
                            tick: e.tick,
                            fifths: *sharps,
                            minor: *minor,
                        });
                    }
                    _ => {}
                }
            }
        }
        // Stable: track order breaks ties.
        events.sort_by_key(|e| e.tick);
        closing_offs_first(&mut events);
        tempos.sort_by_key(|t| t.tick);
        // At one tick, the last tempo written wins.
        tempos.dedup_by(|later, earlier| {
            if later.tick == earlier.tick {
                *earlier = *later;
                true
            } else {
                false
            }
        });
        if tempos.first().is_none_or(|t| t.tick > 0) {
            tempos.insert(
                0,
                TempoChange {
                    tick: 0,
                    us_per_quarter: DEFAULT_US_PER_QUARTER,
                },
            );
        }
        meters.sort_by_key(|m| m.0);
        keys.sort_by_key(|k| k.tick);
        let quarter = match timebase {
            Timebase::Quarter(t) => u64::from(t),
            Timebase::Seconds(_) => SMPTE_QUARTER,
        };
        let meters = meter_map(&meters, quarter);
        let channels = channel_info(&events);
        let mut checkpoints = Vec::with_capacity(events.len() / CHASE_STRIDE + 1);
        let mut chase = Chase::default();
        for (i, e) in events.iter().enumerate() {
            if i % CHASE_STRIDE == 0 {
                checkpoints.push(chase.clone());
            }
            chase.apply(&e.msg);
        }
        Song {
            checkpoints,
            timebase,
            events,
            tempos,
            meters,
            length,
            channels,
            keys,
        }
    }

    fn quarter(&self) -> u64 {
        match self.timebase {
            Timebase::Quarter(t) => u64::from(t.max(1)),
            Timebase::Seconds(_) => SMPTE_QUARTER,
        }
    }

    /// The meter in force at bar `bar` (from 0).
    fn meter_of_bar(&self, bar: u32) -> MeterChange {
        let i = self.meters.partition_point(|m| m.bar <= bar);
        self.meters
            .get(i.saturating_sub(1))
            .copied()
            .unwrap_or(FOUR_FOUR)
    }

    fn meter_at(&self, tick: u64) -> MeterChange {
        let i = self.meters.partition_point(|m| m.tick <= tick);
        self.meters
            .get(i.saturating_sub(1))
            .copied()
            .unwrap_or(FOUR_FOUR)
    }

    /// The chase state at the checkpoint at or before event `index`, and
    /// that checkpoint's event index: applying the events from there to
    /// `index` gives the state before `index` (at most
    /// [`CHASE_STRIDE`] of them).
    pub fn chase_before(&self, index: usize) -> (usize, &Chase) {
        let index = index.min(self.events.len());
        let k = (index / CHASE_STRIDE).min(self.checkpoints.len().saturating_sub(1));
        match self.checkpoints.get(k) {
            Some(c) => (k * CHASE_STRIDE, c),
            None => (0, &EMPTY_CHASE),
        }
    }

    /// Bars in the song, at least 1.
    pub fn bars(&self) -> u32 {
        if self.length == 0 {
            return 1;
        }
        self.position(self.length - 1).0.max(1)
    }

    /// The first tick of bar `bar` (from 0).
    pub fn bar_start(&self, bar: u32) -> u64 {
        let m = self.meter_of_bar(bar);
        m.tick + u64::from(bar - m.bar) * bar_len(&m, self.quarter())
    }

    /// The beats in the bar at `tick`: its meter's numerator, at least 1.
    pub fn beats_at(&self, tick: u64) -> u8 {
        self.meter_at(tick).num.max(1)
    }

    /// The bar and beat (from 1) of `tick`.
    pub fn position(&self, tick: u64) -> (u32, u32) {
        let m = self.meter_at(tick);
        let q = self.quarter();
        let len = bar_len(&m, q);
        let within = tick - m.tick;
        let bar = u64::from(m.bar) + within / len;
        let beat = (within % len) / beat_len(&m, q);
        (
            u32::try_from(bar + 1).unwrap_or(u32::MAX),
            u32::try_from(beat + 1).unwrap_or(u32::MAX),
        )
    }

    /// Every (channel, bank, program) the song asks for: each program
    /// change with the bank then in force, and each channel's sound at its
    /// first note; sorted, once each.
    pub fn programs(&self) -> Vec<(u8, u16, u8)> {
        let mut banks = [(0u8, 0u8); 16];
        let mut out = Vec::new();
        for e in &self.events {
            match e.msg {
                MidiMessage::ControlChange { ch, cc: 0, value } => {
                    if let Some(b) = banks.get_mut(usize::from(ch)) {
                        b.0 = value;
                    }
                }
                MidiMessage::ControlChange { ch, cc: 32, value } => {
                    if let Some(b) = banks.get_mut(usize::from(ch)) {
                        b.1 = value;
                    }
                }
                MidiMessage::ProgramChange { ch, program } => {
                    let (msb, lsb) = banks.get(usize::from(ch)).copied().unwrap_or_default();
                    out.push((ch, bank_of(msb, lsb), program));
                }
                _ => {}
            }
        }
        for (ch, info) in (0u8..).zip(self.channels.iter()) {
            if info.has_notes {
                out.push((ch, info.bank, info.program));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

const FOUR_FOUR: MeterChange = MeterChange {
    tick: 0,
    bar: 0,
    num: 4,
    den: 4,
};

fn bar_len(m: &MeterChange, quarter: u64) -> u64 {
    (quarter * 4 * u64::from(m.num.max(1)) / u64::from(m.den.max(1))).max(1)
}

fn beat_len(m: &MeterChange, quarter: u64) -> u64 {
    (quarter * 4 / u64::from(m.den.max(1))).max(1)
}

fn bank_of(msb: u8, lsb: u8) -> u16 {
    u16::from(msb & 0x7F) * 128 + u16::from(lsb & 0x7F)
}

/// The meter map: a time signature off a bar line starts at the next one.
fn meter_map(raw: &[(u64, u8, u8)], quarter: u64) -> Vec<MeterChange> {
    let mut out = vec![FOUR_FOUR];
    for &(tick, num, den) in raw {
        let Some(prev) = out.last().copied() else {
            continue;
        };
        let len = bar_len(&prev, quarter);
        let bars = (tick.saturating_sub(prev.tick)).div_ceil(len);
        let m = MeterChange {
            tick: prev.tick + bars * len,
            bar: prev
                .bar
                .saturating_add(u32::try_from(bars).unwrap_or(u32::MAX)),
            num,
            den,
        };
        if bars == 0 {
            if let Some(last) = out.last_mut() {
                *last = MeterChange { ..m };
            }
        } else {
            out.push(m);
        }
    }
    out
}

fn channel_info(events: &[SongEvent]) -> [ChannelInfo; 16] {
    let mut state = [(0u8, 0u8, 0u8); 16];
    let mut info = [ChannelInfo::default(); 16];
    for e in events {
        match e.msg {
            MidiMessage::ControlChange { ch, cc: 0, value } => {
                if let Some(s) = state.get_mut(usize::from(ch)) {
                    s.0 = value;
                }
            }
            MidiMessage::ControlChange { ch, cc: 32, value } => {
                if let Some(s) = state.get_mut(usize::from(ch)) {
                    s.1 = value;
                }
            }
            MidiMessage::ProgramChange { ch, program } => {
                if let Some(s) = state.get_mut(usize::from(ch)) {
                    s.2 = program;
                }
            }
            MidiMessage::NoteOn { ch, vel, .. } if vel > 0 => {
                let (Some(i), Some(s)) =
                    (info.get_mut(usize::from(ch)), state.get(usize::from(ch)))
                else {
                    continue;
                };
                if !i.has_notes {
                    *i = ChannelInfo {
                        has_notes: true,
                        bank: bank_of(s.0, s.1),
                        program: s.2,
                    };
                }
            }
            _ => {}
        }
    }
    info
}

/// No value seen.
const UNSET: u8 = 0xFF;

static EMPTY_CHASE: Chase = Chase {
    channels: [ChannelChase::EMPTY; 16],
};
/// Controllers chased: 0–119 (120–127 are channel mode messages).
const CONTROLLERS: usize = 120;
/// Registered parameters chased: pitch-bend range, fine and coarse tuning.
const RPNS: usize = 3;

const DATA_MSB: u8 = 6;
const DATA_LSB: u8 = 38;
const NRPN_LSB: u8 = 98;
const NRPN_MSB: u8 = 99;
const RPN_LSB: u8 = 100;
const RPN_MSB: u8 = 101;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ChannelChase {
    cc: [u8; CONTROLLERS],
    program: u8,
    bend: Option<i16>,
    pressure: u8,
    /// The registered parameter selected (MSB, LSB).
    rpn: (u8, u8),
    /// Per registered parameter 0–2: data entry MSB and LSB.
    rpn_data: [(u8, u8); RPNS],
}

impl ChannelChase {
    const EMPTY: ChannelChase = ChannelChase {
        cc: [UNSET; CONTROLLERS],
        program: UNSET,
        bend: None,
        pressure: UNSET,
        rpn: (127, 127),
        rpn_data: [(UNSET, UNSET); RPNS],
    };
}

impl Default for ChannelChase {
    fn default() -> Self {
        ChannelChase::EMPTY
    }
}

/// The controllers, program, pitch bend and pressure in force per channel
/// at a point of a song, to restore them after a seek. Fixed size: applying
/// and replaying never allocate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chase {
    channels: [ChannelChase; 16],
}

impl Chase {
    /// Forgets everything.
    pub fn clear(&mut self) {
        *self = Chase::default();
    }

    /// Records a message played (notes and mode messages change nothing).
    pub fn apply(&mut self, msg: &MidiMessage) {
        let Some(c) = self.channels.get_mut(usize::from(msg.channel())) else {
            return;
        };
        match *msg {
            MidiMessage::ControlChange { cc, value, .. } => match cc {
                RPN_MSB => c.rpn.0 = value,
                RPN_LSB => c.rpn.1 = value,
                // An NRPN selection ends the RPN one.
                NRPN_MSB | NRPN_LSB => c.rpn = (127, 127),
                DATA_MSB | DATA_LSB => {
                    if c.rpn.0 == 0
                        && let Some(d) = c.rpn_data.get_mut(usize::from(c.rpn.1))
                    {
                        if cc == DATA_MSB {
                            d.0 = value;
                        } else {
                            d.1 = value;
                        }
                    }
                }
                _ => {
                    if let Some(slot) = c.cc.get_mut(usize::from(cc)) {
                        *slot = value;
                    }
                }
            },
            MidiMessage::ProgramChange { program, .. } => c.program = program,
            MidiMessage::PitchBend { value, .. } => c.bend = Some(value),
            MidiMessage::ChannelPressure { value, .. } => c.pressure = value,
            _ => {}
        }
    }

    /// Sends what channel `ch` holds: bank select (MSB, LSB), the other
    /// controllers in order, the registered parameters, the program, pitch
    /// bend and pressure. Nothing for a channel never touched.
    pub fn replay(&self, ch: u8, out: &mut impl FnMut(MidiMessage)) {
        let Some(c) = self.channels.get(usize::from(ch)) else {
            return;
        };
        let cc = |cc: u8, value: u8| MidiMessage::ControlChange { ch, cc, value };
        for n in [0u8, 32] {
            if let Some(&v) = c.cc.get(usize::from(n))
                && v != UNSET
            {
                out(cc(n, v));
            }
        }
        for (n, &v) in (0u8..).zip(c.cc.iter()) {
            if v != UNSET && n != 0 && n != 32 {
                out(cc(n, v));
            }
        }
        for (n, &(msb, lsb)) in (0u8..).zip(c.rpn_data.iter()) {
            if msb == UNSET && lsb == UNSET {
                continue;
            }
            out(cc(RPN_MSB, 0));
            out(cc(RPN_LSB, n));
            if msb != UNSET {
                out(cc(DATA_MSB, msb));
            }
            if lsb != UNSET {
                out(cc(DATA_LSB, lsb));
            }
            out(cc(RPN_MSB, 127));
            out(cc(RPN_LSB, 127));
        }
        if c.program != UNSET {
            out(MidiMessage::ProgramChange {
                ch,
                program: c.program,
            });
        }
        if let Some(value) = c.bend {
            out(MidiMessage::PitchBend { ch, value });
        }
        if c.pressure != UNSET {
            out(MidiMessage::ChannelPressure {
                ch,
                value: c.pressure,
            });
        }
    }
}
