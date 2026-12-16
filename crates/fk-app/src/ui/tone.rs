//! A keyboard part's drawbar organ and arpeggiator panels (Phase 7 design
//! §7.3).

use egui::{RichText, Slider, Ui, vec2};
use fk_engine::conductor::Command;
use fk_model::arpeggio::{ArpPattern, ArpRate, ArpSettings};
use fk_model::organ::{DRAWBAR_MAX, Decay, FOOTAGES, Harmonic, OrganSettings, Scanner};
use fk_model::zones::KeyboardPart;

use super::app::Frame;
use super::fonts;
use super::parts::{part_index, part_key};
use super::widgets::{Look, button, caption};

/// What the panels keep between frames.
#[derive(Default)]
pub struct ToneState {
    /// The part whose organ panel is open.
    pub organ: Option<KeyboardPart>,
    /// The part whose arpeggiator panel is open.
    pub arp: Option<KeyboardPart>,
}

pub fn organ_of(f: &Frame<'_>, part: KeyboardPart) -> Option<OrganSettings> {
    f.snap.organs.get(part_index(part)).copied().flatten()
}

pub fn arp_of(f: &Frame<'_>, part: KeyboardPart) -> ArpSettings {
    f.snap
        .arps
        .get(part_index(part))
        .copied()
        .unwrap_or_default()
}

fn toggle(ui: &mut Ui, text: &str, on: bool, width: f32) -> bool {
    let look = if on { Look::On } else { Look::Plain };
    button(ui, text, text, true, look, vec2(width, 24.0)).clicked()
}

fn int_slider(
    ui: &mut Ui,
    value: &mut u8,
    range: std::ops::RangeInclusive<u8>,
    name: &str,
) -> bool {
    let r = ui.add(Slider::new(value, range).show_value(true));
    let v = f64::from(*value);
    r.widget_info(|| egui::WidgetInfo::slider(true, v, name));
    r.changed()
}

/// The organ panel of `part`; returns whether it stays open. `pick`
/// becomes true when the player asks for another sound.
pub fn organ_panel(
    ctx: &egui::Context,
    f: &Frame<'_>,
    part: KeyboardPart,
    pick: &mut bool,
) -> bool {
    let t = f.t;
    let Some(current) = organ_of(f, part) else {
        return false;
    };
    let name = t.tr(part_key(part));
    let title = t.tr_args("organ-title", &[("part", name.as_str().into())]);
    let mut open = true;
    egui::Window::new(title)
        .id(egui::Id::unique("organ-panel"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            let mut s = current;
            ui.horizontal(|ui| {
                for (i, foot) in FOOTAGES.iter().enumerate() {
                    let Some(level) = s.drawbars.get_mut(i) else {
                        continue;
                    };
                    ui.vertical(|ui| {
                        ui.label(RichText::new(*foot).font(fonts::regular(11.0)));
                        let r = ui.add(
                            Slider::new(level, 0..=DRAWBAR_MAX)
                                .vertical()
                                .show_value(true),
                        );
                        let v = f64::from(*level);
                        r.widget_info(|| egui::WidgetInfo::slider(true, v, *foot));
                    });
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let p = &mut s.percussion;
                if toggle(ui, &t.tr("organ-percussion"), p.on, 96.0) {
                    p.on = !p.on;
                }
                for (key, h) in [
                    ("organ-perc-second", Harmonic::Second),
                    ("organ-perc-third", Harmonic::Third),
                ] {
                    if toggle(ui, &t.tr(key), p.harmonic == h, 56.0) {
                        p.harmonic = h;
                    }
                }
                for (key, d) in [
                    ("organ-perc-fast", Decay::Fast),
                    ("organ-perc-slow", Decay::Slow),
                ] {
                    if toggle(ui, &t.tr(key), p.decay == d, 56.0) {
                        p.decay = d;
                    }
                }
                if toggle(ui, &t.tr("organ-perc-soft"), p.soft, 56.0) {
                    p.soft = !p.soft;
                }
            });
            ui.horizontal(|ui| {
                let label = t.tr("organ-click");
                caption(ui, label.clone());
                int_slider(ui, &mut s.click, 0..=100, &label);
            });
            ui.horizontal_wrapped(|ui| {
                caption(ui, t.tr("organ-scanner"));
                if toggle(
                    ui,
                    &t.tr("organ-scanner-off"),
                    s.scanner == Scanner::Off,
                    40.0,
                ) {
                    s.scanner = Scanner::Off;
                }
                for n in 1..=3u8 {
                    let v = t.tr_args("organ-vibrato", &[("n", u32::from(n).into())]);
                    if toggle(ui, &v, s.scanner == Scanner::Vibrato(n), 40.0) {
                        s.scanner = Scanner::Vibrato(n);
                    }
                }
                for n in 1..=3u8 {
                    let c = t.tr_args("organ-chorus", &[("n", u32::from(n).into())]);
                    if toggle(ui, &c, s.scanner == Scanner::Chorus(n), 40.0) {
                        s.scanner = Scanner::Chorus(n);
                    }
                }
            });
            ui.add_space(6.0);
            if ui.button(t.tr("organ-choose-sound")).clicked() {
                *pick = true;
            }
            if s != current {
                f.send(Command::SetOrgan {
                    part,
                    settings: Some(s),
                });
            }
        });
    open && !*pick
}

const PATTERNS: [(ArpPattern, &str); 7] = [
    (ArpPattern::Up, "arp-up"),
    (ArpPattern::Down, "arp-down"),
    (ArpPattern::UpDown, "arp-up-down"),
    (ArpPattern::DownUp, "arp-down-up"),
    (ArpPattern::AsPlayed, "arp-as-played"),
    (ArpPattern::Random, "arp-random"),
    (ArpPattern::Chord, "arp-chord"),
];

/// A rate as written ("1/16", "1/8 T").
pub fn rate_text(r: ArpRate) -> &'static str {
    match r {
        ArpRate::Quarter => "1/4",
        ArpRate::QuarterTriplet => "1/4 T",
        ArpRate::Eighth => "1/8",
        ArpRate::EighthTriplet => "1/8 T",
        ArpRate::Sixteenth => "1/16",
        ArpRate::SixteenthTriplet => "1/16 T",
        ArpRate::ThirtySecond => "1/32",
        ArpRate::ThirtySecondTriplet => "1/32 T",
    }
}

/// The arpeggiator panel of `part`; returns whether it stays open.
pub fn arp_panel(ctx: &egui::Context, f: &Frame<'_>, part: KeyboardPart) -> bool {
    let t = f.t;
    let current = arp_of(f, part);
    let name = t.tr(part_key(part));
    let title = t.tr_args("arp-title", &[("part", name.as_str().into())]);
    let mut open = true;
    egui::Window::new(title)
        .id(egui::Id::unique("arp-panel"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            let mut s = current;
            ui.horizontal(|ui| {
                if toggle(ui, &t.tr("arp-on"), s.on, 110.0) {
                    s.on = !s.on;
                }
                if toggle(ui, &t.tr("arp-latch"), s.latch, 64.0) {
                    s.latch = !s.latch;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                caption(ui, t.tr("arp-pattern"));
                for (p, key) in PATTERNS {
                    if toggle(ui, &t.tr(key), s.pattern == p, 72.0) {
                        s.pattern = p;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                caption(ui, t.tr("arp-rate"));
                for r in ArpRate::ALL {
                    if toggle(ui, rate_text(r), s.rate == r, 48.0) {
                        s.rate = r;
                    }
                }
            });
            egui::Grid::new("arp-values").num_columns(2).show(ui, |ui| {
                let row = |ui: &mut Ui, key: &str, v: &mut u8, range| {
                    let label = t.tr(key);
                    ui.label(RichText::new(&label).font(fonts::regular(12.0)));
                    int_slider(ui, v, range, &label);
                    ui.end_row();
                };
                row(ui, "arp-octaves", &mut s.octaves, 1..=4);
                row(ui, "arp-gate", &mut s.gate, 10..=100);
                row(ui, "arp-swing", &mut s.swing, 0..=75);
                let label = t.tr("arp-velocity");
                ui.label(RichText::new(&label).font(fonts::regular(12.0)));
                ui.horizontal(|ui| {
                    let played = s.velocity.is_none();
                    if toggle(ui, &t.tr("arp-velocity-played"), played, 96.0) {
                        s.velocity = if played { Some(100) } else { None };
                    }
                    if let Some(v) = &mut s.velocity {
                        int_slider(ui, v, 1..=127, &label);
                    }
                });
                ui.end_row();
            });
            if s != current {
                f.send(Command::SetArp { part, settings: s });
            }
        });
    open
}
