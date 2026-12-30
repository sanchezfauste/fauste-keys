//! The cockpit's wings and transport block (cockpit panel design): the
//! style wing at the display's left, the performance wing at its right,
//! the transport block under the style wing.

use egui::{Rect, Ui, UiBuilder, vec2};
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;

use super::app::Frame;
use super::registrations::RegistrationBar;
use super::sections::{self, KEY_GAP, share};
use super::setlists::SetlistPanel;
use super::widgets::{Look, action, button};
use super::{fonts, theme};

/// The wings' width in a panel `width` points wide: their share of it,
/// never under what their keys need.
pub fn wing_width(width: f32) -> f32 {
    (width * 0.234).clamp(292.0, 400.0)
}
/// The transport block's width under a wing `wing` points wide, at most:
/// wider than it, as the fader bank beside it has room to spare.
pub fn transport_width(wing: f32) -> f32 {
    wing * 1.2
}
/// A wing key's height: the room the wing leaves, shared by its rows,
/// kept between these (from 56 a key's text is the stage's large one).
const KEY_MIN: f32 = 32.0;
const KEY_MAX: f32 = 55.0;

/// What a key of a wing asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Library(fk_library::FileKind),
    Editor,
    Settings,
    About,
}

/// A child Ui over `rect`, laid out top-down with `gap` between rows.
fn column(ui: &mut Ui, rect: Rect, gap: f32) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.spacing_mut().item_spacing = vec2(KEY_GAP, gap);
    child
}

/// A caption's height, and the room between it and its keys.
const CAPTION_H: f32 = 15.0;
const CAPTION_GAP: f32 = 2.0;
/// The room between the rows of a wing.
const ROW_GAP: f32 = 7.0;
/// The top block's least height: the style wing (the taller) with its
/// keys at their smallest, and a little slack.
pub const TOP_FLOOR: f32 = 6.0 * KEY_MIN + 4.0 * (CAPTION_H + CAPTION_GAP) + 5.0 * ROW_GAP + 8.0;

/// The key height for `rows` rows of keys `gap` apart over `height`,
/// with `captions` points of captions among them.
fn key_height(height: f32, rows: f32, captions: f32, gap: f32) -> f32 {
    let room = height - captions - (rows - 1.0) * gap;
    (room / rows).clamp(KEY_MIN, KEY_MAX)
}

/// The style and song keys: a key each that opens the library.
fn library_keys(ui: &mut Ui, f: &Frame<'_>, width: f32, key_h: f32) -> Option<Ask> {
    let t = f.t;
    let mut ask = None;
    let song_w = 104.0;
    let style_w = width - song_w - KEY_GAP;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = KEY_GAP;
        let style = match &f.snap.style {
            Some(s) => t.tr_args("header-style", &[("name", s.name.as_str().into())]),
            None => t.tr("header-style-none"),
        };
        let shown = f
            .snap
            .style
            .as_ref()
            .map_or_else(|| style.clone(), |s| s.name.clone());
        let shown = super::display::fit(ui, &shown, &fonts::medium(13.0), style_w - 64.0);
        let text = format!(
            "{}  {shown}  {}",
            egui_phosphor::regular::MUSIC_NOTES_SIMPLE,
            egui_phosphor::regular::CARET_DOWN
        );
        if action(ui, &text, &style, true, vec2(style_w, key_h)).clicked() {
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
        let shown = super::display::fit(ui, &shown, &fonts::medium(13.0), song_w - 48.0);
        let text = format!("{}  {shown}", egui_phosphor::regular::FILE_AUDIO);
        if action(ui, &text, &song_name, true, vec2(song_w, key_h)).clicked() {
            ask = Some(Ask::Library(fk_library::FileKind::Song));
        }
    });
    ask
}

/// The style wing over `rect`: the library keys and the section keys, or
/// the song's keys while a song is in front.
pub fn style_wing(ui: &mut Ui, f: &Frame<'_>, rect: Rect) -> Option<Ask> {
    let song = f.snap.front == fk_engine::snapshot::Front::Song && f.snap.song.is_some();
    let gap = ROW_GAP;
    // The library keys, intros and endings, mains, fills, break, presets;
    // four captions.
    let key_h = key_height(rect.height(), 6.0, 4.0 * (CAPTION_H + CAPTION_GAP), gap);
    // The song's keys are fewer: a caption, the title, the seek bar and
    // four rows, a little larger.
    let key_h = if song {
        ((rect.height() - 90.0) / 4.0 - gap).clamp(key_h, KEY_MAX)
    } else {
        key_h
    };
    let mut ui = column(ui, rect, gap);
    let ask = library_keys(&mut ui, f, rect.width(), key_h);
    if song {
        super::song::wing(&mut ui, f, key_h);
    } else {
        sections::grid(&mut ui, f, rect.width(), key_h);
    }
    ask
}

/// The microphone switch, lit while the voice is heard, and the input's
/// level beside it once a microphone is chosen.
fn mic(ui: &mut Ui, f: &Frame<'_>, size: egui::Vec2) {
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
    if button(ui, &text, &t.tr("action-mic"), true, look, size).clicked() {
        f.send(Command::Control(ControlAction::Mic));
    }
}

/// The microphone's input level, under the MIC key, once a microphone is
/// chosen.
fn mic_level(ui: &Ui, f: &Frame<'_>, key: Rect) {
    if f.snap.config.mic.device.is_none() {
        return;
    }
    let level = (f.c.telemetry().mic_level() as f32 / 1000.0).clamp(0.0, 1.0);
    let bar = Rect::from_min_size(
        key.left_bottom() + vec2(6.0, -6.0),
        vec2(key.width() - 12.0, 2.0),
    );
    ui.painter()
        .rect_filled(bar, egui::CornerRadius::same(1), theme::NEUTRAL_800);
    ui.painter().rect_filled(
        Rect::from_min_size(bar.min, vec2(bar.width() * level, bar.height())),
        egui::CornerRadius::same(1),
        theme::LIT,
    );
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(50));
}

/// The record switch: lit with the time elapsed while recording.
fn record(ui: &mut Ui, f: &Frame<'_>, size: egui::Vec2) {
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
    if button(ui, &text, &name, true, look, size).clicked() {
        f.send(Command::Control(ControlAction::Record));
    }
    if f.snap.recording.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}

fn icon(ui: &mut Ui, glyph: &str, name: &str, size: egui::Vec2) -> bool {
    action(ui, glyph, name, true, size)
        .on_hover_text(name)
        .clicked()
}

/// The performance wing over `rect`: record, microphone, editor,
/// settings and about; the registrations; the pads; the setlist keys.
pub fn performance_wing(
    ui: &mut Ui,
    f: &Frame<'_>,
    rect: Rect,
    regs: &mut RegistrationBar,
    sets: &mut SetlistPanel,
) -> Option<Ask> {
    let t = f.t;
    let gap = ROW_GAP;
    // The top keys, two rows of slots, the bank keys, the pads, the
    // setlist; three captions.
    // The registrations' caption is a row of its own.
    let captions = CAPTION_H + gap + 2.0 * (CAPTION_H + CAPTION_GAP);
    let key_h = key_height(rect.height(), 6.0, captions, gap);
    let width = rect.width();
    let mut ask = None;
    let mut ui = column(ui, rect, gap);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = KEY_GAP;
        let icon_size = vec2(36.0, key_h);
        let key = vec2(share(width - 3.0 * (icon_size.x + KEY_GAP), 2), key_h);
        record(ui, f, key);
        let before = ui.cursor().min;
        mic(ui, f, key);
        mic_level(ui, f, Rect::from_min_size(before, key));
        if icon(
            ui,
            egui_phosphor::regular::PENCIL_SIMPLE,
            &t.tr("editor-open"),
            icon_size,
        ) {
            ask = Some(Ask::Editor);
        }
        if icon(
            ui,
            egui_phosphor::regular::GEAR_SIX,
            &t.tr("settings-open"),
            icon_size,
        ) {
            ask = Some(Ask::Settings);
        }
        if icon(
            ui,
            egui_phosphor::regular::INFO,
            &t.tr("about-open"),
            icon_size,
        ) {
            ask = Some(Ask::About);
        }
    });
    regs.wing(&mut ui, f, width, key_h);
    sections::pads(&mut ui, f, width, key_h);
    sets.wing(&mut ui, f, width, key_h);
    ask
}

/// Draws `add` in a child Ui over `rect`.
fn at(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Min)),
    );
    add(&mut child);
}

/// The transport block over `rect`: the switches on top; Start/Stop
/// under the first, the tempo steps and Tap, the transpose steps and the
/// chord loop's keys under the others.
pub fn transport_block(ui: &mut Ui, f: &Frame<'_>, rect: Rect) {
    let t = f.t;
    super::parts::well(ui, rect);
    let inner = rect.shrink2(vec2(12.0, 8.0));
    let gap = 6.0;
    let key_h = ((inner.height() - 3.0 * gap) / 4.0).clamp(30.0, 55.0);
    let col = share(inner.width(), 4);
    let cell = |c: usize, row: usize, span: usize| {
        Rect::from_min_size(
            inner.min + vec2(c as f32 * (col + KEY_GAP), row as f32 * (key_h + gap)),
            vec2(span as f32 * col + (span as f32 - 1.0) * KEY_GAP, key_h),
        )
    };
    at(ui, cell(0, 0, 4), |ui| {
        sections::switches(ui, f, inner.width(), key_h)
    });
    let start = cell(0, 1, 1).union(cell(0, 3, 1));
    at(ui, start, |ui| sections::start_stop(ui, f, start.size()));
    let tempo = t.tr("readout-tempo").to_uppercase();
    let step = |ui: &mut Ui, text: &str, sub: &str, key: &str, a: ControlAction, size| {
        if super::widgets::action_sub(ui, text, sub, &t.tr(key), true, size).clicked() {
            f.send(Command::Control(a));
        }
    };
    let r = cell(1, 1, 1);
    at(ui, r, |ui| {
        step(
            ui,
            "−",
            &tempo,
            "header-tempo-down",
            ControlAction::TempoDown,
            r.size(),
        )
    });
    let r = cell(2, 1, 1);
    at(ui, r, |ui| {
        if action(
            ui,
            &t.tr("header-tap").to_uppercase(),
            &t.tr("header-tap-tempo"),
            true,
            r.size(),
        )
        .clicked()
        {
            f.send(Command::Control(ControlAction::TapTempo));
        }
    });
    let r = cell(3, 1, 1);
    at(ui, r, |ui| {
        step(
            ui,
            "+",
            &tempo,
            "header-tempo-up",
            ControlAction::TempoUp,
            r.size(),
        )
    });
    let transpose = t.tr("header-transpose").to_uppercase();
    let row = cell(1, 2, 3);
    let half = vec2((row.width() - KEY_GAP) / 2.0, key_h);
    let r = Rect::from_min_size(row.min, half);
    at(ui, r, |ui| {
        step(
            ui,
            "−",
            &transpose,
            "header-transpose-down",
            ControlAction::TransposeDown,
            half,
        )
    });
    let r = Rect::from_min_size(row.min + vec2(half.x + KEY_GAP, 0.0), half);
    at(ui, r, |ui| {
        step(
            ui,
            "+",
            &transpose,
            "header-transpose-up",
            ControlAction::TransposeUp,
            half,
        )
    });
    let row = cell(1, 3, 3);
    at(ui, row, |ui| sections::loop_keys(ui, f, row.width(), key_h));
}
