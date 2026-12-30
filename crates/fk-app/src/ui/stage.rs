//! The stage screen (Phase 2 design §2.3): the current song large, the
//! next one, large section buttons, chord, tempo and bar, and the setlist.

use egui::{RichText, Ui, vec2};
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;
use fk_model::section::{BREAK, Section, Variation};
use fk_model::transport::Request;

use super::app::Frame;
use super::setlists::{active, entry_text, next_entry};
use super::widgets::{Look, action, button, caption};
use super::{fonts, format, theme};

/// At least 64 px, for feet-and-fingers playing (spec §2.3).
const BIG: egui::Vec2 = egui::Vec2::new(96.0, 72.0);

fn section_at(code: u32) -> Option<Section> {
    u8::try_from(code).ok().and_then(Section::from_index)
}

pub fn show(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    let tel = f.c.telemetry();
    ui.horizontal(|ui| {
        let list = active(f).map_or_else(|| t.tr("setlist-none"), |l| l.name.clone());
        caption(ui, t.tr("setlist-group"));
        ui.label(RichText::new(list).font(fonts::semibold(16.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let leave = t.tr("stage-leave");
            if action(ui, &leave, &leave, true, vec2(180.0, 40.0)).clicked() {
                f.send(Command::Control(ControlAction::StageMode));
            }
        });
    });
    ui.add_space(12.0);
    let current = f
        .snap
        .setlist_entry
        .and_then(|n| active(f).and_then(|l| l.entries.get(n)))
        .and_then(|e| entry_text(f, e))
        .unwrap_or_else(|| t.tr("stage-no-song"));
    ui.label(
        RichText::new(current)
            .font(fonts::semibold(56.0))
            .color(theme::TEXT),
    );
    if let Some((_, next)) = next_entry(f) {
        ui.label(
            RichText::new(t.tr_args("stage-next", &[("song", next.as_str().into())]))
                .font(fonts::medium(24.0))
                .color(theme::NEUTRAL_500),
        );
    }
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        let chord =
            format::chord_from_code(tel.chord()).map_or_else(|| "–".to_owned(), format::chord_name);
        let bar = if tel.bar() == 0 {
            t.tr("header-bar-stopped")
        } else {
            t.tr_args(
                "header-bar",
                &[("bar", tel.bar().into()), ("beat", tel.beat().into())],
            )
        };
        for text in [chord, format::tempo(tel.tempo()), bar] {
            ui.label(RichText::new(text).font(fonts::semibold(32.0)));
            ui.add_space(32.0);
        }
        if f.snap.front != fk_engine::snapshot::Front::Song
            && let Some(line) = format::loop_line(t, &f.loop_view())
        {
            ui.label(
                RichText::new(line)
                    .font(fonts::semibold(24.0))
                    .color(theme::NEUTRAL_400),
            );
        }
    });
    ui.add_space(16.0);
    let playing = section_at(tel.section());
    let has = |s: Section| {
        f.snap
            .style
            .as_ref()
            .is_some_and(|st| st.sections.contains(&s))
    };
    let look = |s: Section| {
        if playing == Some(s) {
            Look::Lit
        } else {
            Look::Plain
        }
    };
    let song_front = f.snap.front == fk_engine::snapshot::Front::Song && f.snap.song.is_some();
    if song_front {
        super::song::stage(ui, f, BIG);
        super::lyrics::show(ui, f, f.snap.config.ui.lyrics_scale);
    }
    ui.horizontal(|ui| {
        if song_front {
            return;
        }
        let label = t.tr("transport-start-stop");

        let l = if playing.is_some() {
            Look::Lit
        } else {
            Look::Plain
        };
        let icons = [egui_phosphor::fill::PLAY, egui_phosphor::fill::STOP];
        if super::widgets::icon_key(ui, &icons, "", &label, true, l, BIG).clicked() {
            f.send(Command::Transport(Request::StartStop));
        }
        ui.add_space(16.0);
        for v in Variation::ALL {
            let s = Section::Main(v);
            let letter = v.letter().to_string();
            let name = t.tr_args("section-main", &[("v", letter.as_str().into())]);
            if button(ui, &letter, &name, has(s), look(s), BIG).clicked() {
                f.send(Command::Transport(Request::Variation(v)));
            }
        }
        ui.add_space(16.0);
        let fill = t.tr("section-fill");
        let filling = matches!(playing, Some(Section::Fill { .. })) && playing != Some(BREAK);
        let fl = if filling { Look::Lit } else { Look::Plain };
        if button(
            ui,
            &fill.to_uppercase(),
            &fill,
            f.snap.style.is_some(),
            fl,
            BIG,
        )
        .clicked()
        {
            f.send(Command::Transport(Request::Fill));
        }
        let brk = t.tr("section-break");
        if button(ui, &brk.to_uppercase(), &brk, has(BREAK), look(BREAK), BIG).clicked() {
            f.send(Command::Transport(Request::Break));
        }
    });
    ui.add_space(16.0);
    // The entry's text, unless a song's own lyrics are showing.
    let lyrics = song_front && f.snap.song.as_ref().is_some_and(|s| !s.lyrics.is_empty());
    let text = f
        .snap
        .setlist_entry
        .and_then(|n| active(f).and_then(|l| l.entries.get(n)))
        // Leading spaces stay: a chord line over a lyric is indented.
        .map(|e| e.text.trim_end())
        .filter(|t| !t.trim().is_empty() && !lyrics);
    match text {
        Some(text) => {
            ui.columns(2, |cols| {
                if let [left, right] = cols {
                    egui::ScrollArea::vertical()
                        .id_salt("stage-text")
                        .show(left, |ui| {
                            ui.label(
                                RichText::new(text)
                                    .font(fonts::medium(16.0 * f.snap.config.ui.lyrics_scale)),
                            );
                        });
                    setlist(right, f);
                }
            });
        }
        None => setlist(ui, f),
    }
}

/// The active setlist, the current entry marked.
fn setlist(ui: &mut Ui, f: &Frame<'_>) {
    if let Some(list) = active(f) {
        egui::ScrollArea::vertical()
            .id_salt("stage-setlist")
            .show(ui, |ui| {
                for (i, e) in list.entries.iter().enumerate() {
                    let here = f.snap.setlist_entry == Some(i);
                    let (text, color) = match entry_text(f, e) {
                        Some(s) => (s, if here { theme::ACCENT } else { theme::TEXT }),
                        None => (e.bank.clone(), theme::NEUTRAL_500),
                    };
                    let mark = if here {
                        egui_phosphor::regular::CARET_RIGHT
                    } else {
                        " "
                    };
                    ui.label(
                        RichText::new(format!("{mark} {}. {text}", i + 1))
                            .font(fonts::medium(20.0))
                            .color(color),
                    );
                }
            });
    }
}
