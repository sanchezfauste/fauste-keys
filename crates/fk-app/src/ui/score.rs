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

/// The staff space, points.
const SP: f32 = 8.0;
/// Where the font centres a note's glyphs above their baseline, in staff
/// spaces (134 of the 250 units of a space).
const GLYPH_CENTRE: f32 = 0.536;
const INK: Color32 = theme::TEXT;
const LINES: Color32 = theme::NEUTRAL_500;

/// The bottom lines of a row's staves (from the row's top) and its height.
fn geometry(staves: Staves) -> (Option<f32>, Option<f32>, f32) {
    match staves {
        Staves::Treble => (Some(8.0 * SP), None, 12.0 * SP),
        Staves::Bass => (None, Some(8.0 * SP), 12.0 * SP),
        Staves::Grand => (Some(8.0 * SP), Some(17.0 * SP), 21.0 * SP),
    }
}

fn y_of(bottom: f32, step: i32) -> f32 {
    bottom - step as f32 * SP / 2.0
}

/// What a bar starts with: a clef, a key signature, a time signature.
#[derive(Clone, Copy, Debug, Default)]
struct Header {
    clef: bool,
    key: bool,
    time: bool,
}

impl Header {
    fn width(self, bar: &Bar) -> f32 {
        let mut w = 0.0;
        if self.clef {
            w += 3.5 * SP;
        }
        if self.key && bar.fifths != 0 {
            w += f32::from(bar.fifths.unsigned_abs()) * 1.1 * SP + 0.5 * SP;
        }
        if self.time {
            w += 2.5 * SP;
        }
        w
    }
}

/// A bar's place in its line.
#[derive(Clone, Copy, Debug)]
struct Placed {
    header: Header,
    /// The bar's left edge, from the line's left.
    x: f32,
    /// Where its notes start, and their width.
    x0: f32,
    w: f32,
}

#[derive(Clone, Debug)]
struct Line {
    first: usize,
    bars: Vec<Placed>,
}

fn content_width(bar: &Bar) -> f32 {
    let n = bar.treble.len().max(bar.bass.len()) as f32;
    (bar.length as f32 * SP * 0.16).max(n * SP * 2.4) + 2.0 * SP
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

/// Bars packed into lines of `width`, each line but the last stretched
/// to fill it.
fn lines(bars: &[Bar], width: f32) -> Vec<Line> {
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
            let hw = header.width(bar);
            let w = content_width(bar);
            if !line.bars.is_empty() && x + hw + w > width {
                break;
            }
            line.bars.push(Placed {
                header,
                x,
                x0: x + hw,
                w,
            });
            x += hw + w;
            i += 1;
        }
        let last = i >= bars.len();
        if !last && x > 0.0 && x < width {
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
fn glyph(p: &Painter, c: char, x: f32, baseline: f32, size: f32, color: Color32) {
    let g = p.layout_no_wrap(c.to_string(), FontId::new(size, fonts::music()), color);
    let base = g
        .rows
        .first()
        .and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y))
        .unwrap_or(size * 0.8);
    p.galley(pos2(x, baseline - base), g, color);
}

fn music_size() -> f32 {
    4.0 * SP
}

/// Treble-staff steps of the sharps and the flats of a key signature.
const SHARP_STEPS: [i32; 7] = [8, 5, 9, 6, 3, 7, 4];
const FLAT_STEPS: [i32; 7] = [4, 7, 3, 6, 2, 5, 1];

fn draw_header(p: &Painter, h: Header, bar: &Bar, x: f32, bottom: f32, treble: bool) {
    let mut x = x + 0.5 * SP;
    if h.clef {
        let c = if treble { '\u{1D11E}' } else { '\u{1D122}' };
        glyph(p, c, x, bottom, music_size(), INK);
        x += 3.5 * SP;
    }
    if h.key && bar.fifths != 0 {
        let shift = if treble { 0 } else { -2 };
        let (steps, c) = if bar.fifths > 0 {
            (&SHARP_STEPS, '\u{266F}')
        } else {
            (&FLAT_STEPS, '\u{266D}')
        };
        for s in steps.iter().take(usize::from(bar.fifths.unsigned_abs())) {
            let y = y_of(bottom, s + shift);
            glyph(p, c, x, y + GLYPH_CENTRE * SP, music_size(), INK);
            x += 1.1 * SP;
        }
        x += 0.5 * SP;
    }
    if h.time {
        let font = fonts::semibold(2.6 * SP);
        let cx = x + 1.0 * SP;
        p.text(
            pos2(cx, y_of(bottom, 6)),
            Align2::CENTER_CENTER,
            bar.meter.0.to_string(),
            font.clone(),
            INK,
        );
        p.text(
            pos2(cx, y_of(bottom, 2)),
            Align2::CENTER_CENTER,
            bar.meter.1.to_string(),
            font,
            INK,
        );
    }
}

fn staff_lines(p: &Painter, x0: f32, x1: f32, bottom: f32) {
    for l in 0..5 {
        let y = bottom - l as f32 * SP;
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

fn tie_arc(p: &Painter, a: Pos2, b: Pos2, below: bool) {
    let lift = if below { 0.8 * SP } else { -0.8 * SP };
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

/// One bar of one staff.
fn draw_staff_bar(
    p: &Painter,
    syms: &[Symbol],
    bar: &Bar,
    x0: f32,
    w: f32,
    bottom: f32,
    ties: &mut Ties,
) {
    let len = bar.length.max(1) as f32;
    let x_of = |at: u32| x0 + SP + at as f32 / len * (w - 2.5 * SP);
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
                let y = y_of(bottom, i32::from(h.step));
                tie_arc(
                    p,
                    pos2(from.x + 0.8 * SP, from.y),
                    pos2(x - 0.2 * SP, y),
                    !d.up,
                );
            }
        }
        if s.tie {
            ties.from = s
                .heads
                .iter()
                .map(|h| (pos2(x, y_of(bottom, i32::from(h.step))), h.key))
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
                d.tip - 0.8 * SP
            } else {
                y_of(bottom, 10)
            };
            p.text(
                pos2(x + 0.6 * SP, y),
                Align2::CENTER_BOTTOM,
                "3",
                fonts::medium(1.4 * SP),
                INK,
            );
        }
        drawn.push(Some(d));
    }
    draw_beams_and_flags(p, syms, &drawn, bottom);
}

fn draw_rest(p: &Painter, s: &Symbol, bar: &Bar, x: f32, x0: f32, w: f32, bottom: f32) {
    let whole_bar = s.at == 0 && s.value.units == bar.length;
    match (whole_bar, s.value.base) {
        (true, _) | (_, Base::Whole) => {
            let cx = if whole_bar {
                x0 + w / 2.0
            } else {
                x + 0.6 * SP
            };
            let top = y_of(bottom, 6);
            p.rect_filled(
                Rect::from_min_max(
                    pos2(cx - 0.6 * SP, top),
                    pos2(cx + 0.6 * SP, top + 0.5 * SP),
                ),
                0.0,
                INK,
            );
        }
        (_, Base::Half) => {
            let y = y_of(bottom, 4);
            p.rect_filled(
                Rect::from_min_max(pos2(x, y - 0.5 * SP), pos2(x + 1.2 * SP, y)),
                0.0,
                INK,
            );
        }
        (_, base) => {
            if let Some(c) = rest_glyph(base) {
                glyph(p, c, x, bottom, music_size(), INK);
            }
        }
    }
    if !whole_bar && s.value.dots > 0 {
        p.circle_filled(pos2(x + 1.8 * SP, y_of(bottom, 5)), 0.18 * SP, INK);
    }
}

fn draw_note(p: &Painter, s: &Symbol, x: f32, bottom: f32) -> Drawn {
    let steps: Vec<i32> = s.heads.iter().map(|h| i32::from(h.step)).collect();
    let lo = steps.iter().copied().min().unwrap_or(4);
    let hi = steps.iter().copied().max().unwrap_or(4);
    // Ledger lines.
    let ledger = |step: i32| {
        let y = y_of(bottom, step);
        p.line_segment(
            [pos2(x - 0.4 * SP, y), pos2(x + 1.7 * SP, y)],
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
    let radius = vec2(0.65 * SP, 0.45 * SP);
    let hx = x + 0.65 * SP;
    let mut previous: Option<i32> = None;
    for h in &s.heads {
        let step = i32::from(h.step);
        // A second apart from the head under it goes to the side.
        let side = previous.is_some_and(|q| step - q == 1);
        previous = if side { None } else { Some(step) };
        let c = pos2(if side { hx + 1.25 * SP } else { hx }, y_of(bottom, step));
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
                x - 1.3 * SP,
                c.y + GLYPH_CENTRE * SP,
                music_size(),
                INK,
            );
        }
        if s.value.dots > 0 {
            let dy = if step % 2 == 0 { -SP / 2.0 } else { 0.0 };
            p.circle_filled(pos2(hx + 1.3 * SP, c.y + dy), 0.18 * SP, INK);
        }
    }
    let up = (lo + hi) < 8;
    let stem_x = if up { hx + 0.6 * SP } else { hx - 0.6 * SP };
    let tip = if up {
        y_of(bottom, hi) - 3.5 * SP
    } else {
        y_of(bottom, lo) + 3.5 * SP
    };
    Drawn { x, stem_x, tip, up }
}

/// Stems, then beams for beamed runs and flags for the rest.
fn draw_beams_and_flags(p: &Painter, syms: &[Symbol], drawn: &[Option<Drawn>], bottom: f32) {
    let stem = |d: &Drawn, end: f32, s: &Symbol| {
        let heads: Vec<f32> = s
            .heads
            .iter()
            .map(|h| y_of(bottom, i32::from(h.step)))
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
                let y = d.tip + f as f32 * 0.8 * SP * dir;
                p.line_segment(
                    [pos2(d.stem_x, y), pos2(d.stem_x + SP, y + 1.4 * SP * dir)],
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
                let ys = s.heads.iter().map(|h| y_of(bottom, i32::from(h.step)));
                let x = if up { d.x + 1.25 * SP } else { d.x + 0.05 * SP };
                let y = if up {
                    ys.fold(f32::MAX, f32::min) - 3.5 * SP
                } else {
                    ys.fold(f32::MIN, f32::max) + 3.5 * SP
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
        let thick = 0.45 * SP;
        let beam_at = |x0: f32, x1: f32, n: u8| {
            let y = level + f32::from(n) * 0.75 * SP * dir;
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
    p: &Painter,
    origin: Pos2,
    score: &Score,
    line: &Line,
    width: f32,
    current: Option<usize>,
) -> Vec<(usize, Rect)> {
    let (treble, bass, height) = geometry(score.staves);
    let staves: Vec<(f32, bool)> = treble
        .map(|b| (origin.y + b, true))
        .into_iter()
        .chain(bass.map(|b| (origin.y + b, false)))
        .collect();
    let right = line
        .bars
        .last()
        .map_or(origin.x, |b| origin.x + b.x0 + b.w)
        .min(origin.x + width);
    let top = staves.first().map_or(origin.y, |s| s.0 - 4.0 * SP);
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
                draw_staff_bar(p, syms, bar, origin.x + placed.x0, placed.w, *bottom, t);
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
                pos2(from.x + 0.8 * SP, from.y),
                pos2(right, from.y),
                true,
            );
        }
    }
    rects
}

/// The song's score: which channel, what it was engraved from, its
/// lines for the width they were laid out for.
#[derive(Default)]
pub struct ScoreView {
    song: Option<PathBuf>,
    channel: Option<u8>,
    engraved: Option<(u8, Quantum, Arc<Score>)>,
    laid: Option<(f32, Vec<Line>)>,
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
pub fn song_toggle(ui: &mut Ui, f: &Frame<'_>) {
    let on = f.snap.config.score.show_song;
    let name = f.t.tr("song-score");
    let look = if on { Look::On } else { Look::Plain };
    if button(ui, &name, &name, true, look, vec2(0.0, 28.0)).clicked() {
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

/// The song's score under the song panel (R55–R57).
pub fn show_song(ui: &mut Ui, f: &Frame<'_>, view: &mut ScoreView) {
    let Some(song) = f.snap.song.as_ref() else {
        return;
    };
    if view.song.as_ref() != Some(&song.path) {
        *view = ScoreView {
            song: Some(song.path.clone()),
            ..ScoreView::default()
        };
    }
    let Some(data) = song.score.as_ref() else {
        ui.label(f.t.tr("score-none"));
        return;
    };
    let with_notes: Vec<u8> = (0u8..16)
        .filter(|c| {
            data.channels
                .get(usize::from(*c))
                .is_some_and(|n| !n.is_empty())
        })
        .collect();
    let channel = view
        .channel
        .or(data.melody)
        .or(with_notes.first().copied())
        .unwrap_or(0);
    let mut chosen = channel;
    egui::ComboBox::new("score-channel", f.t.tr("score-channel"))
        .selected_text(channel_name(f, channel, data.melody))
        .show_ui(ui, |ui| {
            for c in &with_notes {
                ui.selectable_value(&mut chosen, *c, channel_name(f, *c, data.melody));
            }
        });
    if chosen != channel {
        view.channel = Some(chosen);
    }
    let quantum = f.snap.config.score.quantum;
    let fresh = view
        .engraved
        .as_ref()
        .is_some_and(|(c, q, _)| *c == chosen && *q == quantum);
    let max_bars = f.snap.config.score.max_bars;
    if !fresh {
        let score = engrave_song(data, chosen, quantum, max_bars);
        if score.truncated {
            tracing::warn!(
                "{}: the score stops after {max_bars} bars (score.max_bars)",
                song.path.display()
            );
        }
        view.engraved = Some((chosen, quantum, Arc::new(score)));
        view.laid = None;
    }
    let Some((_, _, score)) = view.engraved.as_ref() else {
        return;
    };
    let score = Arc::clone(score);
    if score.truncated {
        ui.label(f.t.tr_args("score-truncated", &[("bars", max_bars.into())]));
    }
    let width = ui.available_width().max(20.0 * SP);
    if view
        .laid
        .as_ref()
        .is_none_or(|(w, _)| (*w - width).abs() > 0.5)
    {
        view.laid = Some((width, lines(&score.bars, width)));
    }
    let Some((_, laid)) = view.laid.as_ref() else {
        return;
    };
    let tel = f.c.telemetry();
    let playing = SongState::from_u32(tel.song_state()) == SongState::Playing;
    let current = tel.song_bar().checked_sub(1).map(|b| b as usize);
    let (_, _, row_h) = geometry(score.staves);
    let mut area = egui::ScrollArea::vertical()
        .id_salt("song-score")
        .max_height(2.0 * row_h)
        .auto_shrink([false, true]);
    if playing && let Some(cur) = current {
        let beats = score.bars.get(cur).map_or(4, |b| u32::from(b.meter.0));
        let show = line_to_show(laid, cur, tel.song_beat(), beats);
        area = area.vertical_scroll_offset(row_offset(show, row_h, ui.spacing().item_spacing.y));
    }
    area.show_rows(ui, row_h, laid.len(), |ui, range| {
        for k in range {
            let Some(line) = laid.get(k) else {
                continue;
            };
            let (rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
            let rects = draw_line(ui.painter(), rect.min, &score, line, width, current);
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

/// The live staff above the keyboard (R58).
pub fn show_live(ui: &mut Ui, f: &Frame<'_>, live: &mut LiveStaff) {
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
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(f.t.tr("live-staff"))
                .font(fonts::semibold(11.0))
                .color(theme::NEUTRAL_500),
        );
        if let Some(c) = chord {
            ui.label(
                egui::RichText::new(c)
                    .font(fonts::semibold(18.0))
                    .color(INK),
            );
        }
    });
    let width = ui.available_width().max(20.0 * SP);
    let (_, _, row_h) = geometry(Staves::Grand);
    let (rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
    // One line of exactly `bars` bars, sharing the width left by the
    // headers.
    let headers: Vec<Header> = (0..score.bars.len())
        .map(|i| header_for(&score.bars, i, i == 0))
        .collect();
    let header_w: f32 = headers
        .iter()
        .zip(&score.bars)
        .map(|(h, b)| h.width(b))
        .sum();
    let each = ((width - header_w) / score.bars.len().max(1) as f32).max(4.0 * SP);
    let mut x = 0.0;
    let mut placed = Vec::new();
    for (h, b) in headers.iter().zip(&score.bars) {
        let hw = h.width(b);
        placed.push(Placed {
            header: *h,
            x,
            x0: x + hw,
            w: each,
        });
        x += hw + each;
    }
    let line = Line {
        first: 0,
        bars: placed,
    };
    let _ = draw_line(ui.painter(), rect.min, &score, &line, width, None);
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
}
