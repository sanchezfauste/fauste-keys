//! The arpeggiator (Phase 7 design §7.3, R60): the held keys played one
//! step at a time in a pattern. Pure and allocation-free once made: the
//! render feeds it keys and steps it by the time a pass covers, counted
//! in steps of its rate.

use serde::{Deserialize, Serialize};

/// The most steps one `advance` plays; time past them is skipped (a
/// broken tempo must not flood the render).
pub const MAX_STEPS_PER_CALL: u32 = 64;

/// The order the notes are played in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArpPattern {
    #[default]
    Up,
    Down,
    UpDown,
    DownUp,
    /// In the order the keys were pressed.
    AsPlayed,
    Random,
    /// Every note at once, each step.
    Chord,
}

/// The length of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArpRate {
    Quarter,
    QuarterTriplet,
    #[default]
    Eighth,
    EighthTriplet,
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
    ThirtySecondTriplet,
}

impl ArpRate {
    pub const ALL: [ArpRate; 8] = [
        ArpRate::Quarter,
        ArpRate::QuarterTriplet,
        ArpRate::Eighth,
        ArpRate::EighthTriplet,
        ArpRate::Sixteenth,
        ArpRate::SixteenthTriplet,
        ArpRate::ThirtySecond,
        ArpRate::ThirtySecondTriplet,
    ];

    /// Steps in a quarter note.
    pub fn steps_per_quarter(self) -> f64 {
        match self {
            ArpRate::Quarter => 1.0,
            ArpRate::QuarterTriplet => 1.5,
            ArpRate::Eighth => 2.0,
            ArpRate::EighthTriplet => 3.0,
            ArpRate::Sixteenth => 4.0,
            ArpRate::SixteenthTriplet => 6.0,
            ArpRate::ThirtySecond => 8.0,
            ArpRate::ThirtySecondTriplet => 12.0,
        }
    }
}

/// A right-hand part's arpeggiator (kept with the part).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArpSettings {
    pub on: bool,
    pub pattern: ArpPattern,
    pub rate: ArpRate,
    /// 1..=4.
    pub octaves: u8,
    /// How long a note lasts, % of its step. 10..=100.
    pub gate: u8,
    /// How late every second step comes, % of a step. 0..=75.
    pub swing: u8,
    /// The pattern goes on after the keys are let go, until new keys or a
    /// stop.
    pub latch: bool,
    /// `None` plays each note as hard as its key was struck.
    pub velocity: Option<u8>,
}

impl Default for ArpSettings {
    fn default() -> Self {
        Self {
            on: false,
            pattern: ArpPattern::Up,
            rate: ArpRate::Eighth,
            octaves: 1,
            gate: 80,
            swing: 0,
            latch: false,
            velocity: None,
        }
    }
}

impl ArpSettings {
    /// Brings every value into its range.
    pub fn sanitize(&mut self) {
        self.octaves = self.octaves.clamp(1, 4);
        self.gate = self.gate.clamp(10, 100);
        self.swing = self.swing.min(75);
        if let Some(v) = &mut self.velocity {
            *v = (*v).clamp(1, 127);
        }
    }
}

/// A note the arpeggiator starts or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArpNote {
    On { key: u8, vel: u8 },
    Off { key: u8 },
}

/// One part's arpeggiator.
#[derive(Clone, Debug)]
pub struct Arp {
    /// The keys it plays, in the order pressed, with their velocities.
    held: Vec<(u8, u8)>,
    /// The keys physically down, bit k of `down[k / 64]`.
    down: [u64; 2],
    /// Scratch for the sorted keys.
    sorted: Vec<u8>,
    /// The notes sounding and when they end.
    sounding: Vec<u8>,
    off_at: f64,
    /// Time since it was made, in steps.
    pos: f64,
    /// When the pattern started, and the next step's number.
    origin: f64,
    step: u64,
    rng: u32,
}

impl Arp {
    /// Holds up to `max_notes` keys.
    pub fn new(max_notes: usize) -> Arp {
        let n = max_notes.max(1);
        Arp {
            held: Vec::with_capacity(n),
            down: [0; 2],
            sorted: Vec::with_capacity(n),
            sounding: Vec::with_capacity(n),
            off_at: 0.0,
            pos: 0.0,
            origin: 0.0,
            step: 0,
            rng: 0x9E37_79B9,
        }
    }

    fn set_down(&mut self, key: u8, on: bool) {
        if let Some(w) = self.down.get_mut(usize::from(key / 64)) {
            let bit = 1u64 << (key % 64);
            if on {
                *w |= bit;
            } else {
                *w &= !bit;
            }
        }
    }

    fn any_down(&self) -> bool {
        self.down.iter().any(|w| *w != 0)
    }

    /// Nothing held and nothing sounding.
    pub fn is_idle(&self) -> bool {
        self.held.is_empty() && self.sounding.is_empty()
    }

    /// A key went down.
    pub fn press(&mut self, key: u8, vel: u8, s: &ArpSettings) {
        let key = key & 127;
        // Latched keys give way to the first new key after all were up.
        if s.latch && !self.any_down() {
            self.held.clear();
        }
        self.set_down(key, true);
        if self.held.is_empty() {
            // A new pattern starts at once.
            self.origin = self.pos;
            self.step = 0;
        }
        if let Some(h) = self.held.iter_mut().find(|h| h.0 == key) {
            h.1 = vel;
        } else if self.held.len() < self.held.capacity() {
            self.held.push((key, vel));
        }
    }

    /// A key went up.
    pub fn release(&mut self, key: u8, s: &ArpSettings) {
        let key = key & 127;
        self.set_down(key, false);
        if !s.latch {
            self.held.retain(|h| h.0 != key);
        }
    }

    /// Latch went off: the keys no longer down are let go.
    pub fn unlatch(&mut self, s: &ArpSettings) {
        if s.latch {
            return;
        }
        let down = self.down;
        self.held.retain(|h| {
            down.get(usize::from(h.0 / 64))
                .is_some_and(|w| w & (1 << (h.0 % 64)) != 0)
        });
    }

    /// Ends what sounds and forgets every key.
    pub fn stop(&mut self, out: &mut impl FnMut(ArpNote)) {
        for key in self.sounding.drain(..) {
            out(ArpNote::Off { key });
        }
        self.held.clear();
        self.down = [0; 2];
    }

    /// When step `k` of the pattern starts.
    fn time_of(&self, k: u64, s: &ArpSettings) -> f64 {
        let swing = if k % 2 == 1 {
            f64::from(s.swing.min(75)) / 100.0
        } else {
            0.0
        };
        self.origin + k as f64 + swing
    }

    /// Moves `steps` steps on; `out` gets each note with its time from
    /// the start of this call, in order (a note's end before a start at
    /// the same time).
    pub fn advance(&mut self, s: &ArpSettings, steps: f64, out: &mut impl FnMut(f64, ArpNote)) {
        let start = self.pos;
        let end = self.pos
            + if steps.is_finite() {
                steps.max(0.0)
            } else {
                0.0
            };
        let mut played = 0u32;
        loop {
            let off = (!self.sounding.is_empty()).then_some(self.off_at);
            let on = (!self.held.is_empty()).then(|| self.time_of(self.step, s));
            let (t, is_off) = match (off, on) {
                (Some(a), Some(b)) if a <= b => (a, true),
                (Some(a), None) => (a, true),
                (_, Some(b)) => (b, false),
                (None, None) => break,
            };
            if t >= end {
                break;
            }
            let at = (t - start).max(0.0);
            // Anything still sounding ends before the next step.
            for key in self.sounding.drain(..) {
                out(at, ArpNote::Off { key });
            }
            if is_off {
                continue;
            }
            if played >= MAX_STEPS_PER_CALL {
                // Skip to the first step at or after the end.
                let behind = (end - self.time_of(self.step, s)).ceil();
                if behind > 0.0 {
                    self.step = self.step.saturating_add(behind as u64);
                }
                break;
            }
            played += 1;
            self.play_step(s, at, out);
            let k = self.step;
            let next = self.time_of(k + 1, s);
            let len = next - t;
            self.off_at = t + len * f64::from(s.gate.clamp(10, 100)) / 100.0;
            self.step += 1;
        }
        self.pos = end;
    }

    fn next_random(&mut self) -> u32 {
        // xorshift32
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    /// Starts the notes of the current step.
    fn play_step(&mut self, s: &ArpSettings, at: f64, out: &mut impl FnMut(f64, ArpNote)) {
        let n = self.held.len();
        if n == 0 {
            return;
        }
        let octaves = usize::from(s.octaves.clamp(1, 4));
        let len = n * octaves;
        let j = self.step as usize;
        self.sorted.clear();
        self.sorted.extend(self.held.iter().map(|h| h.0));
        if s.pattern != ArpPattern::AsPlayed {
            self.sorted.sort_unstable();
        }
        let vel_of = |held: &[(u8, u8)], key: u8| {
            s.velocity
                .unwrap_or_else(|| held.iter().find(|h| h.0 == key).map_or(100, |h| h.1))
        };
        if s.pattern == ArpPattern::Chord {
            let shift = (j % octaves) * 12;
            for i in 0..n {
                let Some(&base) = self.sorted.get(i) else {
                    continue;
                };
                let key = usize::from(base) + shift;
                if key <= 127 && self.sounding.len() < self.sounding.capacity() {
                    let key = key as u8;
                    out(
                        at,
                        ArpNote::On {
                            key,
                            vel: vel_of(&self.held, base),
                        },
                    );
                    self.sounding.push(key);
                }
            }
            return;
        }
        let i = match s.pattern {
            ArpPattern::Up | ArpPattern::AsPlayed => j % len,
            ArpPattern::Down => len - 1 - j % len,
            ArpPattern::UpDown | ArpPattern::DownUp => {
                let i = if len == 1 {
                    0
                } else {
                    let period = 2 * len - 2;
                    let r = j % period;
                    if r < len { r } else { period - r }
                };
                if s.pattern == ArpPattern::DownUp {
                    len - 1 - i
                } else {
                    i
                }
            }
            ArpPattern::Random => self.next_random() as usize % len,
            ArpPattern::Chord => 0,
        };
        let Some(&base) = self.sorted.get(i % n) else {
            return;
        };
        let key = usize::from(base) + (i / n) * 12;
        if key <= 127 {
            let key = key as u8;
            out(
                at,
                ArpNote::On {
                    key,
                    vel: vel_of(&self.held, base),
                },
            );
            self.sounding.push(key);
        }
    }
}
