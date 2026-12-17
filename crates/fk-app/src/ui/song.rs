//! The song panel (Phase 3 design §3.1): shown in place of the section
//! buttons while the song is in front. Position and seek, the transport,
//! the tempo ratio, and a strip of the channels that play, each with mute
//! and solo.

use egui::{RichText, Ui, vec2};
use egui_phosphor::fill as icon;
use fk_engine::conductor::Command;
use fk_engine::snapshot::SongInfo;
use fk_engine::{SongRequest, SongState};
use fk_model::mixer::MixTarget;

use super::app::Frame;
use super::widgets::{Look, button, caption};
use super::{fonts, theme};

const STEP: egui::Vec2 = egui::Vec2::new(30.0, 28.0);
const TOGGLE: egui::Vec2 = egui::Vec2::new(24.0, 20.0);

fn state(f: &Frame<'_>) -> SongState {
    SongState::from_u32(f.c.telemetry().song_state())
}

/// "Bar 3 / 12" for the song's position.
fn position(f: &Frame<'_>, song: &SongInfo) -> String {
    let bar = f.c.telemetry().song_bar().max(1);
    f.t.tr_args(
        "song-position",
        &[("bar", bar.into()), ("bars", song.bars.into())],
    )
}

/// A transport key showing one filled icon.
fn glyph_key(ui: &mut Ui, glyph: &str, name: &str, look: Look, size: egui::Vec2) -> egui::Response {
    super::widgets::icon_key(ui, &[glyph], "", name, true, look, size)
}

/// Stop, bar back, play or pause, bar forward, each `size`.
fn transport(ui: &mut Ui, f: &Frame<'_>, size: egui::Vec2) {
    let t = f.t;
    let send = |r| f.send(Command::Song(r));
    if glyph_key(ui, icon::STOP, &t.tr("song-stop"), Look::Plain, size).clicked() {
        send(SongRequest::Stop);
    }
    if glyph_key(
        ui,
        icon::SKIP_BACK,
        &t.tr("song-bar-back"),
        Look::Plain,
        size,
    )
    .clicked()
    {
        send(SongRequest::BarBack);
    }
    let playing = state(f) == SongState::Playing;
    let (glyph, name, look) = if playing {
        (icon::PAUSE, t.tr("song-pause"), Look::Lit)
    } else {
        (icon::PLAY, t.tr("song-play"), Look::Plain)
    };
    if glyph_key(ui, glyph, &name, look, size).clicked() {
        send(SongRequest::PlayPause);
    }
    if glyph_key(
        ui,
        icon::SKIP_FORWARD,
        &t.tr("song-bar-forward"),
        Look::Plain,
        size,
    )
    .clicked()
    {
        send(SongRequest::BarForward);
    }
}

pub fn show(ui: &mut Ui, f: &Frame<'_>) {
    let Some(song) = f.snap.song.as_ref() else {
        return;
    };
    let t = f.t;
    ui.horizontal(|ui| {
        caption(ui, t.tr("song-group"));
        let shown = song.title.as_deref().unwrap_or(&song.name);
        let about: Vec<&str> = song
            .lyrics
            .artist
            .iter()
            .chain(song.lyrics.credits.iter())
            .map(String::as_str)
            .chain(std::iter::once(song.name.as_str()))
            .collect();
        ui.label(
            RichText::new(shown)
                .font(fonts::semibold(16.0))
                .color(theme::TEXT),
        )
        .on_hover_text(about.join("\n"));
        ui.add_space(12.0);
        transport(ui, f, STEP);
        ui.add_space(12.0);
        ui.label(RichText::new(position(f, song)).font(fonts::medium(14.0)));
        seek(ui, f, song);
        ui.add_space(12.0);
        let ratio = f.snap.song_ratio;
        if button(ui, "−", &t.tr("song-tempo-down"), true, Look::Plain, STEP).clicked() {
            f.send(Command::Song(SongRequest::SetTempoRatio(
                ratio.saturating_sub(1),
            )));
        }
        ui.label(
            RichText::new(t.tr_args("song-tempo", &[("ratio", ratio.into())]))
                .font(fonts::medium(14.0)),
        );
        if button(ui, "+", &t.tr("song-tempo-up"), true, Look::Plain, STEP).clicked() {
            f.send(Command::Song(SongRequest::SetTempoRatio(ratio + 1)));
        }
        ui.add_space(12.0);
        super::score::song_toggle(ui, f);
        let back = t.tr("song-style");
        if button(ui, &back, &back, true, Look::Plain, vec2(0.0, 28.0)).clicked() {
            f.send(Command::ShowStyle);
        }
        ui.add_space(12.0);
        let any = f.snap.song_overrides.iter().any(Option::is_some);
        let label = t.tr("mix-reset-song");
        let reset = t.tr("mix-reset");
        if button(ui, &reset, &label, any, Look::Plain, vec2(64.0, 28.0)).clicked() {
            f.send(Command::ResetMix { song: true });
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (ch, c) in (0u8..).zip(song.channels.iter()) {
            if c.has_notes {
                channel(ui, f, ch, c.sound.as_deref());
            }
        }
    });
}

/// A slider over the bars; the song seeks when it is let go.
fn seek(ui: &mut Ui, f: &Frame<'_>, song: &SongInfo) {
    let id = ui.make_persistent_id("song-seek");
    let held: Option<u32> = ui.data(|d| d.get_temp(id));
    let mut bar = held.unwrap_or_else(|| f.c.telemetry().song_bar().max(1));
    let r = ui.add(
        egui::Slider::new(&mut bar, 1..=song.bars.max(1))
            .show_value(false)
            .clamping(egui::SliderClamping::Always),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, f.t.tr("song-seek")));
    if r.dragged() {
        ui.data_mut(|d| d.insert_temp(id, bar));
    }
    if r.drag_stopped() || (r.changed() && !r.dragged()) {
        ui.data_mut(|d| d.remove::<u32>(id));
        f.send(Command::Song(SongRequest::Seek(bar)));
    }
}

fn channel(ui: &mut Ui, f: &Frame<'_>, ch: u8, sound: Option<&str>) {
    let t = f.t;
    let n = u32::from(ch) + 1;
    let bit = 1u16 << ch;
    let muted = f.snap.song_mutes & bit != 0;
    let solo = f.snap.song_solos & bit != 0;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(n.to_string()).font(fonts::semibold(13.0)));
                let mute_look = if muted { Look::On } else { Look::Plain };
                let name = t.tr_args("song-mute", &[("ch", n.into())]);
                if button(ui, "M", &name, true, mute_look, TOGGLE).clicked() {
                    f.send(Command::Song(SongRequest::SetMute(ch, !muted)));
                }
                let solo_look = if solo { Look::On } else { Look::Plain };
                let name = t.tr_args("song-solo", &[("ch", n.into())]);
                if button(ui, "S", &name, true, solo_look, TOGGLE).clicked() {
                    f.send(Command::Song(SongRequest::SetSolo(ch, !solo)));
                }
            });
            ui.label(
                RichText::new(sound.unwrap_or("—"))
                    .font(fonts::medium(11.0))
                    .color(theme::NEUTRAL_500),
            );
            let overridden = f
                .snap
                .song_overrides
                .get(usize::from(ch))
                .copied()
                .flatten()
                .is_some();
            let mut value = f.c.telemetry().song_volume(ch);
            let label = t.tr_args("song-volume", &[("ch", n.into())]);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                super::parts::mix_fader(
                    ui,
                    f,
                    MixTarget::Song(ch),
                    &mut value,
                    overridden,
                    &label,
                    super::parts::SONG_FADER,
                );
            });
        });
    });
}

/// The stage view's song row: position and the transport, large.
pub fn stage(ui: &mut Ui, f: &Frame<'_>, size: egui::Vec2) {
    let Some(song) = f.snap.song.as_ref() else {
        return;
    };
    ui.horizontal(|ui| {
        transport(ui, f, size);
        ui.add_space(32.0);
        ui.label(RichText::new(position(f, song)).font(fonts::semibold(32.0)));
    });
}
