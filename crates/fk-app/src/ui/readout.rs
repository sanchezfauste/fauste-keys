//! The read-out (console panel design): the style and song keys, a glass
//! strip of fixed fields — chord, bar and beat with the beat lights,
//! tempo, sections, transpose — and the record, microphone, editor,
//! settings and about keys with the MIDI and audio lamps. A field never
//! moves: its width is fixed and its digits sit in cells as wide as the
//! widest digit.

use egui::{
    Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, pos2, vec2,
};
use fk_engine::audio::AudioStatus;
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;
use fk_model::section::{BREAK, Section, Variation};

use super::app::Frame;
use super::widgets::{Look, action, button};
use super::{fonts, format, theme};

/// What a key of the read-out asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Library(fk_library::FileKind),
    Editor,
    Settings,
    About,
}

/// The beat lights for a bar of `numerator` beats at `beat` (from 1; 0
/// when stopped): how many lights, from 1 to 12, and which one is lit (a
/// beat past the count lights the last).
pub fn beat_lights(numerator: u8, beat: u32) -> (usize, Option<usize>) {
    let count = usize::from(numerator.clamp(1, 12));
    let lit = (beat > 0).then(|| (beat as usize - 1).min(count - 1));
    (count, lit)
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

/// The strip's height.
const HEIGHT: f32 = 104.0;
/// The style and song keys' column, and the keys' column at the right.
const LEFT: f32 = 190.0;
/// The room for a style or song name in its key, beside its two icons.
const NAME_ROOM: f32 = LEFT - 70.0;
const RIGHT: f32 = 300.0;
/// The fixed fields' widths; the section field takes the rest.
const CHORD_W: f32 = 190.0;
const BAR_W: f32 = 128.0;
const TEMPO_W: f32 = 132.0;
const TRANSPOSE_W: f32 = 100.0;
const CELL: f32 = 19.0;

const STEP: egui::Vec2 = egui::Vec2::new(24.0, 22.0);

/// Draws `text` from `at` (left, vertical centre), each ASCII digit in a
/// cell as wide as the widest digit; returns the width drawn.
fn digits(ui: &Ui, at: egui::Pos2, text: &str, font: &FontId, color: Color32) -> f32 {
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

fn caption(ui: &Ui, rect: Rect, text: &str) {
    ui.painter().text(
        rect.left_top() + vec2(12.0, 9.0),
        Align2::LEFT_TOP,
        text,
        fonts::semibold(9.5),
        theme::GLASS_LABEL,
    );
}

/// The glass the fields are set in: dark, framed, with a faint
/// reflection across its upper part.
fn glass(ui: &Ui, rect: Rect) {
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

/// Splits the glass into fields: chord, bar, tempo, section, transpose.
fn fields(rect: Rect) -> [Rect; 5] {
    let section = (rect.width() - CHORD_W - BAR_W - TEMPO_W - TRANSPOSE_W).max(80.0);
    let mut x = rect.left();
    let mut next = |w: f32| {
        let r = Rect::from_min_max(pos2(x, rect.top()), pos2(x + w, rect.bottom()));
        x += w;
        r
    };
    [
        next(CHORD_W),
        next(BAR_W),
        next(TEMPO_W),
        next(section),
        next(TRANSPOSE_W),
    ]
}

/// Steppers under a field's value.
fn steppers(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let row = Rect::from_min_size(
        rect.left_bottom() + vec2(10.0, -30.0),
        vec2(rect.width() - 14.0, 24.0),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(row)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 4.0;
    add(&mut child);
}

fn step(ui: &mut Ui, f: &Frame<'_>, text: &str, key: &str, action_: ControlAction) {
    if action(ui, text, &f.t.tr(key), true, STEP).clicked() {
        f.send(Command::Control(action_));
    }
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
        Section::Fill { .. } => t.tr("section-fill"),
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
fn fit(ui: &Ui, text: &str, font: &egui::FontId, width: f32) -> String {
    elide(text, |t| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_owned(), font.clone(), theme::TEXT)
                .size()
                .x
        }) <= width
    })
}

/// The chord's font size: 54 points, smaller when the name is `wide`
/// points at 54 and its field leaves `room`, never under 20.
pub fn chord_size(wide: f32, room: f32) -> f32 {
    if wide > room {
        (54.0 * room / wide).max(20.0)
    } else {
        54.0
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

fn chord_field(ui: &mut Ui, f: &Frame<'_>, rect: Rect) {
    caption(ui, rect, &f.t.tr("header-chord"));
    let chord = format::chord_from_code(f.c.telemetry().chord())
        .map_or_else(|| "–".to_owned(), format::chord_name);
    let (main, bass) = match chord.split_once('/') {
        Some((m, b)) => (m.to_owned(), Some(format!("/{b}"))),
        None => (chord.clone(), None),
    };
    let at = pos2(rect.left() + 12.0, rect.center().y + 8.0);
    // A long chord name shrinks to its field rather than spill over.
    let room = rect.width() - 24.0;
    let width_at = |size: f32| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(main.clone(), fonts::semibold(size), theme::TEXT)
                .size()
                .x
        })
    };
    let size = chord_size(width_at(54.0), room);
    let painter = ui.painter().with_clip_rect(rect);
    let w = painter
        .text(
            at,
            Align2::LEFT_CENTER,
            &main,
            fonts::semibold(size),
            theme::TEXT,
        )
        .width();
    if let Some(b) = bass {
        painter.text(
            pos2(at.x + w + 2.0, at.y + 8.0),
            Align2::LEFT_CENTER,
            b,
            fonts::semibold(24.0),
            theme::GLASS_DIM,
        );
    }
    name(ui, rect, "chord", &chord);
}

fn bar_field(ui: &mut Ui, f: &Frame<'_>, rect: Rect, song: bool) {
    let t = f.t;
    let tel = f.c.telemetry();
    caption(ui, rect, &t.tr("readout-bar"));
    let (bar, beat) = if song {
        (tel.song_bar(), tel.song_beat())
    } else {
        (tel.bar(), tel.beat())
    };
    let at = pos2(rect.left() + 12.0, rect.top() + 40.0);
    let font = fonts::semibold(26.0);
    let accessible = if bar == 0 {
        digits(ui, at, "–", &font, theme::TEXT);
        t.tr("header-bar-stopped")
    } else {
        let w = digits(ui, at, &bar.to_string(), &font, theme::TEXT);
        let w2 = digits(
            ui,
            at + vec2(w, 0.0),
            " · ",
            &fonts::semibold(18.0),
            theme::GLASS_DIM,
        );
        digits(
            ui,
            at + vec2(w + w2, 0.0),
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
    let room = rect.width() - 24.0;
    let w = ((room - 4.0 * (count as f32 - 1.0)) / count as f32).min(22.0);
    for i in 0..count {
        let r = Rect::from_min_size(
            pos2(
                rect.left() + 12.0 + i as f32 * (w + 4.0),
                rect.bottom() - 18.0,
            ),
            vec2(w, 6.0),
        );
        let c = match lit {
            Some(l) if i <= l && i == 0 => theme::BEAT_FIRST,
            Some(l) if i <= l => theme::BEAT_ON,
            _ => theme::BEAT_OFF,
        };
        ui.painter().rect_filled(r, CornerRadius::same(1), c);
    }
    name(ui, rect, "bar", &accessible);
}

fn tempo_field(ui: &mut Ui, f: &Frame<'_>, rect: Rect, song: bool) {
    let t = f.t;
    let tel = f.c.telemetry();
    caption(ui, rect, &t.tr("readout-tempo"));
    let tempo = if song { tel.song_tempo() } else { tel.tempo() };
    let text = format::tempo(tempo);
    let number = text.trim_end_matches(" BPM");
    let at = pos2(rect.left() + 12.0, rect.top() + 36.0);
    let w = digits(ui, at, number, &fonts::semibold(26.0), theme::TEXT);
    ui.painter().text(
        pos2(at.x + w + 4.0, at.y + 4.0),
        Align2::LEFT_CENTER,
        "BPM",
        fonts::medium(11.0),
        theme::GLASS_LABEL,
    );
    name(
        ui,
        Rect::from_min_size(rect.min, vec2(rect.width(), 50.0)),
        "tempo",
        &text,
    );
    steppers(ui, rect, |ui| {
        step(ui, f, "−", "header-tempo-down", ControlAction::TempoDown);
        step(ui, f, "+", "header-tempo-up", ControlAction::TempoUp);
        if action(
            ui,
            &t.tr("header-tap"),
            &t.tr("header-tap-tempo"),
            true,
            vec2(40.0, 22.0),
        )
        .clicked()
        {
            f.send(Command::Control(ControlAction::TapTempo));
        }
    });
}

fn section_field(ui: &mut Ui, f: &Frame<'_>, rect: Rect, song: bool) {
    let t = f.t;
    let tel = f.c.telemetry();
    if song {
        caption(ui, rect, &t.tr("readout-song"));
        let title = f.snap.song.as_ref().map_or_else(String::new, |s| {
            s.title.clone().unwrap_or_else(|| s.name.clone())
        });
        let font = fonts::semibold(17.0);
        let shown = fit(ui, &title, &font, rect.width() - 24.0);
        ui.painter().text(
            pos2(rect.left() + 12.0, rect.top() + 38.0),
            Align2::LEFT_CENTER,
            &shown,
            font,
            theme::TEXT,
        );
        let accessible = t.tr_args("readout-song-now", &[("name", title.as_str().into())]);
        name(ui, rect, "song", &accessible);
        return;
    }
    caption(ui, rect, &t.tr("readout-section"));
    let current = section_at(tel.section());
    let next = section_at(tel.pending());
    let mut line = current.map_or_else(|| "–".to_owned(), |s| section_name(f, s));
    if let Some(n) = next {
        line = format!("{line}  →  {}", section_name(f, n));
    }
    let font = fonts::semibold(17.0);
    let shown = fit(ui, &line, &font, rect.width() - 24.0);
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.top() + 36.0),
        Align2::LEFT_CENTER,
        &shown,
        font,
        theme::TEXT,
    );
    let accessible = t.tr_args("readout-section-now", &[("sections", line.as_str().into())]);
    name(ui, rect, "section", &accessible);
    let cells = f
        .snap
        .style
        .as_ref()
        .map(|s| section_cells(&s.sections))
        .unwrap_or_default();
    let mut x = rect.left() + 12.0;
    for s in cells {
        if x + CELL > rect.right() - 8.0 {
            break;
        }
        let r = Rect::from_min_size(pos2(x, rect.bottom() - 26.0), vec2(CELL, 18.0));
        let (fill, text) = if Some(s) == current {
            (theme::LIT.gamma_multiply(0.45), theme::TEXT)
        } else if Some(s) == next {
            (theme::PENDING.gamma_multiply(0.4), theme::TEXT)
        } else {
            (theme::GLASS_CELL, theme::GLASS_DIM)
        };
        ui.painter().rect_filled(r, CornerRadius::same(2), fill);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            cell_text(s),
            fonts::semibold(9.5),
            text,
        );
        x += CELL + 2.0;
    }
}

fn transpose_field(ui: &mut Ui, f: &Frame<'_>, rect: Rect) {
    caption(ui, rect, &f.t.tr("header-transpose"));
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
        pos2(rect.left() + 12.0, rect.top() + 36.0),
        &shown,
        &fonts::semibold(26.0),
        theme::TEXT,
    );
    name(
        ui,
        Rect::from_min_size(rect.min, vec2(rect.width(), 50.0)),
        "transpose",
        &text,
    );
    steppers(ui, rect, |ui| {
        step(
            ui,
            f,
            "−",
            "header-transpose-down",
            ControlAction::TransposeDown,
        );
        step(
            ui,
            f,
            "+",
            "header-transpose-up",
            ControlAction::TransposeUp,
        );
    });
}

/// A state dot with its name.
fn dot(ui: &mut Ui, name: String, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    ui.label(
        RichText::new(name)
            .font(fonts::medium(11.0))
            .color(theme::NEUTRAL_400),
    );
}

/// The microphone switch, lit while the voice is heard, and the input's
/// level beside it once a microphone is chosen.
fn mic(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    let look = if f.snap.mic_on {
        Look::Lit
    } else {
        Look::Plain
    };
    let text = format!(
        "{} {}",
        egui_phosphor::regular::MICROPHONE,
        t.tr("header-mic")
    );
    if button(ui, &text, &t.tr("action-mic"), true, look, vec2(64.0, 32.0)).clicked() {
        f.send(Command::Control(ControlAction::Mic));
    }
    if f.snap.config.mic.device.is_some() {
        let level = f.c.telemetry().mic_level() as f32 / 1000.0;
        ui.add(
            egui::ProgressBar::new(level.clamp(0.0, 1.0))
                .desired_width(36.0)
                .desired_height(6.0),
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// The record switch: lit with the time elapsed while recording.
fn record(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    let (text, name, look) = match f.snap.recording {
        Some(since) => {
            let s = since.elapsed().as_secs();
            let time = format!("{:02}:{:02}", s / 60, s % 60);
            (
                format!("{} {time}", egui_phosphor::regular::RECORD),
                t.tr_args("header-recording", &[("time", time.as_str().into())]),
                Look::Muted,
            )
        }
        None => (
            format!("{} {}", egui_phosphor::regular::RECORD, t.tr("header-rec")),
            t.tr("action-record"),
            Look::Plain,
        ),
    };
    if button(ui, &text, &name, true, look, vec2(72.0, 32.0)).clicked() {
        f.send(Command::Control(ControlAction::Record));
    }
    if f.snap.recording.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}

fn icon(ui: &mut Ui, glyph: &str, name: &str) -> bool {
    action(ui, glyph, name, true, vec2(32.0, 32.0))
        .on_hover_text(name)
        .clicked()
}

/// Draws the read-out; what one of its keys asked for, if any.
pub(crate) fn show(ui: &mut Ui, f: &Frame<'_>) -> Option<Ask> {
    let mut ask = None;
    let t = f.t;
    let song = f.snap.front == fk_engine::snapshot::Front::Song && f.snap.song.is_some();
    ui.horizontal(|ui| {
        ui.set_height(HEIGHT);
        ui.vertical(|ui| {
            ui.set_width(LEFT);
            ui.add_space(6.0);
            let style = match &f.snap.style {
                Some(s) => t.tr_args("header-style", &[("name", s.name.as_str().into())]),
                None => t.tr("header-style-none"),
            };
            let shown = f
                .snap
                .style
                .as_ref()
                .map_or_else(|| style.clone(), |s| s.name.clone());
            let shown = fit(ui, &shown, &fonts::medium(13.0), NAME_ROOM);
            let text = format!(
                "{}  {shown}  {}",
                egui_phosphor::regular::MUSIC_NOTES_SIMPLE,
                egui_phosphor::regular::CARET_DOWN
            );
            if action(ui, &text, &style, true, vec2(LEFT, 36.0)).clicked() {
                ask = Some(Ask::Library(fk_library::FileKind::Style));
            }
            let song_name = match &f.snap.song {
                Some(s) => t.tr_args("header-song", &[("name", s.name.as_str().into())]),
                None => t.tr("header-song-none"),
            };
            let shown = f
                .snap
                .song
                .as_ref()
                .map_or_else(|| song_name.clone(), |s| s.name.clone());
            let shown = fit(ui, &shown, &fonts::medium(13.0), NAME_ROOM);
            let text = format!(
                "{}  {shown}  {}",
                egui_phosphor::regular::FILE_AUDIO,
                egui_phosphor::regular::CARET_DOWN
            );
            if action(ui, &text, &song_name, true, vec2(LEFT, 36.0)).clicked() {
                ask = Some(Ask::Library(fk_library::FileKind::Song));
            }
        });
        ui.add_space(10.0);
        let width = (ui.available_width() - RIGHT).max(400.0);
        let (outer, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
        let rect = outer.shrink(3.0);
        glass(ui, rect);
        let [chord, bar, tempo, section, transpose] = fields(rect);
        for r in [bar, tempo, section, transpose] {
            ui.painter().line_segment(
                [
                    r.left_top() + vec2(0.0, 8.0),
                    r.left_bottom() - vec2(0.0, 8.0),
                ],
                Stroke::new(1.0, theme::GLASS_LINE),
            );
        }
        chord_field(ui, f, chord);
        bar_field(ui, f, bar, song);
        tempo_field(ui, f, tempo, song);
        section_field(ui, f, section, song);
        transpose_field(ui, f, transpose);
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                record(ui, f);
                mic(ui, f);
                if icon(
                    ui,
                    egui_phosphor::regular::PENCIL_SIMPLE,
                    &t.tr("editor-open"),
                ) {
                    ask = Some(Ask::Editor);
                }
                if icon(ui, egui_phosphor::regular::GEAR_SIX, &t.tr("settings-open")) {
                    ask = Some(Ask::Settings);
                }
                if icon(ui, egui_phosphor::regular::INFO, &t.tr("about-open")) {
                    ask = Some(Ask::About);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let midi = if f.snap.ports.iter().any(|(_, on)| *on) {
                    theme::LIT
                } else {
                    theme::NEUTRAL_600
                };
                dot(ui, t.tr("header-midi"), midi);
                ui.add_space(8.0);
                let audio = match f.snap.audio.as_ref().map(|a| &a.status) {
                    Some(AudioStatus::Running { .. }) => theme::LIT,
                    Some(AudioStatus::Lost { .. }) => theme::DANGER,
                    None => theme::NEUTRAL_600,
                };
                dot(ui, t.tr("header-audio"), audio);
            });
        });
    });
    ask
}
