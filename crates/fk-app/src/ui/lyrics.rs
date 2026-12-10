//! The lyrics of the song in front (Phase 3 design §3.2): the line being
//! sung, with the syllables already reached in the accent colour, and the
//! next line dimmed under it.

use egui::text::LayoutJob;
use egui::{Color32, FontId, TextFormat, Ui};
use fk_midi::{LyricLine, Lyrics};

use super::app::Frame;
use super::{fonts, theme};
use fk_engine::snapshot::Front;

/// The main screen's lyric size; the stage multiplies it.
const SIZE: f32 = 22.0;

/// The lyrics, when the song in front has any; nothing otherwise.
pub fn show(ui: &mut Ui, f: &Frame<'_>, scale: f32) {
    let Some(song) = f.snap.song.as_ref() else {
        return;
    };
    if f.snap.front != Front::Song || song.lyrics.is_empty() {
        return;
    }
    let tick = f.c.telemetry().song_tick();
    let font = fonts::semibold(SIZE * scale);
    let r = ui
        .vertical_centered(|ui| lines(ui, &song.lyrics, tick, &font))
        .response;
    let name = f.t.tr("lyrics-panel");
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, &name));
}

fn lines(ui: &mut Ui, lyrics: &Lyrics, tick: u64, font: &FontId) {
    let (current, reached) = match lyrics.line_at(tick) {
        Some(i) => (i, lyrics.lines.get(i).map_or(0, |l| l.reached(tick))),
        // Before the first line: it shows, nothing reached yet.
        None => (0, 0),
    };
    let blank = || "\u{00a0}".to_owned();
    match lyrics.lines.get(current) {
        Some(l) => {
            ui.label(job(l, reached, font, theme::NEUTRAL_500));
        }
        None => {
            ui.label(blank());
        }
    }
    match lyrics.lines.get(current + 1) {
        Some(next) => {
            if next.paragraph {
                ui.add_space(font.size * 0.5);
            }
            ui.label(job(next, 0, font, theme::NEUTRAL_600));
        }
        None => {
            ui.label(egui::RichText::new(blank()).font(font.clone()));
        }
    }
}

/// `line` with its first `reached` syllables lit and the rest in `rest`.
/// The text is the line's own (trimmed), so the label reads as the line.
fn job(line: &LyricLine, reached: usize, font: &FontId, rest: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let last = line.syllables.len().saturating_sub(1);
    for (i, s) in line.syllables.iter().enumerate() {
        let mut text = s.text.as_str();
        if i == 0 {
            text = text.trim_start();
        }
        if i == last {
            text = text.trim_end();
        }
        let color = if i < reached {
            theme::ACCENT
        } else if reached > 0 {
            theme::TEXT
        } else {
            rest
        };
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color,
                ..TextFormat::default()
            },
        );
    }
    job
}
