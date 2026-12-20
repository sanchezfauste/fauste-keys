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

/// The song wing (cockpit panel design): in the style keys' place while
/// a song is in front — its name, the transport, the position and the
/// seek bar, the tempo ratio, the score switch, the key back to the style.
pub fn wing(ui: &mut Ui, f: &Frame<'_>, key_h: f32) {
    let Some(song) = f.snap.song.as_ref() else {
        return;
    };
    let t = f.t;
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
    let width = ui.available_width();
    let font = fonts::semibold(15.0);
    let fitted = super::display::fit(ui, shown, &font, width);
    ui.add(egui::Label::new(RichText::new(fitted).font(font).color(theme::TEXT)).selectable(false))
        .on_hover_text(about.join("\n"));
    ui.horizontal(|ui| {
        let w = (width - 3.0 * ui.spacing().item_spacing.x) / 4.0;
        transport(ui, f, vec2(w, key_h));
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(position(f, song)).font(fonts::medium(13.0)));
        ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(40.0);
        seek(ui, f, song);
    });
    ui.horizontal(|ui| {
        let ratio = f.snap.song_ratio;
        let step = vec2(36.0, key_h);
        if super::widgets::action(ui, "−", &t.tr("song-tempo-down"), true, step).clicked() {
            f.send(Command::Song(SongRequest::SetTempoRatio(
                ratio.saturating_sub(1),
            )));
        }
        ui.add_sized(
            vec2(
                width - 2.0 * 36.0 - 2.0 * ui.spacing().item_spacing.x,
                key_h,
            ),
            egui::Label::new(
                RichText::new(t.tr_args("song-tempo", &[("ratio", ratio.into())]))
                    .font(fonts::medium(13.0)),
            ),
        );
        if super::widgets::action(ui, "+", &t.tr("song-tempo-up"), true, step).clicked() {
            f.send(Command::Song(SongRequest::SetTempoRatio(ratio + 1)));
        }
    });
    ui.horizontal(|ui| {
        super::score::song_toggle(ui, f);
        let back = t.tr("song-style");
        let w = ui.available_width();
        if super::widgets::action(ui, &back, &back, true, vec2(w, 28.0)).clicked() {
            f.send(Command::ShowStyle);
        }
    });
}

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

/// A song channel's column in the fader bank: its number and volume,
/// its fader, its M and S keys.
pub(crate) fn bank_channel(
    ui: &mut Ui,
    f: &Frame<'_>,
    ch: u8,
    body: egui::Rect,
    x: f32,
    width: f32,
) {
    let t = f.t;
    let n = u32::from(ch) + 1;
    let bit = 1u16 << ch;
    let muted = f.snap.song_mutes & bit != 0;
    let solo = f.snap.song_solos & bit != 0;
    let value = f.c.telemetry().song_volume(ch);
    let sound = f
        .snap
        .song
        .as_ref()
        .and_then(|s| s.channels.get(usize::from(ch)))
        .and_then(|c| c.sound.clone());
    let title = match sound {
        Some(s) => format!("{n} {s}"),
        None => n.to_string(),
    };
    super::parts::column(
        ui,
        body,
        x,
        width,
        &title,
        &value.to_string(),
        |ui, length| {
            let overridden = f
                .snap
                .song_overrides
                .get(usize::from(ch))
                .copied()
                .flatten()
                .is_some();
            let mut value = value;
            let label = t.tr_args("song-volume", &[("ch", n.into())]);
            super::parts::mix_fader(
                ui,
                f,
                MixTarget::Song(ch),
                &mut value,
                overridden,
                &label,
                length,
            );
        },
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let key = vec2((width - 2.0) / 2.0, 22.0);
            let look = if muted { Look::Muted } else { Look::Plain };
            let name = t.tr_args("song-mute", &[("ch", n.into())]);
            if button(ui, "M", &name, true, look, key).clicked() {
                f.send(Command::Song(SongRequest::SetMute(ch, !muted)));
            }
            let look = if solo { Look::Solo } else { Look::Plain };
            let name = t.tr_args("song-solo", &[("ch", n.into())]);
            if button(ui, "S", &name, true, look, key).clicked() {
                f.send(Command::Song(SongRequest::SetSolo(ch, !solo)));
            }
        },
    );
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
