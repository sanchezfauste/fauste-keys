//! The score views (Phase 7 design §7.2): the song's score (R55–R57) and
//! the live staff (R58). The notation comes from `fk_model::score`; this
//! module only lays it out and draws it, with shapes and the bundled
//! music font.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use fk_engine::conductor::Command;
use fk_engine::score::SongScore;
use fk_engine::{SongRequest, SongState};
use fk_model::config::Quantum;
use fk_model::score::{
    Accidental, Bar, Base, Score, ScoreInput, ScoreNote, Staves, Symbol, UNITS_PER_QUARTER, engrave,
};

use super::app::Frame;
use super::widgets::{Look, button, edit_config};
use super::{fonts, format, theme};

/// The staff space, points: what the staves ask for when room is short,
/// the least they shrink to, and the most they grow to.
const SPACE: f32 = 8.0;
const SPACE_MIN: f32 = 4.0;
const SPACE_MAX: f32 = 11.0;
/// The least staff space two lines of the score are drawn at; under it,
/// one larger line.
const SPACE_TWO: f32 = 7.5;
/// A view's own line over its staves: the channel, or the chord.
const HEAD: f32 = 32.0;
/// The room between two lines.
const LINE_GAP: f32 = 6.0;
/// Where the font centres a note's glyphs above their baseline, in staff
/// spaces (134 of the 250 units of a space).
const GLYPH_CENTRE: f32 = 0.536;
const INK: Color32 = theme::TEXT;
const LINES: Color32 = theme::NEUTRAL_500;

/// How far a row reaches over its top staff and under its bottom one, in
/// staff spaces.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reach {
    above: f32,
    below: f32,
}

/// The live staff's: fixed, so it stays still while the notes change.
const LIVE_REACH: Reach = Reach {
    above: 4.0,
    below: 3.5,
};

impl Reach {
    /// What the notes of `score` need, ledger lines, stems and beams
    /// included, within limits: one stray note does not shrink the rest.
    fn of(score: &Score) -> Reach {
        const LEAST: f32 = 2.5;
        const MOST: f32 = 8.0;
        let (mut above, mut below) = (LEAST, LEAST);
        for bar in &score.bars {
            let (over, under) = match score.staves {
                Staves::Treble => (&bar.treble, &bar.treble),
                Staves::Bass => (&bar.bass, &bar.bass),
                Staves::Grand => (&bar.treble, &bar.bass),
            };
            for (hi, _, up) in over.iter().filter_map(span) {
                let stem = if up { 3.7 } else { 0.8 };
                above = above.max((hi - 8) as f32 / 2.0 + stem);
            }
            if over.iter().any(|s| s.value.triplet) {
                above = above.max(5.0);
            }
            for (_, lo, up) in under.iter().filter_map(span) {
                let stem = if up { 0.8 } else { 3.7 };
                below = below.max(-lo as f32 / 2.0 + stem);
            }
        }
        Reach {
            above: above.min(MOST),
            below: below.min(MOST),
        }
    }
}

/// A symbol's highest and lowest steps and whether its stem points up;
/// `None` for a rest.
fn span(s: &Symbol) -> Option<(i32, i32, bool)> {
    let steps = || s.heads.iter().map(|h| i32::from(h.step));
    let (lo, hi) = (steps().min()?, steps().max()?);
    Some((hi, lo, lo + hi < 8))
}

/// The bottom lines of a row's staves (from the row's top) and its
/// height, in staff spaces.
fn geometry(staves: Staves, reach: Reach) -> (Option<f32>, Option<f32>, f32) {
    let first = reach.above + 4.0;
    match staves {
        Staves::Treble => (Some(first), None, first + reach.below),
        Staves::Bass => (None, Some(first), first + reach.below),
        Staves::Grand => (Some(first), Some(first + 9.0), first + 9.0 + reach.below),
    }
}

/// Where the staves are drawn and the size of their staff space.
struct Pen<'a> {
    painter: &'a Painter,
    sp: f32,
}

impl std::ops::Deref for Pen<'_> {
    type Target = Painter;
    fn deref(&self) -> &Painter {
        self.painter
    }
}

impl Pen<'_> {
    fn y_of(&self, bottom: f32, step: i32) -> f32 {
        bottom - step as f32 * self.sp / 2.0
    }

    fn music_size(&self) -> f32 {
        4.0 * self.sp
    }
}

/// What a bar starts with: a clef, a key signature, a time signature.
#[derive(Clone, Copy, Debug, Default)]
struct Header {
    clef: bool,
    key: bool,
    time: bool,
}

impl Header {
    fn width(self, bar: &Bar, sp: f32) -> f32 {
        let mut w = 0.0;
        if self.clef {
            w += 3.5 * sp;
        }
        if self.key && bar.fifths != 0 {
            w += f32::from(bar.fifths.unsigned_abs()) * 1.1 * sp + 0.5 * sp;
        }
        if self.time {
            w += 2.5 * sp;
        }
        w
    }
}

/// A bar's place in its line.
#[derive(Clone, Debug)]
struct Placed {
    header: Header,
    /// The bar's left edge, from the line's left.
    x: f32,
    /// Where its notes start, and their width.
    x0: f32,
    w: f32,
    columns: Columns,
}

/// Where the symbols of a bar go across it: moments with their places, in
/// parts of the bar's width, from its start to its end.
#[derive(Clone, Debug, Default)]
struct Columns(Vec<(u32, f32)>);

impl Columns {
    /// By time alone, so nothing moves when a note comes in (the live
    /// staff).
    fn even(length: u32) -> Columns {
        Columns(vec![(0, 0.04), (length.max(1), 0.94)])
    }

    /// By time, but never closer than each symbol needs, its accidental
    /// included; and the width that takes, in staff spaces.
    fn spaced(bar: &Bar) -> (Columns, f32) {
        /// The room a symbol takes and what an accidental adds before it.
        const SYMBOL: f32 = 2.1;
        const ACCIDENTAL: f32 = 1.4;
        const PER_UNIT: f32 = 0.16;
        let symbols = || bar.treble.iter().chain(&bar.bass);
        let mut moments: Vec<u32> = symbols().map(|s| s.at).collect();
        moments.sort_unstable();
        moments.dedup();
        let before = |at: u32| {
            let marked = |s: &Symbol| s.at == at && s.heads.iter().any(|h| h.accidental.is_some());
            if symbols().any(marked) {
                ACCIDENTAL
            } else {
                0.0
            }
        };
        let mut columns = Vec::with_capacity(moments.len() + 1);
        let mut x = 1.0;
        let mut last: Option<u32> = None;
        for at in moments {
            if let Some(l) = last {
                x += ((at - l) as f32 * PER_UNIT).max(SYMBOL);
            }
            x += before(at);
            columns.push((at, x));
            last = Some(at);
        }
        let end = bar.length.max(last.map_or(1, |l| l + 1));
        x += ((end - last.unwrap_or(0)) as f32 * PER_UNIT).max(SYMBOL);
        columns.push((end, x));
        let total = x + 0.5;
        for c in &mut columns {
            c.1 /= total;
        }
        (Columns(columns), total)
    }

    /// The place of `at`, between its neighbours when it is no column.
    fn at(&self, at: u32) -> f32 {
        let mut before = (0u32, 0.0f32);
        for &(t, x) in &self.0 {
            if t == at {
                return x;
            }
            if t > at {
                let part = (at - before.0) as f32 / (t - before.0).max(1) as f32;
                return before.1 + (x - before.1) * part;
            }
            before = (t, x);
        }
        before.1
    }
}

#[derive(Clone, Debug)]
struct Line {
    first: usize,
    bars: Vec<Placed>,
}

fn header_for(bars: &[Bar], i: usize, line_start: bool) -> Header {
    let prev = i.checked_sub(1).and_then(|p| bars.get(p));
    let bar = bars.get(i);
    Header {
        clef: line_start,
        key: line_start || prev.zip(bar).is_some_and(|(p, b)| p.fifths != b.fifths),
        time: prev.is_none() || prev.zip(bar).is_some_and(|(p, b)| p.meter != b.meter),
    }
}

/// Bars packed into lines of `width`, each stretched to fill it (the last
/// one only when it nearly does), and a bar too full for a line squeezed into one.
fn lines(bars: &[Bar], width: f32, sp: f32) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut i = 0;
    while i < bars.len() {
        let mut line = Line {
            first: i,
            bars: Vec::new(),
        };
        let mut x = 0.0;
        while let Some(bar) = bars.get(i) {
            let header = header_for(bars, i, line.bars.is_empty());
            let hw = header.width(bar, sp);
            let (columns, spaces) = Columns::spaced(bar);
            let mut w = spaces * sp;
            if !line.bars.is_empty() && x + hw + w > width {
                break;
            }
            if line.bars.is_empty() {
                w = w.min((width - hw).max(4.0 * sp));
            }
            line.bars.push(Placed {
                header,
                x,
                x0: x + hw,
                w,
                columns,
            });
            x += hw + w;
            i += 1;
        }
        let last = i >= bars.len();
        // The last line too, once it is nearly full.
        if x > 0.0 && x < width && (!last || x > 0.7 * width) {
            let extra = (width - x) / line.bars.len() as f32;
            let mut shift = 0.0;
            for p in &mut line.bars {
                p.x += shift;
                p.x0 += shift;
                p.w += extra;
                shift += extra;
            }
        }
        out.push(line);
    }
    out
}

/// A glyph of the music font with its baseline at `baseline`.
fn glyph(p: &Pen<'_>, c: char, x: f32, baseline: f32, size: f32, color: Color32) {
    let g = p.layout_no_wrap(c.to_string(), FontId::new(size, fonts::music()), color);
    let base = g
        .rows
        .first()
        .and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y))
        .unwrap_or(size * 0.8);
    p.galley(pos2(x, baseline - base), g, color);
}

/// Treble-staff steps of the sharps and the flats of a key signature.
const SHARP_STEPS: [i32; 7] = [8, 5, 9, 6, 3, 7, 4];
const FLAT_STEPS: [i32; 7] = [4, 7, 3, 6, 2, 5, 1];

fn draw_header(p: &Pen<'_>, h: Header, bar: &Bar, x: f32, bottom: f32, treble: bool) {
    let mut x = x + 0.5 * p.sp;
    if h.clef {
        let c = if treble { '\u{1D11E}' } else { '\u{1D122}' };
        glyph(p, c, x, bottom, p.music_size(), INK);
        x += 3.5 * p.sp;
    }
    if h.key && bar.fifths != 0 {
        let shift = if treble { 0 } else { -2 };
        let (steps, c) = if bar.fifths > 0 {
            (&SHARP_STEPS, '\u{266F}')
        } else {
            (&FLAT_STEPS, '\u{266D}')
        };
        for s in steps.iter().take(usize::from(bar.fifths.unsigned_abs())) {
            let y = p.y_of(bottom, s + shift);
            glyph(p, c, x, y + GLYPH_CENTRE * p.sp, p.music_size(), INK);
            x += 1.1 * p.sp;
        }
        x += 0.5 * p.sp;
    }
    if h.time {
        let font = fonts::semibold(2.6 * p.sp);
        let cx = x + 1.0 * p.sp;
        p.text(
            pos2(cx, p.y_of(bottom, 6)),
            Align2::CENTER_CENTER,
            bar.meter.0.to_string(),
            font.clone(),
            INK,
        );
        p.text(
            pos2(cx, p.y_of(bottom, 2)),
            Align2::CENTER_CENTER,
            bar.meter.1.to_string(),
            font,
            INK,
        );
    }
}

fn staff_lines(p: &Pen<'_>, x0: f32, x1: f32, bottom: f32) {
    for l in 0..5 {
        let y = bottom - l as f32 * p.sp;
        p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.0, LINES));
    }
}

/// A head's centre and the symbol's stem, for beams and ties.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    x: f32,
    stem_x: f32,
    /// The stem's end at the head farthest from it.
    tip: f32,
    up: bool,
}

/// A tie waiting for the next symbol of its staff.
#[derive(Clone, Debug, Default)]
struct Ties {
    from: Vec<(Pos2, u8)>,
}

fn tie_arc(p: &Pen<'_>, a: Pos2, b: Pos2, below: bool) {
    let lift = if below { 0.8 * p.sp } else { -0.8 * p.sp };
    let mid = pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0 + lift);
    p.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
        [a, mid, b],
        false,
        Color32::TRANSPARENT,
        Stroke::new(1.2, INK),
    ));
}

fn rest_glyph(base: Base) -> Option<char> {
    match base {
        Base::Quarter => Some('\u{1D13D}'),
        Base::Eighth => Some('\u{1D13E}'),
        Base::Sixteenth => Some('\u{1D13F}'),
        Base::ThirtySecond => Some('\u{1D140}'),
        Base::Whole | Base::Half => None,
    }
}

/// One bar of one staff, from `left`.
fn draw_staff_bar(
    p: &Pen<'_>,
    syms: &[Symbol],
    bar: &Bar,
    placed: &Placed,
    left: f32,
    bottom: f32,
    ties: &mut Ties,
) {
    let (x0, w) = (left + placed.x0, placed.w);
    let x_of = |at: u32| x0 + placed.columns.at(at) * w;
    let mut drawn: Vec<Option<Drawn>> = Vec::with_capacity(syms.len());
    for (i, s) in syms.iter().enumerate() {
        let x = x_of(s.at);
        if s.heads.is_empty() {
            draw_rest(p, s, bar, x, x0, w, bottom);
            drawn.push(None);
            ties.from.clear();
            continue;
        }
        let d = draw_note(p, s, x, bottom);
        // Ties from the symbol before.
        let pending = std::mem::take(&mut ties.from);
        for h in &s.heads {
            if let Some((from, _)) = pending.iter().find(|(_, k)| *k == h.key) {
                let y = p.y_of(bottom, i32::from(h.step));
                tie_arc(
                    p,
                    pos2(from.x + 0.8 * p.sp, from.y),
                    pos2(x - 0.2 * p.sp, y),
                    !d.up,
                );
            }
        }
        if s.tie {
            ties.from = s
                .heads
                .iter()
                .map(|h| (pos2(x, p.y_of(bottom, i32::from(h.step))), h.key))
                .collect();
        }
        // A triplet's "3", over the first of its run in a beat.
        let starts_run = s.value.triplet
            && (i == 0
                || syms.get(i - 1).is_none_or(|q| {
                    !q.value.triplet || q.at / UNITS_PER_QUARTER != s.at / UNITS_PER_QUARTER
                }));
        if starts_run {
            let y = if d.up {
                d.tip - 0.8 * p.sp
            } else {
                p.y_of(bottom, 10)
            };
            p.text(
                pos2(x + 0.6 * p.sp, y),
                Align2::CENTER_BOTTOM,
                "3",
                fonts::medium(1.4 * p.sp),
                INK,
            );
        }
        drawn.push(Some(d));
    }
    draw_beams_and_flags(p, syms, &drawn, bottom);
}

fn draw_rest(p: &Pen<'_>, s: &Symbol, bar: &Bar, x: f32, x0: f32, w: f32, bottom: f32) {
    let whole_bar = s.at == 0 && s.value.units == bar.length;
    match (whole_bar, s.value.base) {
        (true, _) | (_, Base::Whole) => {
            let cx = if whole_bar {
                x0 + w / 2.0
            } else {
                x + 0.6 * p.sp
            };
            let top = p.y_of(bottom, 6);
            p.rect_filled(
                Rect::from_min_max(
                    pos2(cx - 0.6 * p.sp, top),
                    pos2(cx + 0.6 * p.sp, top + 0.5 * p.sp),
                ),
                0.0,
                INK,
            );
        }
        (_, Base::Half) => {
            let y = p.y_of(bottom, 4);
            p.rect_filled(
                Rect::from_min_max(pos2(x, y - 0.5 * p.sp), pos2(x + 1.2 * p.sp, y)),
                0.0,
                INK,
            );
        }
        (_, base) => {
            if let Some(c) = rest_glyph(base) {
                glyph(p, c, x, bottom, p.music_size(), INK);
            }
        }
    }
    if !whole_bar && s.value.dots > 0 {
        p.circle_filled(pos2(x + 1.8 * p.sp, p.y_of(bottom, 5)), 0.18 * p.sp, INK);
    }
}

fn draw_note(p: &Pen<'_>, s: &Symbol, x: f32, bottom: f32) -> Drawn {
    let steps: Vec<i32> = s.heads.iter().map(|h| i32::from(h.step)).collect();
    let lo = steps.iter().copied().min().unwrap_or(4);
    let hi = steps.iter().copied().max().unwrap_or(4);
    // Ledger lines.
    let ledger = |step: i32| {
        let y = p.y_of(bottom, step);
        p.line_segment(
            [pos2(x - 0.4 * p.sp, y), pos2(x + 1.7 * p.sp, y)],
            Stroke::new(1.0, LINES),
        );
    };
    let mut l = -2;
    while l >= lo {
        ledger(l);
        l -= 2;
    }
    let mut l = 10;
    while l <= hi {
        ledger(l);
        l += 2;
    }
    let filled = !matches!(s.value.base, Base::Whole | Base::Half);
    let radius = vec2(0.65 * p.sp, 0.45 * p.sp);
    let hx = x + 0.65 * p.sp;
    let mut previous: Option<i32> = None;
    for h in &s.heads {
        let step = i32::from(h.step);
        // A second apart from the head under it goes to the side.
        let side = previous.is_some_and(|q| step - q == 1);
        previous = if side { None } else { Some(step) };
        let c = pos2(
            if side { hx + 1.25 * p.sp } else { hx },
            p.y_of(bottom, step),
        );
        if filled {
            p.add(egui::Shape::ellipse_filled(c, radius, INK));
        } else {
            p.add(egui::Shape::ellipse_stroke(
                c,
                radius,
                Stroke::new(1.4, INK),
            ));
        }
        if let Some(a) = h.accidental {
            let g = match a {
                Accidental::Sharp => '\u{266F}',
                Accidental::Flat => '\u{266D}',
                Accidental::Natural => '\u{266E}',
            };
            glyph(
                p,
                g,
                x - 1.3 * p.sp,
                c.y + GLYPH_CENTRE * p.sp,
                p.music_size(),
                INK,
            );
        }
        if s.value.dots > 0 {
            let dy = if step % 2 == 0 { -p.sp / 2.0 } else { 0.0 };
            p.circle_filled(pos2(hx + 1.3 * p.sp, c.y + dy), 0.18 * p.sp, INK);
        }
    }
    let up = (lo + hi) < 8;
    let stem_x = if up { hx + 0.6 * p.sp } else { hx - 0.6 * p.sp };
    let tip = if up {
        p.y_of(bottom, hi) - 3.5 * p.sp
    } else {
        p.y_of(bottom, lo) + 3.5 * p.sp
    };
    Drawn { x, stem_x, tip, up }
}

/// Stems, then beams for beamed runs and flags for the rest.
fn draw_beams_and_flags(p: &Pen<'_>, syms: &[Symbol], drawn: &[Option<Drawn>], bottom: f32) {
    let stem = |d: &Drawn, end: f32, s: &Symbol| {
        let heads: Vec<f32> = s
            .heads
            .iter()
            .map(|h| p.y_of(bottom, i32::from(h.step)))
            .collect();
        let from = if d.up {
            heads.iter().copied().fold(f32::MIN, f32::max)
        } else {
            heads.iter().copied().fold(f32::MAX, f32::min)
        };
        p.line_segment(
            [pos2(d.stem_x, from), pos2(d.stem_x, end)],
            Stroke::new(1.2, INK),
        );
    };
    let mut i = 0;
    while i < syms.len() {
        let (Some(s), Some(Some(d))) = (syms.get(i), drawn.get(i)) else {
            i += 1;
            continue;
        };
        if s.value.base == Base::Whole {
            i += 1;
            continue;
        }
        let Some(group) = s.beam else {
            stem(d, d.tip, s);
            let dir = if d.up { 1.0 } else { -1.0 };
            for f in 0..s.value.base.flags() {
                let y = d.tip + f as f32 * 0.8 * p.sp * dir;
                p.line_segment(
                    [
                        pos2(d.stem_x, y),
                        pos2(d.stem_x + p.sp, y + 1.4 * p.sp * dir),
                    ],
                    Stroke::new(1.6, INK),
                );
            }
            i += 1;
            continue;
        };
        let mut j = i;
        while syms.get(j).is_some_and(|q| q.beam == Some(group)) {
            j += 1;
        }
        let run: Vec<(&Symbol, Drawn)> = (i..j)
            .filter_map(|k| Some((syms.get(k)?, (*drawn.get(k)?)?)))
            .collect();
        let up = run.iter().filter(|(_, d)| d.up).count() * 2 >= run.len();
        // Every stem of the run points one way; the beam clears every head.
        let tips: Vec<(f32, f32)> = run
            .iter()
            .map(|(s, d)| {
                let ys = s.heads.iter().map(|h| p.y_of(bottom, i32::from(h.step)));
                let x = if up {
                    d.x + 1.25 * p.sp
                } else {
                    d.x + 0.05 * p.sp
                };
                let y = if up {
                    ys.fold(f32::MAX, f32::min) - 3.5 * p.sp
                } else {
                    ys.fold(f32::MIN, f32::max) + 3.5 * p.sp
                };
                (x, y)
            })
            .collect();
        let level = if up {
            tips.iter().map(|t| t.1).fold(f32::MAX, f32::min)
        } else {
            tips.iter().map(|t| t.1).fold(f32::MIN, f32::max)
        };
        for ((s, d), (x, _)) in run.iter().zip(&tips) {
            let d = Drawn {
                stem_x: *x,
                up,
                ..*d
            };
            stem(&d, level, s);
        }
        let dir = if up { 1.0 } else { -1.0 };
        let thick = 0.45 * p.sp;
        let beam_at = |x0: f32, x1: f32, n: u8| {
            let y = level + f32::from(n) * 0.75 * p.sp * dir;
            let r = Rect::from_min_max(
                pos2(x0, y.min(y + thick * dir)),
                pos2(x1, y.max(y + thick * dir)),
            );
            p.rect_filled(r, 0.0, INK);
        };
        if let (Some(first), Some(last)) = (tips.first(), tips.last()) {
            beam_at(first.0, last.0, 0);
        }
        // Further beams between neighbours that both carry them.
        for (k, pair) in run.windows(2).enumerate() {
            let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let n = a.0.value.base.flags().min(b.0.value.base.flags());
            if let (Some(xa), Some(xb)) = (tips.get(k), tips.get(k + 1)) {
                for level in 1..n {
                    beam_at(xa.0, xb.0, level);
                }
            }
        }
        i = j;
    }
}

/// Draws one line of bars at `origin`; gives each bar's rectangle.
fn draw_line(
    p: &Pen<'_>,
    origin: Pos2,
    score: &Score,
    line: &Line,
    width: f32,
    current: Option<usize>,
    reach: Reach,
) -> Vec<(usize, Rect)> {
    let (treble, bass, height) = geometry(score.staves, reach);
    let height = height * p.sp;
    let staves: Vec<(f32, bool)> = treble
        .map(|b| (origin.y + b * p.sp, true))
        .into_iter()
        .chain(bass.map(|b| (origin.y + b * p.sp, false)))
        .collect();
    let right = line
        .bars
        .last()
        .map_or(origin.x, |b| origin.x + b.x0 + b.w)
        .min(origin.x + width);
    let top = staves.first().map_or(origin.y, |s| s.0 - 4.0 * p.sp);
    let low = staves.last().map_or(origin.y, |s| s.0);
    let mut rects = Vec::new();
    for (k, placed) in line.bars.iter().enumerate() {
        let i = line.first + k;
        if score.bars.get(i).is_none() {
            continue;
        }
        let r = Rect::from_min_max(
            pos2(origin.x + placed.x0, origin.y),
            pos2(origin.x + placed.x0 + placed.w, origin.y + height),
        );
        if current == Some(i) {
            p.rect_filled(r, 4.0, theme::ACCENT.gamma_multiply(0.18));
        }
        rects.push((i, r));
    }
    for (bottom, _) in &staves {
        staff_lines(p, origin.x, right, *bottom);
    }
    p.line_segment(
        [pos2(origin.x, top), pos2(origin.x, low)],
        Stroke::new(1.4, LINES),
    );
    let mut ties: Vec<Ties> = vec![Ties::default(); staves.len()];
    for (k, placed) in line.bars.iter().enumerate() {
        let Some(bar) = score.bars.get(line.first + k) else {
            continue;
        };
        for (n, (bottom, is_treble)) in staves.iter().enumerate() {
            draw_header(
                p,
                placed.header,
                bar,
                origin.x + placed.x,
                *bottom,
                *is_treble,
            );
            let syms = if *is_treble { &bar.treble } else { &bar.bass };
            if let Some(t) = ties.get_mut(n) {
                draw_staff_bar(p, syms, bar, placed, origin.x, *bottom, t);
            }
        }
        let x = origin.x + placed.x0 + placed.w;
        p.line_segment([pos2(x, top), pos2(x, low)], Stroke::new(1.0, LINES));
    }
    // Ties that run on into the next line end at its edge.
    for t in &ties {
        for (from, _) in &t.from {
            tie_arc(
                p,
                pos2(from.x + 0.8 * p.sp, from.y),
                pos2(right, from.y),
                true,
            );
        }
    }
    rects
}

/// The song's score: which channel, what it was engraved from, its
/// lines for the width and the staff space they were laid out for.
#[derive(Default)]
pub struct ScoreView {
    song: Option<PathBuf>,
    channel: Option<u8>,
    engraved: Option<Engraved>,
    laid: Option<(f32, f32, Vec<Line>)>,
}

struct Engraved {
    channel: u8,
    quantum: Quantum,
    score: Arc<Score>,
    reach: Reach,
}

/// The height a view would take: the least that reads well, and the most
/// it has a use for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Want {
    pub least: f32,
    pub most: f32,
}

impl Want {
    fn of(units: f32, lines: usize) -> Want {
        let lines = lines.max(1) as f32;
        Want {
            least: HEAD + units * SPACE,
            most: HEAD + lines * units * SPACE_MAX + (lines - 1.0) * LINE_GAP,
        }
    }

    /// Two views side by side.
    pub fn beside(self, other: Want) -> Want {
        Want {
            least: self.least.max(other.least),
            most: self.most.max(other.most),
        }
    }
}

/// How many lines (one or two, at most `lines`) of `units` staff spaces
/// `height` shows whole, and their staff space.
fn fit_lines(height: f32, units: f32, lines: usize) -> (usize, f32) {
    let each = |n: f32| (height - (n - 1.0) * LINE_GAP) / (n * units);
    let (n, sp) = if lines > 1 && each(2.0) >= SPACE_TWO {
        (2, each(2.0))
    } else {
        (1, each(1.0))
    };
    // In quarters of a point, so a resize lays the lines out less often.
    (n, ((sp * 4.0).floor() / 4.0).clamp(SPACE_MIN, SPACE_MAX))
}

/// A view's own line and the room for its staves, inside `room`.
fn split(ui: &mut Ui, room: Rect) -> (Ui, Ui) {
    let at = (room.top() + HEAD).min(room.bottom());
    let mut part = |rect: Rect, layout| {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        child
    };
    let head = part(
        Rect::from_min_max(room.min, pos2(room.right(), at)),
        egui::Layout::left_to_right(egui::Align::Center),
    );
    let body = part(
        Rect::from_min_max(pos2(room.left(), at), room.max),
        egui::Layout::top_down(egui::Align::Min),
    );
    (head, body)
}

fn channel_name(f: &Frame<'_>, ch: u8, melody: Option<u8>) -> String {
    let id = if melody == Some(ch) {
        "score-channel-melody"
    } else {
        "score-channel-n"
    };
    f.t.tr_args(id, &[("ch", (u32::from(ch) + 1).into())])
}

/// The Score toggle of the song panel.
pub fn song_toggle(ui: &mut Ui, f: &Frame<'_>, height: f32) {
    let on = f.snap.config.score.show_song;
    let name = f.t.tr("song-score");
    let look = if on { Look::On } else { Look::Plain };
    if button(ui, &name, &name, true, look, vec2(0.0, height)).clicked() {
        edit_config(f, |c| c.score.show_song = !on);
    }
}

fn engrave_song(s: &SongScore, ch: u8, quantum: Quantum, max_bars: u32) -> Score {
    let notes: &[ScoreNote] = s.channels.get(usize::from(ch)).map_or(&[], Vec::as_slice);
    engrave(&ScoreInput {
        notes,
        ticks_per_quarter: s.ticks_per_quarter,
        meters: &s.meters,
        keys: &s.keys,
        quantum,
        length: s.length,
        staves: None,
        max_bars,
    })
}

/// The line to show while the song plays (R57): the current bar's, or
/// the next line once the last bar of a line is past its first half.
fn line_to_show(laid: &[Line], cur: usize, beat: u32, beats: u32) -> usize {
    let at = laid
        .iter()
        .position(|l| cur >= l.first && cur < l.first + l.bars.len())
        .unwrap_or(0);
    let last_of_line = laid
        .get(at)
        .is_some_and(|l| cur + 1 == l.first + l.bars.len());
    if last_of_line && beat * 2 > beats && at + 1 < laid.len() {
        at + 1
    } else {
        at
    }
}

/// Where line `line` starts in the scroll area: rows sit `spacing` apart.
fn row_offset(line: usize, row_h: f32, spacing: f32) -> f32 {
    line as f32 * (row_h + spacing)
}

/// The channels with notes.
fn with_notes(data: &SongScore) -> impl Iterator<Item = u8> + '_ {
    (0u8..16).filter(|c| {
        data.channels
            .get(usize::from(*c))
            .is_some_and(|n| !n.is_empty())
    })
}

/// Follows the song, the channel chosen and the shortest note, and says
/// what height the score in `width` would take.
pub fn prepare_song(f: &Frame<'_>, view: &mut ScoreView, width: f32) -> Want {
    let Some(song) = f.snap.song.as_ref() else {
        return Want::default();
    };
    if view.song.as_ref() != Some(&song.path) {
        *view = ScoreView {
            song: Some(song.path.clone()),
            ..ScoreView::default()
        };
    }
    let Some(data) = song.score.as_ref() else {
        return Want {
            least: HEAD,
            most: HEAD,
        };
    };
    let channel = view
        .channel
        .or(data.melody)
        .or_else(|| with_notes(data).next())
        .unwrap_or(0);
    let quantum = f.snap.config.score.quantum;
    if view
        .engraved
        .as_ref()
        .is_none_or(|e| e.channel != channel || e.quantum != quantum)
    {
        let max_bars = f.snap.config.score.max_bars;
        let score = engrave_song(data, channel, quantum, max_bars);
        if score.truncated {
            tracing::warn!(
                "{}: the score stops after {max_bars} bars (score.max_bars)",
                song.path.display()
            );
        }
        view.engraved = Some(Engraved {
            channel,
            quantum,
            reach: Reach::of(&score),
            score: Arc::new(score),
        });
        view.laid = None;
    }
    let Some(e) = view.engraved.as_ref() else {
        return Want::default();
    };
    let (_, _, units) = geometry(e.score.staves, e.reach);
    Want::of(units, line_count(&e.score.bars, width))
}

/// One when the bars fit a line of `width` at the usual staff space, else
/// two (the most the view shows at a time).
fn line_count(bars: &[Bar], width: f32) -> usize {
    let mut x = 0.0;
    for (i, bar) in bars.iter().enumerate() {
        x += header_for(bars, i, i == 0).width(bar, SPACE) + Columns::spaced(bar).1 * SPACE;
        if x > width {
            return 2;
        }
    }
    1
}

/// The song's score over `room` (R55–R57), after [`prepare_song`]: the
/// staves as large as show whole.
pub fn show_song(ui: &mut Ui, f: &Frame<'_>, view: &mut ScoreView, room: Rect) {
    let Some(song) = f.snap.song.as_ref() else {
        return;
    };
    let (mut head, mut ui) = split(ui, room);
    let Some(data) = song.score.as_ref() else {
        head.label(f.t.tr("score-none"));
        return;
    };
    let Some(e) = view.engraved.as_ref() else {
        return;
    };
    let (score, reach) = (Arc::clone(&e.score), e.reach);
    let mut chosen = e.channel;
    egui::ComboBox::new("score-channel", f.t.tr("score-channel"))
        .selected_text(channel_name(f, chosen, data.melody))
        .show_ui(&mut head, |ui| {
            for c in with_notes(data) {
                ui.selectable_value(&mut chosen, c, channel_name(f, c, data.melody));
            }
        });
    if chosen != e.channel {
        // Engraved with the next frame's layout.
        view.channel = Some(chosen);
        head.ctx().request_repaint();
    }
    if score.truncated {
        let max_bars = f.snap.config.score.max_bars;
        head.add_space(12.0);
        head.label(f.t.tr_args("score-truncated", &[("bars", max_bars.into())]));
    }
    let body = ui.max_rect();
    ui.spacing_mut().item_spacing.y = LINE_GAP;
    let (_, _, units) = geometry(score.staves, reach);
    let width = body.width();
    let (shown, sp) = fit_lines(body.height(), units, line_count(&score.bars, width));
    let width = width.max(20.0 * sp);
    if view
        .laid
        .as_ref()
        .is_none_or(|(w, s, _)| (*w - width).abs() > 0.5 || *s != sp)
    {
        view.laid = Some((width, sp, lines(&score.bars, width, sp)));
    }
    let Some((_, _, laid)) = view.laid.as_ref() else {
        return;
    };
    let tel = f.c.telemetry();
    let playing = SongState::from_u32(tel.song_state()) == SongState::Playing;
    let current = tel.song_bar().checked_sub(1).map(|b| b as usize);
    let row_h = units * sp;
    let height = shown as f32 * row_h + (shown as f32 - 1.0) * LINE_GAP;
    let mut area = egui::ScrollArea::vertical()
        .id_salt("song-score")
        .max_height(height)
        .min_scrolled_height(0.0)
        .auto_shrink([false, true]);
    if playing && let Some(cur) = current {
        let beats = score.bars.get(cur).map_or(4, |b| u32::from(b.meter.0));
        let show = line_to_show(laid, cur, tel.song_beat(), beats);
        area = area.vertical_scroll_offset(row_offset(show, row_h, LINE_GAP));
    }
    area.show_rows(&mut ui, row_h, laid.len(), |ui, range| {
        for k in range {
            let Some(line) = laid.get(k) else {
                continue;
            };
            let (rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
            let pen = Pen {
                painter: ui.painter(),
                sp,
            };
            let rects = draw_line(&pen, rect.min, &score, line, width, current, reach);
            for (i, r) in rects {
                let label = f.t.tr_args("score-bar", &[("bar", (i as u32 + 1).into())]);
                let resp = ui.interact(r, ui.scope_id().with(("score-bar", i)), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                if resp.clicked() && !playing {
                    f.send(Command::Song(SongRequest::Seek(i as u32 + 1)));
                }
            }
        }
    });
}

/// What the player plays, as it sounds (R58): each held key's start and,
/// once let go, its end, in seconds of the interface's clock.
#[derive(Default)]
pub struct LiveStaff {
    held: [u64; 2],
    notes: Vec<(f64, Option<f64>, u8)>,
}

/// The Live staff toggle.
pub fn live_toggle(ui: &mut Ui, f: &Frame<'_>) {
    let on = f.snap.config.score.show_live;
    let name = f.t.tr("live-staff");
    let look = if on { Look::On } else { Look::Plain };
    if button(ui, &name, &name, true, look, egui::Vec2::ZERO)
        .on_hover_text(f.t.tr("live-staff-help"))
        .clicked()
    {
        edit_config(f, |c| c.score.show_live = !on);
    }
}

impl LiveStaff {
    /// Follows the held keys to `now`.
    fn follow(&mut self, keys: [u64; 2], now: f64) {
        for (w, (&new, old)) in keys.iter().zip(self.held.iter_mut()).enumerate() {
            let changed = new ^ *old;
            for bit in 0..64u8 {
                if changed & (1 << bit) == 0 {
                    continue;
                }
                let key = (w as u8) * 64 + bit;
                if new & (1 << bit) != 0 {
                    self.notes.push((now, None, key));
                } else if let Some(n) = self
                    .notes
                    .iter_mut()
                    .rev()
                    .find(|n| n.2 == key && n.1.is_none())
                {
                    n.1 = Some(now);
                }
            }
            *old = new;
        }
    }
}

/// The height the live staff would take.
pub fn live_want() -> Want {
    Want::of(geometry(Staves::Grand, LIVE_REACH).2, 1)
}

/// The live staff over `room`, above the keyboard (R58), as large as
/// shows whole.
pub fn show_live(ui: &mut Ui, f: &Frame<'_>, live: &mut LiveStaff, room: Rect) {
    let tel = f.c.telemetry();
    let now = ui.input(|i| i.time);
    live.follow(tel.keys(), now);
    // The quarter note's length: the song's or the style's tempo while
    // either plays, else one bar of four quarters per two seconds.
    let tempo = if SongState::from_u32(tel.song_state()) == SongState::Playing {
        tel.song_tempo()
    } else if tel.bar() > 0 {
        tel.tempo()
    } else {
        0
    };
    let quarter = if tempo > 0 {
        6000.0 / f64::from(tempo)
    } else {
        0.5
    };
    let bars = u32::from(f.snap.config.score.live_bars.max(1));
    let bar_s = 4.0 * quarter;
    let current = (now / bar_s).floor();
    let start = (current - f64::from(bars) + 1.0) * bar_s;
    live.notes.retain(|n| n.1.is_none_or(|end| end > start));
    const TPQ: f64 = 480.0;
    let to_tick = |t: f64| (((t - start) / quarter) * TPQ).max(0.0) as u64;
    let notes: Vec<ScoreNote> = live
        .notes
        .iter()
        .map(|n| ScoreNote {
            start: to_tick(n.0),
            end: to_tick(n.1.unwrap_or(now)).max(to_tick(n.0) + 1),
            key: n.2,
        })
        .collect();
    let score = engrave(&ScoreInput {
        notes: &notes,
        ticks_per_quarter: TPQ as u32,
        meters: &[(0, 4, 4)],
        keys: &[(0, 0)],
        quantum: f.snap.config.score.quantum,
        length: u64::from(bars) * 4 * TPQ as u64,
        staves: Some(Staves::Grand),
        max_bars: bars,
    });
    let chord = format::chord_from_code(tel.chord()).map(format::chord_name);
    let (mut head, mut ui) = split(ui, room);
    head.label(
        egui::RichText::new(f.t.tr("live-staff"))
            .font(fonts::semibold(11.0))
            .color(theme::NEUTRAL_500),
    );
    if let Some(c) = chord {
        head.label(
            egui::RichText::new(c)
                .font(fonts::semibold(18.0))
                .color(INK),
        );
    }
    let (_, _, units) = geometry(Staves::Grand, LIVE_REACH);
    let (_, sp) = fit_lines(ui.max_rect().height(), units, 1);
    let width = ui.available_width().max(20.0 * sp);
    let (rect, _) = ui.allocate_exact_size(vec2(width, units * sp), Sense::hover());
    // One line of exactly `bars` bars, sharing the width left by the
    // headers.
    let headers: Vec<Header> = (0..score.bars.len())
        .map(|i| header_for(&score.bars, i, i == 0))
        .collect();
    let header_w: f32 = headers
        .iter()
        .zip(&score.bars)
        .map(|(h, b)| h.width(b, sp))
        .sum();
    let each = ((width - header_w) / score.bars.len().max(1) as f32).max(4.0 * sp);
    let mut x = 0.0;
    let mut placed = Vec::new();
    for (h, b) in headers.iter().zip(&score.bars) {
        let hw = h.width(b, sp);
        placed.push(Placed {
            header: *h,
            x,
            x0: x + hw,
            w: each,
            columns: Columns::even(b.length),
        });
        x += hw + each;
    }
    let line = Line {
        first: 0,
        bars: placed,
    };
    let pen = Pen {
        painter: ui.painter(),
        sp,
    };
    let _ = draw_line(&pen, rect.min, &score, &line, width, None, LIVE_REACH);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(first: usize, n: usize) -> Line {
        let bar = Placed {
            header: Header::default(),
            x: 0.0,
            x0: 0.0,
            w: 1.0,
            columns: Columns::default(),
        };
        Line {
            first,
            bars: vec![bar; n],
        }
    }

    #[test]
    fn r57_the_view_turns_in_the_second_half_of_a_lines_last_bar() {
        let laid = [line(0, 3), line(3, 3)];
        assert_eq!(line_to_show(&laid, 1, 4, 4), 0);
        assert_eq!(line_to_show(&laid, 2, 2, 4), 0);
        assert_eq!(line_to_show(&laid, 2, 3, 4), 1);
        assert_eq!(line_to_show(&laid, 4, 1, 4), 1);
        // The last line has nowhere to turn to.
        assert_eq!(line_to_show(&laid, 5, 4, 4), 1);
    }

    #[test]
    fn r57_the_followed_line_counts_the_space_between_rows() {
        assert_eq!(row_offset(0, 96.0, 4.0), 0.0);
        assert_eq!(row_offset(30, 96.0, 4.0), 3000.0);
    }

    #[test]
    fn crowded_symbols_keep_their_room() {
        let notes: Vec<ScoreNote> = (0..16)
            .map(|i| ScoreNote {
                start: i * 120,
                end: (i + 1) * 120,
                key: if i % 2 == 0 { 72 } else { 73 },
            })
            .collect();
        let score = engrave(&ScoreInput {
            notes: &notes,
            ticks_per_quarter: 480,
            meters: &[(0, 4, 4)],
            keys: &[(0, 0)],
            quantum: Quantum::Sixteenth,
            length: 1920,
            staves: None,
            max_bars: 1,
        });
        let bar = score.bars.first().expect("a bar");
        let (columns, spaces) = Columns::spaced(bar);
        for pair in bar.treble.windows(2) {
            let gap = (columns.at(pair[1].at) - columns.at(pair[0].at)) * spaces;
            let marked = pair[1].heads.iter().any(|h| h.accidental.is_some());
            assert!(gap >= if marked { 3.4 } else { 2.0 }, "{gap} {marked}");
        }
        assert!(columns.at(bar.length) < 1.0);
    }
}
