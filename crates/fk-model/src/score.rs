//! Standard notation from timed notes (Phase 7 design §7.2, R55–R56): a
//! pure engraving the UI only draws.
//!
//! Time is counted in *units*, [`UNITS_PER_QUARTER`] to the quarter note,
//! so every value the quanta write (down to sixteenth-note triplets) is
//! a whole number of units. Staff positions are *steps*: diatonic steps
//! above the staff's bottom line (E4 on the treble staff, G2 on the
//! bass staff).

use std::collections::HashMap;

use crate::config::Quantum;

/// Units of time to the quarter note.
pub const UNITS_PER_QUARTER: u32 = 24;
const UQ: u32 = UNITS_PER_QUARTER;
const UQF: f64 = UQ as f64;

/// A note to engrave, in ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoreNote {
    pub start: u64,
    pub end: u64,
    pub key: u8,
}

/// What [`engrave`] reads.
#[derive(Clone, Copy, Debug)]
pub struct ScoreInput<'a> {
    pub notes: &'a [ScoreNote],
    pub ticks_per_quarter: u32,
    /// (tick, numerator, denominator), in tick order; none is 4/4.
    pub meters: &'a [(u64, u8, u8)],
    /// (tick, fifths), in tick order; none is estimated from the notes.
    pub keys: &'a [(u64, i8)],
    pub quantum: Quantum,
    /// The last tick to engrave to (the notes' ends extend it).
    pub length: u64,
    /// The staves to use; `None` chooses them by the notes' range.
    pub staves: Option<Staves>,
    /// The most bars to engrave; a longer song is cut there.
    pub max_bars: u32,
}

/// Which staves the score uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Staves {
    #[default]
    Treble,
    Bass,
    /// Both, joined: notes from middle C up on the treble staff.
    Grand,
}

/// A note value's undotted shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Whole,
    Half,
    Quarter,
    Eighth,
    Sixteenth,
    ThirtySecond,
}

impl Base {
    /// Flags (or beams) the value carries.
    pub fn flags(self) -> u8 {
        match self {
            Base::Whole | Base::Half | Base::Quarter => 0,
            Base::Eighth => 1,
            Base::Sixteenth => 2,
            Base::ThirtySecond => 3,
        }
    }
}

/// A written duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value {
    pub units: u32,
    pub base: Base,
    pub dots: u8,
    pub triplet: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accidental {
    Sharp,
    Flat,
    Natural,
}

/// A note head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub key: u8,
    /// Diatonic steps above the staff's bottom line.
    pub step: i8,
    /// The sign written before it, when the bar's state needs one.
    pub accidental: Option<Accidental>,
}

/// A note, a chord or (without heads) a rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// Units from the start of the bar.
    pub at: u32,
    pub value: Value,
    /// Low to high; empty for a rest.
    pub heads: Vec<Head>,
    /// Tied to the next symbol of the staff.
    pub tie: bool,
    /// The beam group within the bar, if beamed.
    pub beam: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    /// The tick the bar starts at.
    pub start: u64,
    /// Its length in units.
    pub length: u32,
    pub meter: (u8, u8),
    pub fifths: i8,
    /// Empty for a staff the score does not use.
    pub treble: Vec<Symbol>,
    pub bass: Vec<Symbol>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub staves: Staves,
    pub bars: Vec<Bar>,
    /// The song went on past `ScoreInput::max_bars`.
    pub truncated: bool,
}

const fn v(units: u32, base: Base, dots: u8, triplet: bool) -> Value {
    Value {
        units,
        base,
        dots,
        triplet,
    }
}

/// The values a piece of a note or rest may take, longest first.
const VALUES: [Value; 14] = [
    v(96, Base::Whole, 0, false),
    v(72, Base::Half, 1, false),
    v(48, Base::Half, 0, false),
    v(36, Base::Quarter, 1, false),
    v(24, Base::Quarter, 0, false),
    v(18, Base::Eighth, 1, false),
    v(16, Base::Quarter, 0, true),
    v(12, Base::Eighth, 0, false),
    v(9, Base::Sixteenth, 1, false),
    v(8, Base::Eighth, 0, true),
    v(6, Base::Sixteenth, 0, false),
    v(4, Base::Sixteenth, 0, true),
    v(3, Base::ThirtySecond, 0, false),
    v(2, Base::ThirtySecond, 0, true),
];

/// The straight and the triplet grid of a quantum, in units.
fn grids(q: Quantum) -> (u32, u32) {
    match q {
        Quantum::Eighth => (12, 8),
        Quantum::Sixteenth => (6, 8),
        Quantum::ThirtySecond => (3, 4),
    }
}

/// A bar's frame, in whole units from the song's start.
#[derive(Clone, Copy, Debug)]
struct Frame {
    start: u64,
    len: u32,
    meter: (u8, u8),
    /// The beat beams and long values follow, in units.
    beat: u32,
}

fn bar_units(num: u8, den: u8) -> u32 {
    (u32::from(num) * 4 * UQ / u32::from(den.max(1))).max(1)
}

fn beat_units(num: u8, den: u8) -> u32 {
    let den = u32::from(den.max(1));
    if den == 8 && num.is_multiple_of(3) {
        3 * 4 * UQ / 8
    } else {
        (4 * UQ / den).max(1)
    }
}

/// The bars up to `end`, at most `max_bars` of them (and whether that cut
/// them short). `meters` is walked once, in order.
fn frames(meters: &[(u64, u8, u8)], end: u64, max_bars: u32) -> (Vec<Frame>, bool) {
    let mut out = Vec::new();
    let mut t = 0u64;
    // The meter in force: the last at or before `t`, else the first.
    let mut cur = 0usize;
    loop {
        while meters.get(cur + 1).is_some_and(|m| m.0 <= t) {
            cur += 1;
        }
        let (num, den) = meters.get(cur).map_or((4, 4), |m| (m.1, m.2));
        let (num, den) = if num == 0 || den == 0 || !den.is_power_of_two() || den > 32 {
            (4, 4)
        } else {
            (num, den)
        };
        let mut len = u64::from(bar_units(num, den));
        if let Some(next) = meters
            .get(cur + 1..)
            .unwrap_or(&[])
            .iter()
            .map(|m| m.0)
            .find(|&u| u > t)
            && next < t + len
        {
            len = next - t;
        }
        let len = u32::try_from(len).unwrap_or(u32::MAX);
        out.push(Frame {
            start: t,
            len,
            meter: (num, den),
            beat: beat_units(num, den),
        });
        t = t.saturating_add(u64::from(len));
        if t >= end {
            return (out, false);
        }
        if out.len() >= max_bars.max(1) as usize {
            return (out, true);
        }
    }
}

/// The key's alteration of each letter (C D E F G A B).
fn key_alterations(fifths: i8) -> [i8; 7] {
    const SHARPS: [usize; 7] = [3, 0, 4, 1, 5, 2, 6];
    const FLATS: [usize; 7] = [6, 2, 5, 1, 4, 0, 3];
    let mut alt = [0i8; 7];
    let n = usize::from(fifths.unsigned_abs()).min(7);
    let (order, sign) = if fifths >= 0 {
        (&SHARPS, 1)
    } else {
        (&FLATS, -1)
    };
    for l in order.iter().take(n) {
        if let Some(a) = alt.get_mut(*l) {
            *a = sign;
        }
    }
    alt
}

const LETTER_PC: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// The key spelled in `fifths`: its diatonic number (C-1 = 0) and the
/// alteration written.
fn spell(key: u8, fifths: i8) -> (i32, i8) {
    let alt = key_alterations(fifths);
    let pc = i32::from(key) % 12;
    let pick = (0..7)
        .find(|&l| {
            let a = alt.get(l).copied().unwrap_or(0);
            (LETTER_PC.get(l).copied().unwrap_or(0) + i32::from(a)).rem_euclid(12) == pc
        })
        .map(|l| (l, alt.get(l).copied().unwrap_or(0)))
        .or_else(|| {
            (0..7)
                .find(|&l| LETTER_PC.get(l).copied() == Some(pc))
                .map(|l| (l, 0))
        })
        .or_else(|| {
            let (a, target) = if fifths >= 0 {
                (1, pc - 1)
            } else {
                (-1, pc + 1)
            };
            (0..7)
                .find(|&l| LETTER_PC.get(l).copied() == Some(target.rem_euclid(12)))
                .map(|l| (l, a))
        })
        .unwrap_or((0, 0));
    let (letter, a) = pick;
    let natural = i32::from(key) - i32::from(a);
    let d = natural.div_euclid(12) * 7 + letter as i32;
    (d, a)
}

/// Diatonic numbers of the staves' bottom lines: E4 and G2.
const TREBLE_BOTTOM: i32 = 5 * 7 + 2;
const BASS_BOTTOM: i32 = 3 * 7 + 4;

/// The key the notes fit best, as sharps (positive) or flats; C when
/// there are no notes. Each key scores the time its scale's notes sound.
pub fn estimate_key(notes: &[ScoreNote]) -> i8 {
    let mut weight = [0u64; 12];
    for n in notes {
        if let Some(w) = weight.get_mut(usize::from(n.key % 12)) {
            *w += n.end.saturating_sub(n.start).max(1);
        }
    }
    let mut best = (0i8, 0u64);
    for k in [0i8, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6] {
        let alt = key_alterations(k);
        let score: u64 = (0..7)
            .map(|l| {
                let pc = (LETTER_PC.get(l).copied().unwrap_or(0)
                    + i32::from(alt.get(l).copied().unwrap_or(0)))
                .rem_euclid(12);
                weight.get(pc as usize).copied().unwrap_or(0)
            })
            .sum();
        if score > best.1 {
            best = (k, score);
        }
    }
    best.0
}

/// The channel to show first (R56): `hint` (the lyrics' channel) when it
/// has notes, else the non-drum channel with the highest average pitch
/// among those with notes in at least a quarter of the `bars`.
pub fn melody_channel(
    channels: &[(u8, &[ScoreNote])],
    hint: Option<u8>,
    bars: u32,
    bar_of: impl Fn(u64) -> u32,
) -> Option<u8> {
    if let Some(h) = hint
        && channels.iter().any(|(c, n)| *c == h && !n.is_empty())
    {
        return Some(h);
    }
    let needed = bars.div_ceil(4).max(1) as usize;
    channels
        .iter()
        .filter(|(c, n)| *c != 9 && !n.is_empty())
        .filter(|(_, n)| {
            let mut b: Vec<u32> = n.iter().map(|n| bar_of(n.start)).collect();
            b.sort_unstable();
            b.dedup();
            b.len() >= needed
        })
        .map(|(c, n)| {
            let sum: u64 = n.iter().map(|n| u64::from(n.key)).sum();
            (*c, sum * 1000 / n.len() as u64)
        })
        .fold(None, |best: Option<(u8, u64)>, (c, avg)| match best {
            Some((_, b)) if b >= avg => best,
            _ => Some((c, avg)),
        })
        .map(|(c, _)| c)
}

/// One staff's voice: chords that never overlap, in whole units.
#[derive(Debug)]
struct Event {
    start: u64,
    end: u64,
    keys: Vec<u8>,
}

fn voice(mut notes: Vec<(u64, u64, u8)>) -> Vec<Event> {
    notes.sort_unstable();
    let mut out: Vec<Event> = Vec::new();
    for (s, e, k) in notes {
        match out.last_mut() {
            Some(last) if last.start == s => {
                last.end = last.end.max(e);
                if !last.keys.contains(&k) {
                    last.keys.push(k);
                }
            }
            _ => {
                if let Some(last) = out.last_mut() {
                    last.end = last.end.min(s);
                }
                out.push(Event {
                    start: s,
                    end: e,
                    keys: vec![k],
                });
            }
        }
    }
    out.retain(|e| e.end > e.start);
    for e in &mut out {
        e.keys.sort_unstable();
    }
    out
}

/// Splits `[a, b)` (units within a bar) into written values: each piece
/// starts on a multiple of its value (a dotted one, of twice its undotted
/// value), a piece shorter than the
/// beat stays inside one beat, and a longer one starts and ends on beats.
fn pieces(a: u32, b: u32, beat: u32) -> Vec<(u32, Value)> {
    let mut out = Vec::new();
    let mut p = a;
    while p < b {
        let fit = VALUES.iter().find(|v| {
            // A dotted value starts where the next longer plain value could.
            let base = if v.dots > 0 { v.units * 4 / 3 } else { v.units };
            let fits = p + v.units <= b && base > 0 && p.is_multiple_of(base);
            let beats = if v.units >= beat {
                p.is_multiple_of(beat) && (p + v.units).is_multiple_of(beat)
            } else {
                p / beat == (p + v.units - 1) / beat
            };
            fits && beats
        });
        let value = fit.copied().unwrap_or(v(1, Base::ThirtySecond, 0, true));
        out.push((p, value));
        p += value.units;
    }
    out
}

/// Engraves `input` (R55).
pub fn engrave(input: &ScoreInput<'_>) -> Score {
    let tpq = f64::from(input.ticks_per_quarter.max(1));
    let to_units = |t: u64| t as f64 * UQF / tpq;
    let to_ticks = |u: u64| (u as f64 * tpq / UQF).round() as u64;
    let note_end = input.notes.iter().map(|n| n.end).max().unwrap_or(0);
    let end = to_units(input.length.max(note_end)).ceil().max(1.0) as u64;
    let meters: Vec<(u64, u8, u8)> = input
        .meters
        .iter()
        .map(|m| (to_units(m.0).round() as u64, m.1, m.2))
        .collect();
    let (frames, truncated) = frames(&meters, end, input.max_bars);
    let (straight, triplet) = grids(input.quantum);

    // The frame and bar-relative position of a point.
    let locate = |u: f64| -> (usize, f64) {
        let i = frames
            .partition_point(|f| (f.start as f64) <= u)
            .saturating_sub(1);
        let start = frames.get(i).map_or(0.0, |f| f.start as f64);
        (i, u - start)
    };
    // Per quarter-long window, which grid fits its points better.
    let mut error: HashMap<(usize, u32), (f64, f64)> = HashMap::new();
    let snap = |rel: f64, g: u32| (rel / f64::from(g)).round() * f64::from(g);
    for n in input.notes {
        for t in [n.start, n.end] {
            let (i, rel) = locate(to_units(t));
            let w = (rel / UQF).floor().max(0.0) as u32;
            let e = error.entry((i, w)).or_insert((0.0, 0.0));
            e.0 += (snap(rel, straight) - rel).abs();
            e.1 += (snap(rel, triplet) - rel).abs();
        }
    }
    // A point snapped to its window's grid, and that grid.
    let quantise = |t: u64| -> (u64, u32) {
        let (i, rel) = locate(to_units(t));
        let w = (rel / UQF).floor().max(0.0) as u32;
        let g = match error.get(&(i, w)) {
            Some((s, t)) if t < s => triplet,
            _ => straight,
        };
        let start = frames.get(i).map_or(0, |f| f.start);
        (start + snap(rel, g).max(0.0) as u64, g)
    };

    let staves = input.staves.unwrap_or_else(|| {
        let lo = input.notes.iter().map(|n| n.key).min();
        let hi = input.notes.iter().map(|n| n.key).max();
        match (lo, hi) {
            (Some(lo), _) if lo >= 57 => Staves::Treble,
            (_, Some(hi)) if hi <= 64 => Staves::Bass,
            (None, _) => Staves::Treble,
            _ => Staves::Grand,
        }
    });
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for n in input.notes {
        let (s, g) = quantise(n.start);
        let (mut e, _) = quantise(n.end);
        if e <= s {
            // Too short to round to anything: one step of its own grid.
            e = s + u64::from(g);
        }
        let treble = match staves {
            Staves::Treble => true,
            Staves::Bass => false,
            Staves::Grand => n.key >= 60,
        };
        if treble {
            upper.push((s, e, n.key));
        } else {
            lower.push((s, e, n.key));
        }
    }
    let upper = voice(upper);
    let lower = voice(lower);

    let estimated;
    let keys: &[(u64, i8)] = if input.keys.is_empty() {
        estimated = [(0u64, estimate_key(input.notes))];
        &estimated
    } else {
        input.keys
    };
    let mut cursors = (0usize, 0usize);
    let bars = frames
        .iter()
        .map(|f| {
            let start = to_ticks(f.start);
            let fifths = keys
                .iter()
                .take_while(|k| k.0 <= start)
                .last()
                .or(keys.first())
                .map_or(0, |k| k.1.clamp(-7, 7));
            let (treble, bass) = match staves {
                Staves::Treble => (
                    staff(&upper, &mut cursors.0, f, fifths, TREBLE_BOTTOM),
                    Vec::new(),
                ),
                Staves::Bass => (
                    Vec::new(),
                    staff(&lower, &mut cursors.1, f, fifths, BASS_BOTTOM),
                ),
                Staves::Grand => (
                    staff(&upper, &mut cursors.0, f, fifths, TREBLE_BOTTOM),
                    staff(&lower, &mut cursors.1, f, fifths, BASS_BOTTOM),
                ),
            };
            Bar {
                start,
                length: f.len,
                meter: f.meter,
                fifths,
                treble,
                bass,
            }
        })
        .collect();
    Score {
        staves,
        bars,
        truncated,
    }
}

/// One bar of one staff: notes, ties, rests, accidentals and beams.
fn staff(events: &[Event], cursor: &mut usize, f: &Frame, fifths: i8, bottom: i32) -> Vec<Symbol> {
    let bs = f.start;
    let be = f.start + u64::from(f.len);
    while events.get(*cursor).is_some_and(|e| e.end <= bs) {
        *cursor += 1;
    }
    let inside: Vec<&Event> = events
        .get(*cursor..)
        .unwrap_or(&[])
        .iter()
        .take_while(|e| e.start < be)
        .filter(|e| e.end > bs)
        .collect();
    if inside.is_empty() {
        return vec![Symbol {
            at: 0,
            value: v(f.len, Base::Whole, 0, false),
            heads: Vec::new(),
            tie: false,
            beam: None,
        }];
    }
    let key_alt = key_alterations(fifths);
    let mut state: HashMap<i32, i8> = HashMap::new();
    let rel = |u: u64| u32::try_from(u.saturating_sub(bs)).unwrap_or(u32::MAX);
    let mut out = Vec::new();
    let mut at = 0u32;
    let rests = |out: &mut Vec<Symbol>, a: u32, b: u32| {
        for (p, value) in pieces(a, b, f.beat) {
            out.push(Symbol {
                at: p,
                value,
                heads: Vec::new(),
                tie: false,
                beam: None,
            });
        }
    };
    for e in inside {
        let a = rel(e.start.max(bs));
        let b = rel(e.end.min(be));
        if a > at {
            rests(&mut out, at, a);
        }
        let parts = pieces(a, b, f.beat);
        let count = parts.len();
        for (i, (p, value)) in parts.into_iter().enumerate() {
            let continued = i > 0 || e.start < bs;
            let heads = e
                .keys
                .iter()
                .map(|&key| {
                    let (d, alt) = spell(key, fifths);
                    let in_force = state.get(&d).copied().unwrap_or_else(|| {
                        key_alt.get(d.rem_euclid(7) as usize).copied().unwrap_or(0)
                    });
                    // A tied note carries its sign without changing the
                    // bar's state for later notes on its line.
                    if !continued {
                        state.insert(d, alt);
                    }
                    let accidental = (!continued && alt != in_force).then_some(match alt {
                        1.. => Accidental::Sharp,
                        0 => Accidental::Natural,
                        _ => Accidental::Flat,
                    });
                    Head {
                        key,
                        step: (d - bottom).clamp(-128, 127) as i8,
                        accidental,
                    }
                })
                .collect();
            out.push(Symbol {
                at: p,
                value,
                heads,
                tie: i + 1 < count || e.end > be,
                beam: None,
            });
        }
        at = b;
    }
    if at < f.len {
        rests(&mut out, at, f.len);
    }
    beam(&mut out, f.beat);
    out
}

/// Joins runs of two or more flagged notes within one beat.
fn beam(symbols: &mut [Symbol], beat: u32) {
    let mut next = 0u16;
    let mut i = 0;
    let beamable =
        |s: &Symbol| !s.heads.is_empty() && s.value.base.flags() > 0 && s.value.units < beat;
    while i < symbols.len() {
        let Some(first) = symbols.get(i) else { break };
        if !beamable(first) {
            i += 1;
            continue;
        }
        let group = first.at / beat;
        let mut j = i + 1;
        while symbols
            .get(j)
            .is_some_and(|s| beamable(s) && s.at / beat == group)
        {
            j += 1;
        }
        if j - i >= 2 {
            for s in symbols.get_mut(i..j).unwrap_or(&mut []) {
                s.beam = Some(next);
            }
            next += 1;
        }
        i = j;
    }
}
