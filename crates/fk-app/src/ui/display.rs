//! The central display (cockpit panel design): a glass screen in a bezel
//! that gathers the keyboard's state — the style and its meter, the
//! registration last recalled and the MIDI and audio lamps along the top;
//! the chord, bar and beat with the beat lights, tempo, transpose and the
//! sections on the left; the three keyboard parts as tiles on the right;
//! the setlist and the bank along the bottom. A field never moves: its
//! digits sit in cells as wide as the widest digit.

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    pos2, vec2,
};
use fk_engine::audio::AudioStatus;
use fk_engine::conductor::Command;
use fk_model::chord_loop::LoopLight;
use fk_model::insert::InsertKind;
use fk_model::section::{BREAK, Section, Variation};
use fk_model::zones::KeyboardPart;

use super::app::Frame;
use super::parts::{self, PartsState};
use super::{fonts, format, theme};

/// The beat lights for a bar of `numerator` beats at `beat` (from 1; 0
/// when stopped): how many lights, from 1 to 12, and which one is lit (a
/// beat past the count lights the last).
pub fn beat_lights(numerator: u8, beat: u32) -> (usize, Option<usize>) {
    let count = usize::from(numerator.clamp(1, 12));
    let lit = (beat > 0).then(|| (beat as usize - 1).min(count - 1));
    (count, lit)
}

/// Where the beat lights go and how wide each is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightRow {
    /// Under the bar and beat instead of beside them.
    pub below: bool,
    pub width: f32,
    pub gap: f32,
}

/// The beat lights' row for `count` lights: beside the bar and beat when
/// `beside` points leave each light at least six wide, else under them
/// across `below` points; never wider than thirty (times `k`), never
/// under two.
pub fn light_row(beside: f32, below: f32, count: usize, k: f32) -> LightRow {
    let widest = 30.0 * k.max(1.0);
    let n = count.max(1) as f32;
    let each = |room: f32, gap: f32| (room - gap * (n - 1.0)) / n;
    let w = each(beside, 5.0);
    if w >= 6.0 {
        return LightRow {
            below: false,
            width: w.min(widest),
            gap: 5.0,
        };
    }
    let gap = if each(below, 3.0) >= 2.0 { 3.0 } else { 1.0 };
    LightRow {
        below: true,
        width: each(below, gap).clamp(2.0, widest),
        gap,
    }
}

/// The sections the section field shows as cells: the style's intros,
/// mains and endings, in that order; fills and the break are left out.
pub fn section_cells(sections: &[Section]) -> Vec<Section> {
    let rank = |s: &Section| match s {
        Section::Intro(v) => Some((0, v.index())),
        Section::Main(v) => Some((1, v.index())),
        Section::Ending(v) => Some((2, v.index())),
        Section::Fill { .. } => None,
    };
    let mut cells: Vec<Section> = sections
        .iter()
        .copied()
        .filter(|s| rank(s).is_some())
        .collect();
    cells.sort_by_key(rank);
    cells.dedup();
    cells
}

/// The top and bottom bars' height.
const BAR_H: f32 = 28.0;
/// The bezel around the glass.
const BEZEL: f32 = 7.0;
/// The tiles' column: its share of the display, between these.
const TILES_W: f32 = 300.0;
const TILES_MAX: f32 = 440.0;
const CELL: f32 = 22.0;
/// A tile's small keys: the sound arrows, the octave steps, FX and ARP.
const ARROW: f32 = 26.0;
const CHIP_H: f32 = 18.0;
/// The tile size its contents are drawn at their least size for.
const TILE: egui::Vec2 = egui::Vec2::new(282.0, 84.0);

/// Draws `text` from `at` (left, vertical centre), each ASCII digit in a
/// cell as wide as the widest digit; returns the width drawn.
pub(crate) fn digits(ui: &Ui, at: Pos2, text: &str, font: &FontId, color: Color32) -> f32 {
    let cell = ui.fonts_mut(|f| {
        ('0'..='9')
            .map(|c| f.glyph_width(font, c))
            .fold(0.0_f32, f32::max)
    });
    let painter = ui.painter();
    let mut x = at.x;
    for c in text.chars() {
        let w = if c.is_ascii_digit() {
            cell
        } else {
            ui.fonts_mut(|f| f.glyph_width(font, c))
        };
        painter.text(
            pos2(x + w / 2.0, at.y),
            Align2::CENTER_CENTER,
            c,
            font.clone(),
            color,
        );
        x += w;
    }
    x - at.x
}

/// An accessible, non-interactive name over `rect`.
fn name(ui: &mut Ui, rect: Rect, id: &str, text: &str) {
    let r = ui.interact(rect, ui.scope_id().with(id), Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

fn caption_at(ui: &Ui, at: Pos2, k: f32, text: &str) {
    ui.painter().text(
        at,
        Align2::LEFT_TOP,
        text,
        fonts::semibold(9.5 * k),
        theme::GLASS_LABEL,
    );
}

/// The glass the display is: dark, framed, with a faint reflection across
/// its upper part.
pub(crate) fn glass(ui: &Ui, rect: Rect) {
    let p = ui.painter();
    p.rect_filled(rect.expand(3.0), CornerRadius::same(6), theme::KEY_RIM);
    p.rect_stroke(
        rect.expand(3.0),
        CornerRadius::same(6),
        Stroke::new(1.0, theme::NEUTRAL_800),
        StrokeKind::Inside,
    );
    p.rect_filled(rect, CornerRadius::same(4), theme::GLASS);
    let reflection =
        Rect::from_min_max(rect.min, pos2(rect.max.x, rect.center().y)).shrink2(vec2(4.0, 2.0));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(reflection.left_top(), Color32::from_white_alpha(10));
    mesh.colored_vertex(reflection.right_top(), Color32::from_white_alpha(3));
    mesh.colored_vertex(reflection.left_bottom(), Color32::TRANSPARENT);
    mesh.colored_vertex(reflection.right_bottom(), Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(mesh);
}

/// The bezel the glass sits in: a dark frame with a highlight on its top
/// edge and a shadow under it.
fn bezel(ui: &Ui, rect: Rect) {
    let p = ui.painter();
    p.rect_filled(
        rect.translate(vec2(0.0, 3.0)),
        CornerRadius::same(10),
        Color32::from_black_alpha(110),
    );
    p.rect_filled(rect, CornerRadius::same(10), Color32::from_rgb(16, 17, 20));
    p.line_segment(
        [
            rect.left_top() + vec2(8.0, 0.5),
            rect.right_top() + vec2(-8.0, 0.5),
        ],
        Stroke::new(1.0, Color32::from_white_alpha(22)),
    );
}

/// The name of a section, as its button is named.
fn section_name(f: &Frame<'_>, s: Section) -> String {
    let t = f.t;
    let n = |v: Variation| u32::from(v.index()) + 1;
    match s {
        Section::Intro(v) => t.tr_args("section-intro", &[("n", n(v).into())]),
        Section::Main(v) => t.tr_args("section-main", &[("v", v.letter().to_string().into())]),
        Section::Ending(v) => t.tr_args("section-ending", &[("n", n(v).into())]),
        s if s == BREAK => t.tr("section-break"),
        Section::Fill { to, .. } => {
            t.tr_args("section-fill-to", &[("v", to.letter().to_string().into())])
        }
    }
}

/// A section's cell text: I1, A, E2.
fn cell_text(s: Section) -> String {
    match s {
        Section::Intro(v) => format!("I{}", v.index() + 1),
        Section::Main(v) => v.letter().to_string(),
        Section::Ending(v) => format!("E{}", v.index() + 1),
        Section::Fill { .. } => String::new(),
    }
}

/// `text`, cut short with "…" at a character boundary until `fits`
/// accepts it ("…" alone when nothing does).
pub fn elide(text: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(text) {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cut = format!("{}…", chars.iter().collect::<String>().trim_end());
        if fits(&cut) {
            return cut;
        }
    }
    "…".to_owned()
}

/// `text` cut short to `width` points in `font`.
pub(crate) fn fit(ui: &Ui, text: &str, font: &FontId, width: f32) -> String {
    elide(text, |t| text_width(ui, t, font) <= width)
}

fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.to_owned(), font.clone(), theme::TEXT)
            .size()
            .x
    })
}

/// The chord's font size: `base` points, smaller when the name is `wide`
/// points at `base` and its field leaves `room`, never under 20.
pub fn chord_size(wide: f32, room: f32, base: f32) -> f32 {
    if wide > room {
        (base * room / wide).max(20.0)
    } else {
        base
    }
}

/// The beat lights to draw: the song's meter while a song is in front
/// (`song`, its beats per bar; 0 until it has one, which counts four),
/// else the style's.
pub fn meter_beats(song: Option<u32>, style: Option<(u8, u8)>) -> u8 {
    match song {
        Some(0) => 4,
        Some(n) => u8::try_from(n).unwrap_or(u8::MAX),
        None => style.map_or(4, |(n, _)| n),
    }
}

fn section_at(code: u32) -> Option<Section> {
    u8::try_from(code).ok().and_then(Section::from_index)
}

fn song_in_front(f: &Frame<'_>) -> bool {
    f.snap.front == fk_engine::snapshot::Front::Song && f.snap.song.is_some()
}

/// A lamp dot with its name, drawn right to left from `right`; returns
/// the left edge.
fn lamp(ui: &mut Ui, right: f32, y: f32, text: &str, color: Color32) -> f32 {
    let font = fonts::medium(11.0);
    let w = text_width(ui, text, &font);
    let x = right - w;
    ui.painter().text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        text,
        font,
        theme::GLASS_DIM,
    );
    ui.painter().circle_filled(pos2(x - 8.0, y), 3.5, color);
    let r = Rect::from_min_max(pos2(x - 12.0, y - 8.0), pos2(right, y + 8.0));
    name(ui, r, text, text);
    x - 22.0
}

fn top_bar(ui: &mut Ui, f: &Frame<'_>, rect: Rect) {
    let t = f.t;
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius {
            nw: 4,
            ne: 4,
            ..CornerRadius::ZERO
        },
        Color32::from_white_alpha(6),
    );
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme::GLASS_LINE),
    );
    let y = rect.center().y;
    // The lamps and the registration from the right.
    let midi = if f.snap.ports.iter().any(|(_, on)| *on) {
        theme::LIT
    } else {
        theme::NEUTRAL_600
    };
    let audio = match f.snap.audio.as_ref().map(|a| &a.status) {
        Some(AudioStatus::Running { .. }) => theme::LIT,
        Some(AudioStatus::Lost { .. }) => theme::DANGER,
        None => theme::NEUTRAL_600,
    };
    let mut right = rect.right() - 12.0;
    right = lamp(ui, right, y, &t.tr("header-audio"), audio);
    right = lamp(ui, right, y, &t.tr("header-midi"), midi);
    if let Some((bank, slot)) = &f.snap.recalled {
        let reg = f
            .snap
            .banks
            .iter()
            .find(|b| &b.name == bank)
            .and_then(|b| b.slots.get(usize::from(*slot)))
            .and_then(Option::as_ref)
            .map(|r| r.name.clone())
            .unwrap_or_default();
        let text = t.tr_args(
            "display-registration",
            &[
                ("n", (u32::from(*slot) + 1).into()),
                ("name", reg.as_str().into()),
            ],
        );
        let font = fonts::semibold(11.5);
        let shown = fit(ui, &text, &font, (right - rect.left()) * 0.45);
        let w = text_width(ui, &shown, &font);
        let at = pos2(right - w, y);
        ui.painter()
            .text(at, Align2::LEFT_CENTER, &shown, font, theme::TEXT);
        name(
            ui,
            Rect::from_min_max(pos2(at.x, rect.top()), pos2(right, rect.bottom())),
            "registration",
            &text,
        );
        right = at.x - 16.0;
    }
    // The style (or song) and its meter from the left.
    let (glyph, title) = if song_in_front(f) {
        let s = f.snap.song.as_ref();
        (
            egui_phosphor::regular::FILE_AUDIO,
            s.map_or_else(String::new, |s| {
                s.title.clone().unwrap_or_else(|| s.name.clone())
            }),
        )
    } else {
        (
            egui_phosphor::regular::MUSIC_NOTES_SIMPLE,
            f.snap
                .style
                .as_ref()
                .map_or_else(|| t.tr("header-style-none"), |s| s.name.clone()),
        )
    };
    let x = rect.left() + 12.0;
    ui.painter().text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        glyph,
        fonts::medium(13.0),
        theme::GLASS_DIM,
    );
    let font = fonts::semibold(12.5);
    let meter = if song_in_front(f) {
        None
    } else {
        f.snap
            .style
            .as_ref()
            .map(|s| format!("{}/{}", s.time_signature.0, s.time_signature.1))
    };
    let meter_w = meter
        .as_ref()
        .map_or(0.0, |m| text_width(ui, m, &fonts::medium(11.5)) + 10.0);
    let room = (right - x - 20.0 - meter_w).max(20.0);
    let shown = fit(ui, &title, &font, room);
    let w = ui
        .painter()
        .text(
            pos2(x + 20.0, y),
            Align2::LEFT_CENTER,
            &shown,
            font,
            theme::TEXT,
        )
        .width();
    if let Some(m) = meter {
        ui.painter().text(
            pos2(x + 30.0 + w, y),
            Align2::LEFT_CENTER,
            m,
            fonts::medium(11.5),
            theme::GLASS_DIM,
        );
    }
}

fn bottom_bar(ui: &mut Ui, f: &Frame<'_>, rect: Rect) {
    let t = f.t;
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, theme::GLASS_LINE),
    );
    let y = rect.center().y;
    let mut x = rect.left() + 12.0;
    let dim = fonts::medium(11.0);
    let strong = fonts::semibold(11.5);
    // The bank at the right.
    let bank = f
        .snap
        .banks
        .get(f.snap.bank)
        .map_or_else(String::new, |b| b.name.clone());
    let bank_text = t.tr_args("registration-bank", &[("name", bank.as_str().into())]);
    let bank_shown = fit(ui, &bank_text, &strong, rect.width() * 0.35);
    let bw = text_width(ui, &bank_shown, &strong);
    ui.painter().text(
        pos2(rect.right() - 12.0 - bw, y),
        Align2::LEFT_CENTER,
        &bank_shown,
        strong.clone(),
        theme::TEXT,
    );
    let limit = rect.right() - 24.0 - bw;
    let caption = t.tr("display-setlist");
    let w = ui
        .painter()
        .text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            &caption,
            dim,
            theme::GLASS_LABEL,
        )
        .width();
    x += w + 8.0;
    let line = match super::setlists::active(f) {
        Some(list) => {
            let entry = f
                .snap
                .setlist_entry
                .and_then(|n| list.entries.get(n).map(|e| (n, e)))
                .and_then(|(n, e)| {
                    super::setlists::entry_text(f, e).map(|s| format!("{}. {s}", n + 1))
                })
                .unwrap_or_else(|| "–".to_owned());
            format!("{} · {entry}", list.name)
        }
        None => t.tr("setlist-none"),
    };
    let shown = fit(ui, &line, &strong, (limit - x).max(10.0));
    ui.painter()
        .text(pos2(x, y), Align2::LEFT_CENTER, &shown, strong, theme::TEXT);
    name(ui, rect, "setlist-line", &line);
}

/// The chord side's least height with a line of its own for the loop.
const LOOP_LINE_MIN: f32 = 290.0;

/// How much larger than its least the chord side is drawn over `size`: as
/// its height and width allow, so a large display is not left empty.
fn read_out_scale(size: egui::Vec2) -> f32 {
    (size.x / 320.0).min(size.y / 300.0).clamp(1.0, 2.2)
}

fn chord_area(ui: &mut Ui, f: &Frame<'_>, rect: Rect) {
    let k = read_out_scale(rect.size());
    let t = f.t;
    let tel = f.c.telemetry();
    let song = song_in_front(f);
    let x = rect.left() + 14.0;
    let h = rect.height();
    // The chord.
    caption_at(ui, pos2(x, rect.top() + 10.0), k, &t.tr("header-chord"));
    let chord =
        format::chord_from_code(tel.chord()).map_or_else(|| "–".to_owned(), format::chord_name);
    let (main, bass) = match chord.split_once('/') {
        Some((m, b)) => (m.to_owned(), Some(format!("/{b}"))),
        None => (chord.clone(), None),
    };
    // Never so large that the section line under it has no room.
    let base = (h * 0.3).min(h - 179.0 * k).clamp(54.0, 96.0 * k);
    let room = rect.width() - 28.0 - if bass.is_some() { base * 0.45 } else { 0.0 };
    let size = chord_size(text_width(ui, &main, &fonts::semibold(base)), room, base);
    let chord_y = rect.top() + 14.0 + 12.0 * k + base * 0.5;
    let painter = ui.painter().with_clip_rect(rect);
    let w = painter
        .text(
            pos2(x - 2.0, chord_y),
            Align2::LEFT_CENTER,
            &main,
            fonts::semibold(size),
            theme::TEXT,
        )
        .width();
    if let Some(b) = bass {
        painter.text(
            pos2(x + w + 2.0, chord_y + size * 0.18),
            Align2::LEFT_CENTER,
            b,
            fonts::semibold(size * 0.38),
            theme::GLASS_DIM,
        );
    }
    name(
        ui,
        Rect::from_min_max(rect.min, pos2(rect.right(), chord_y + base * 0.5)),
        "chord",
        &chord,
    );
    // The chord loop's line keeps its place, so nothing moves with it:
    // under the chord, or beside its caption on a short display.
    let short = h < LOOP_LINE_MIN;
    let under = chord_y + base * 0.5;
    let (loop_x, loop_y, loop_font) = if short {
        (x + 46.0 * k, rect.top() + 16.0, fonts::semibold(11.0))
    } else {
        (x, under + 9.0 * k, fonts::semibold(13.0 * k))
    };
    let view = f.loop_view();
    if !song && let Some(line) = format::loop_line(t, &view) {
        let color = match (view.recording, view.looping) {
            (LoopLight::Off, LoopLight::Off) => theme::GLASS_DIM,
            (LoopLight::Waiting, _) | (_, LoopLight::Waiting) => theme::PENDING,
            _ => theme::TEXT,
        };
        let shown = fit(ui, &line, &loop_font, rect.right() - 8.0 - loop_x);
        ui.painter().text(
            pos2(loop_x, loop_y),
            Align2::LEFT_CENTER,
            shown,
            loop_font,
            color,
        );
        name(
            ui,
            Rect::from_min_max(
                pos2(loop_x, loop_y - 8.0 * k),
                pos2(rect.right(), loop_y + 8.0 * k),
            ),
            "loop",
            &line,
        );
    }
    // Bar · beat and the beat lights.
    let (bar, beat) = if song {
        (tel.song_bar(), tel.song_beat())
    } else {
        (tel.bar(), tel.beat())
    };
    let row = under + if short { 18.0 } else { 34.0 * k };
    let font = fonts::semibold(28.0 * k);
    let accessible = if bar == 0 {
        digits(ui, pos2(x, row), "–", &font, theme::TEXT);
        t.tr("header-bar-stopped")
    } else {
        let w = digits(ui, pos2(x, row), &bar.to_string(), &font, theme::TEXT);
        let w2 = digits(
            ui,
            pos2(x + w, row),
            " · ",
            &fonts::semibold(18.0 * k),
            theme::GLASS_DIM,
        );
        digits(
            ui,
            pos2(x + w + w2, row),
            &beat.to_string(),
            &font,
            theme::TEXT,
        );
        t.tr_args("header-bar", &[("bar", bar.into()), ("beat", beat.into())])
    };
    let numerator = meter_beats(
        song.then(|| tel.song_beats()),
        f.snap.style.as_ref().map(|s| s.time_signature),
    );
    let (count, lit) = beat_lights(numerator, beat);
    let right = rect.right() - 14.0;
    let lights = light_row(right - (x + 110.0 * k), right - x, count, k);
    let (lights_x, lights_y) = if lights.below {
        (x, row + 20.0 * k)
    } else {
        (x + 110.0 * k, row)
    };
    for i in 0..count {
        let r = Rect::from_min_size(
            pos2(
                lights_x + i as f32 * (lights.width + lights.gap),
                lights_y - 3.5 * k,
            ),
            vec2(lights.width, 7.0 * k),
        );
        let c = match lit {
            Some(l) if i <= l && i == 0 => theme::BEAT_FIRST,
            Some(l) if i <= l => theme::BEAT_ON,
            _ => theme::BEAT_OFF,
        };
        ui.painter().rect_filled(r, CornerRadius::same(1), c);
    }
    name(
        ui,
        Rect::from_min_max(pos2(x, row - 14.0 * k), pos2(rect.right(), row + 14.0 * k)),
        "bar",
        &accessible,
    );
    // Tempo and transpose, under the lights when they moved down.
    let fields = row + if lights.below { 36.0 * k } else { 24.0 * k };
    let half = (rect.width() - 28.0) / 2.0;
    caption_at(ui, pos2(x, fields), k, &t.tr("readout-tempo"));
    let tempo = if song { tel.song_tempo() } else { tel.tempo() };
    let text = format::tempo(tempo);
    let number = text.trim_end_matches(" BPM");
    let vy = fields + 28.0 * k;
    let w = digits(
        ui,
        pos2(x, vy),
        number,
        &fonts::semibold(26.0 * k),
        theme::TEXT,
    );
    ui.painter().text(
        pos2(x + w + 4.0, vy + 4.0 * k),
        Align2::LEFT_CENTER,
        "BPM",
        fonts::medium(11.0 * k),
        theme::GLASS_LABEL,
    );
    name(
        ui,
        Rect::from_min_max(pos2(x, fields), pos2(x + half, vy + 14.0 * k)),
        "tempo",
        &text,
    );
    let tx = x + half;
    caption_at(ui, pos2(tx, fields), k, &t.tr("header-transpose"));
    let tr = f.snap.transport.transpose;
    let text = if tr == 0 {
        "0".to_owned()
    } else {
        format!("{tr:+}")
    };
    let shown = if tr < 0 {
        format!("−{}", tr.unsigned_abs())
    } else {
        text.clone()
    };
    digits(
        ui,
        pos2(tx, vy),
        &shown,
        &fonts::semibold(26.0 * k),
        theme::TEXT,
    );
    name(
        ui,
        Rect::from_min_max(pos2(tx, fields), pos2(rect.right(), vy + 14.0 * k)),
        "transpose",
        &text,
    );
    // The section line and its cells, or the song and its lyrics.
    let bottom = Rect::from_min_max(pos2(rect.left(), vy + 20.0 * k), rect.max);
    if song {
        song_lines(ui, f, bottom, k);
    } else {
        section_lines(ui, f, bottom, k);
    }
}

fn section_lines(ui: &mut Ui, f: &Frame<'_>, rect: Rect, k: f32) {
    let t = f.t;
    let tel = f.c.telemetry();
    let cell = CELL * k;
    let x = rect.left() + 14.0;
    let current = section_at(tel.section());
    let next = section_at(tel.pending());
    let mut line = current.map_or_else(|| "–".to_owned(), |s| section_name(f, s));
    if let Some(n) = next {
        line = format!("{line}  →  {}", section_name(f, n));
    }
    let cells_y = rect.bottom() - 12.0 - cell;
    let line_y = cells_y - 14.0 * k;
    caption_at(ui, pos2(x, line_y - 22.0 * k), k, &t.tr("readout-section"));
    let font = fonts::semibold(16.0 * k);
    let shown = fit(ui, &line, &font, rect.width() - 28.0);
    ui.painter().text(
        pos2(x, line_y),
        Align2::LEFT_CENTER,
        &shown,
        font,
        theme::TEXT,
    );
    let accessible = t.tr_args("readout-section-now", &[("sections", line.as_str().into())]);
    name(
        ui,
        Rect::from_min_max(
            pos2(x, line_y - 22.0 * k),
            pos2(rect.right(), line_y + 10.0 * k),
        ),
        "section",
        &accessible,
    );
    let cells = f
        .snap
        .style
        .as_ref()
        .map(|s| section_cells(&s.sections))
        .unwrap_or_default();
    let mut cx = x;
    for s in cells {
        if cx + cell > rect.right() - 10.0 {
            break;
        }
        let r = Rect::from_min_size(pos2(cx, cells_y), vec2(cell, cell));
        let (fill, text) = if Some(s) == current {
            (theme::LIT.gamma_multiply(0.45), theme::TEXT)
        } else if Some(s) == next {
            (theme::PENDING.gamma_multiply(0.4), theme::TEXT)
        } else {
            (theme::GLASS_CELL, theme::GLASS_DIM)
        };
        ui.painter().rect_filled(r, CornerRadius::same(3), fill);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            cell_text(s),
            fonts::semibold(10.5 * k),
            text,
        );
        cx += cell + 3.0 * k;
    }
}

fn song_lines(ui: &mut Ui, f: &Frame<'_>, rect: Rect, k: f32) {
    let t = f.t;
    let x = rect.left() + 14.0;
    let title = f.snap.song.as_ref().map_or_else(String::new, |s| {
        s.title.clone().unwrap_or_else(|| s.name.clone())
    });
    let accessible = t.tr_args("readout-song-now", &[("name", title.as_str().into())]);
    let has_lyrics = f.snap.song.as_ref().is_some_and(|s| !s.lyrics.is_empty());
    if has_lyrics {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink2(vec2(10.0, 4.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(rect);
        super::lyrics::show(&mut child, f, 0.75 * k);
        name(
            ui,
            Rect::from_min_size(rect.min, vec2(4.0, 4.0)),
            "song",
            &accessible,
        );
        return;
    }
    caption_at(ui, pos2(x, rect.top() + 6.0), k, &t.tr("readout-song"));
    let font = fonts::semibold(16.0 * k);
    let shown = fit(ui, &title, &font, rect.width() - 28.0);
    ui.painter().text(
        pos2(x, rect.top() + 34.0 * k),
        Align2::LEFT_CENTER,
        &shown,
        font,
        theme::TEXT,
    );
    name(ui, rect, "song", &accessible);
}

/// A small clickable key painted on the glass, named for accessibility;
/// `lit` fills it in the switch colour.
fn chip(ui: &mut Ui, rect: Rect, id: &str, text: &str, label: &str, lit: bool, on: bool) -> bool {
    let sense = if on { Sense::click() } else { Sense::hover() };
    let r = ui.interact(rect, ui.scope_id().with(id), sense);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, label));
    let fill = if lit {
        theme::ON.gamma_multiply(0.45)
    } else if r.hovered() && on {
        Color32::from_rgb(0x22, 0x30, 0x46)
    } else {
        Color32::from_rgb(0x17, 0x21, 0x33)
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), fill);
    let color = if !on {
        theme::NEUTRAL_700
    } else if lit {
        Color32::from_rgb(0xff, 0xe2, 0xc4)
    } else {
        theme::GLASS_DIM
    };
    let k = (rect.height() / CHIP_H).clamp(1.0, 1.6);
    let font = if text.chars().count() > 1 && text.is_ascii() {
        fonts::semibold(9.5 * k)
    } else {
        fonts::medium(13.0 * k)
    };
    p.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    r.clicked()
}

/// The height of a tile's line with the sound's place in its family.
const LINE_H: f32 = 14.0;

fn tile(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState, part: KeyboardPart, rect: Rect) {
    let t = f.t;
    let index = parts::part_index(part);
    // A larger tile draws its contents larger.
    let k = (rect.width() / TILE.x)
        .min(rect.height() / TILE.y)
        .clamp(1.0, 1.6);
    let (arrow, chip_h) = (ARROW * k, CHIP_H * k);
    let part_name = t.tr(parts::part_key(part));
    let (icon, color, shown, line) = parts::display_of(f, part);
    let enabled = part == KeyboardPart::Right1 || f.snap.zones.enabled.contains(part);
    let dim = |c: Color32| if enabled { c } else { c.gamma_multiply(0.45) };
    // The tile itself: a click opens the sound picker (the organ panel
    // for an organ part).
    let id = format!("tile-{index}");
    let r = ui.interact(rect, ui.scope_id().with(&id), Sense::click());
    let label = t.tr_args(
        "part-sound",
        &[
            ("part", part_name.as_str().into()),
            ("name", shown.as_str().into()),
        ],
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(5),
        Color32::from_rgb(0x10, 0x18, 0x26),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(
            1.0,
            if r.hovered() {
                theme::GLASS_LABEL
            } else {
                Color32::from_rgb(0x1a, 0x24, 0x33)
            },
        ),
        StrokeKind::Inside,
    );
    let strip = Rect::from_min_size(rect.min, vec2(4.0, rect.height()));
    p.rect_filled(
        strip,
        CornerRadius {
            nw: 5,
            sw: 5,
            ..CornerRadius::ZERO
        },
        dim(color),
    );
    let icon_size = (rect.height() - 24.0).clamp(28.0, 40.0 * k);
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + 14.0 + icon_size / 2.0, rect.center().y),
        vec2(icon_size, icon_size),
    );
    p.rect_filled(icon_rect, CornerRadius::same(6), dim(color));
    p.text(
        icon_rect.center(),
        Align2::CENTER_CENTER,
        icon,
        fonts::icon_fill(icon_size * 0.58),
        theme::GLASS,
    );
    // The arrows at the top right, beside the name; the keys row under
    // them takes the tile's whole width.
    let arrows_x = rect.right() - 8.0 - 2.0 * arrow - 4.0;
    let ay = rect.top() + 7.0;
    let prev = Rect::from_min_size(pos2(arrows_x, ay), vec2(arrow, arrow));
    let next = prev.translate(vec2(arrow + 4.0, 0.0));
    // The text column.
    let tx = icon_rect.right() + 10.0;
    let room = arrows_x - tx - 6.0;
    let top = rect.top() + 7.0;
    let painter = ui.painter().with_clip_rect(Rect::from_min_max(
        pos2(tx, rect.top()),
        pos2(rect.right() - 8.0, rect.bottom()),
    ));
    let caption = painter.text(
        pos2(tx, top),
        Align2::LEFT_TOP,
        part_name.to_uppercase(),
        fonts::semibold(9.0 * k),
        theme::GLASS_LABEL,
    );
    let font = fonts::semibold(14.5 * k);
    let title = fit(ui, &shown, &font, room);
    painter.text(
        pos2(tx, top + 12.0 * k),
        Align2::LEFT_TOP,
        title,
        font,
        dim(theme::TEXT),
    );
    let ky = rect.bottom() - 7.0 - chip_h;
    if !line.is_empty() {
        let lf = fonts::medium(10.5 * k);
        // Under the name; beside the part's name in a tile too low for it.
        let line_y = top + 32.0 * k;
        let (at, align, right) = if line_y + LINE_H * k <= ky {
            (pos2(tx, line_y), Align2::LEFT_TOP, rect.right() - 8.0)
        } else {
            let at = pos2(caption.right() + 8.0, caption.center().y);
            (at, Align2::LEFT_CENTER, arrows_x - 6.0)
        };
        let l = fit(ui, &line, &lf, right - at.x);
        let at = painter.text(at, align, l, lf, theme::GLASS_LABEL);
        let li = ui.interact(at, r.id.with("position"), Sense::hover());
        li.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &line));
    }
    // The keys row: octave − value +, FX, ARP.
    let mut kx = tx;
    let octave = f.snap.octaves.get(index).copied().unwrap_or(0);
    ui.painter().text(
        pos2(kx, ky + chip_h / 2.0),
        Align2::LEFT_CENTER,
        t.tr("strip-octave"),
        fonts::semibold(9.0 * k),
        theme::GLASS_LABEL,
    );
    kx += 26.0 * k;
    let down = t.tr_args("strip-octave-down", &[("part", part_name.as_str().into())]);
    let sq = vec2(chip_h, chip_h);
    if chip(
        ui,
        Rect::from_min_size(pos2(kx, ky), sq),
        &format!("oct-down-{index}"),
        "−",
        &down,
        false,
        octave > -2,
    ) {
        f.send(Command::SetOctave {
            part,
            octave: octave - 1,
        });
    }
    kx += chip_h + 2.0;
    let oct_text = match octave {
        0 => "0".to_owned(),
        o if o < 0 => format!("−{}", o.unsigned_abs()),
        o => format!("+{o}"),
    };
    ui.painter().text(
        pos2(kx + 11.0 * k, ky + chip_h / 2.0),
        Align2::CENTER_CENTER,
        oct_text,
        fonts::semibold(11.0 * k),
        theme::TEXT,
    );
    kx += 22.0 * k + 2.0;
    let up = t.tr_args("strip-octave-up", &[("part", part_name.as_str().into())]);
    if chip(
        ui,
        Rect::from_min_size(pos2(kx, ky), sq),
        &format!("oct-up-{index}"),
        "+",
        &up,
        false,
        octave < 2,
    ) {
        f.send(Command::SetOctave {
            part,
            octave: octave + 1,
        });
    }
    kx += chip_h + 10.0;
    let chip_w = 34.0 * k;
    let end = rect.right() - 8.0;
    if kx + chip_w <= end {
        let fx_rect = Rect::from_min_size(pos2(kx, ky), vec2(chip_w, chip_h));
        effect_chip(ui, f, state, part, &part_name, fx_rect);
        kx += chip_w + 4.0;
    }
    if part != KeyboardPart::Left && kx + chip_w <= end {
        let arp = parts::arp_of(f, part);
        let state_text = if arp {
            t.tr("arp-state-on")
        } else {
            t.tr("arp-state-off")
        };
        let label = t.tr_args(
            "arp-of",
            &[
                ("part", part_name.as_str().into()),
                ("state", state_text.as_str().into()),
            ],
        );
        let r = Rect::from_min_size(pos2(kx, ky), vec2(chip_w, chip_h));
        if chip(
            ui,
            r,
            &format!("arp-{index}"),
            &t.tr("arp-button"),
            &label,
            arp,
            true,
        ) {
            state.tone.arp = Some(part);
        }
    }
    let prev_label = t.tr_args("strip-previous", &[("part", part_name.as_str().into())]);
    if chip(
        ui,
        prev,
        &format!("prev-{index}"),
        egui_phosphor::regular::CARET_LEFT,
        &prev_label,
        false,
        true,
    ) {
        parts::step_sound(f, part, false);
    }
    let next_label = t.tr_args("strip-next", &[("part", part_name.as_str().into())]);
    if chip(
        ui,
        next,
        &format!("next-{index}"),
        egui_phosphor::regular::CARET_RIGHT,
        &next_label,
        false,
        true,
    ) {
        parts::step_sound(f, part, true);
    }
    if r.clicked() {
        parts::open_sound(f, state, part);
    }
}

/// The FX chip, or the plugin window chip of a plugin part.
fn effect_chip(
    ui: &mut Ui,
    f: &Frame<'_>,
    state: &mut PartsState,
    part: KeyboardPart,
    part_name: &str,
    rect: Rect,
) {
    let t = f.t;
    let index = parts::part_index(part);
    if !parts::plugin_none(f, index) {
        let live = f.snap.keyboard_plugins_live.get(index) == Some(&true);
        let open = f.snap.keyboard_plugin_windows.get(index) == Some(&true);
        let label = t.tr_args("plugin-window-of", &[("part", part_name.into())]);
        if chip(
            ui,
            rect,
            &format!("plugin-{index}"),
            &t.tr("plugin-window-button"),
            &label,
            open,
            live,
        ) {
            f.send(Command::SetPluginWindow { part, open: !open });
        }
        return;
    }
    let insert = parts::insert_of(f, part);
    let kind = t.tr(parts::kind_key(insert.kind));
    let label = t.tr_args(
        "fx-of",
        &[("part", part_name.into()), ("kind", kind.as_str().into())],
    );
    if chip(
        ui,
        rect,
        &format!("fx-{index}"),
        &t.tr("fx-button"),
        &label,
        insert.kind != InsertKind::None,
        true,
    ) {
        state.fx = Some(part);
    }
}

/// The keyboard parts the display shows, top to bottom.
const TILES: [KeyboardPart; 3] = [
    KeyboardPart::Right1,
    KeyboardPart::Right2,
    KeyboardPart::Left,
];

/// Draws the display over `rect`.
pub(crate) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut PartsState, rect: Rect) {
    bezel(ui, rect);
    let glass_rect = rect.shrink(BEZEL);
    glass(ui, glass_rect);
    let top = Rect::from_min_size(glass_rect.min, vec2(glass_rect.width(), BAR_H));
    let bottom = Rect::from_min_max(
        pos2(glass_rect.left(), glass_rect.bottom() - BAR_H),
        glass_rect.max,
    );
    let main = Rect::from_min_max(
        pos2(glass_rect.left(), top.bottom()),
        pos2(glass_rect.right(), bottom.top()),
    );
    top_bar(ui, f, top);
    bottom_bar(ui, f, bottom);
    let tiles_w = (main.width() * 0.38)
        .clamp(TILES_W, TILES_MAX)
        .min(main.width() * 0.5);
    let left = Rect::from_min_max(main.min, pos2(main.right() - tiles_w, main.bottom()));
    let right = Rect::from_min_max(pos2(left.right(), main.top()), main.max);
    ui.painter().line_segment(
        [
            left.right_top() + vec2(0.0, 6.0),
            left.right_bottom() - vec2(0.0, 6.0),
        ],
        Stroke::new(1.0, theme::GLASS_LINE),
    );
    chord_area(ui, f, left);
    let pad = 9.0;
    let gap = 7.0;
    let h = (right.height() - 2.0 * pad - 2.0 * gap) / 3.0;
    for (i, part) in TILES.into_iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(right.left() + pad, right.top() + pad + i as f32 * (h + gap)),
            vec2(right.width() - 2.0 * pad, h),
        );
        tile(ui, f, state, part, r);
    }
}
