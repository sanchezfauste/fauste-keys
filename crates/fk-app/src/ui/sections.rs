//! The section keys of the style wing, the transport switches, Start/Stop
//! and the pads (cockpit panel design).

use egui::{Ui, Vec2, vec2};
use fk_engine::conductor::Command;
use fk_engine::snapshot::Front;
use fk_model::chord_loop::LoopLight;
use fk_model::control::ControlAction;
use fk_model::section::{BREAK, Section, Variation};
use fk_model::transport::Request;

use super::app::Frame;
use super::widgets::{Look, action, button, caption};

/// The space between keys in a row, and between two groups of a row.
pub const KEY_GAP: f32 = 6.0;
const GROUP_GAP: f32 = 16.0;

fn section_at(code: u32) -> Option<Section> {
    u8::try_from(code).ok().and_then(Section::from_index)
}

/// A fill that is not the break.
pub(crate) fn is_fill(s: Section) -> bool {
    matches!(s, Section::Fill { .. }) && s != BREAK
}

struct State {
    current: Option<Section>,
    next: Option<Section>,
}

impl State {
    fn of(f: &Frame<'_>) -> State {
        let tel = f.c.telemetry();
        State {
            current: section_at(tel.section()),
            next: section_at(tel.pending()),
        }
    }

    fn look(&self, is: impl Fn(Section) -> bool) -> Look {
        if self.current.is_some_and(&is) {
            Look::Lit
        } else if self.next.is_some_and(&is) {
            Look::Pending
        } else {
            Look::Plain
        }
    }
}

fn name(f: &Frame<'_>, base: String, look: Look) -> String {
    match look {
        Look::Lit => f.t.tr_args("section-playing", &[("name", base.into())]),
        Look::Pending => f.t.tr_args("section-next", &[("name", base.into())]),
        Look::Selected => f.t.tr_args("section-selected", &[("name", base.into())]),
        _ => base,
    }
}

#[allow(clippy::too_many_arguments)]
fn section_button(
    ui: &mut Ui,
    f: &Frame<'_>,
    text: &str,
    base: String,
    available: bool,
    look: Look,
    request: Request,
    size: Vec2,
) {
    let name = name(f, base, look);
    if button(ui, text, &name, available, look, size).clicked() {
        f.send(Command::Transport(request));
    }
}

/// The width of each of `n` keys sharing `width`.
pub fn share(width: f32, n: usize) -> f32 {
    (width - KEY_GAP * (n as f32 - 1.0)) / n as f32
}

/// A captioned row of keys over `width`.
pub(crate) fn group(ui: &mut Ui, title: String, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 2.0;
        caption(ui, title);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = KEY_GAP;
            add(ui);
        });
    });
}

/// The style wing's section keys over `width`, each key `key_h` high:
/// intros and endings, mains, fills, break and auto fill, presets.
pub fn grid(ui: &mut Ui, f: &Frame<'_>, width: f32, key_h: f32) {
    let t = f.t;
    let state = State::of(f);
    let has = |s: Section| {
        f.snap
            .style
            .as_ref()
            .is_some_and(|st| st.sections.contains(&s))
    };
    let has_fill = f
        .snap
        .style
        .as_ref()
        .is_some_and(|st| st.sections.iter().any(|s| is_fill(*s)));
    let selected = f.snap.transport.variation;
    let half = (width - GROUP_GAP) / 2.0;
    let three = vec2(share(half, 3), key_h);
    let four = vec2(share(width, 4), key_h);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GROUP_GAP;
        let edges = [Variation::A, Variation::B, Variation::C];
        group(ui, t.tr("section-group-intro"), half, |ui| {
            for (i, v) in edges.into_iter().enumerate() {
                let n = i + 1;
                let s = Section::Intro(v);
                section_button(
                    ui,
                    f,
                    &n.to_string(),
                    t.tr_args("section-intro", &[("n", n.into())]),
                    has(s),
                    state.look(|x| x == s),
                    Request::Intro(v),
                    three,
                );
            }
        });
        group(ui, t.tr("section-group-ending"), half, |ui| {
            for (i, v) in edges.into_iter().enumerate() {
                let n = i + 1;
                let s = Section::Ending(v);
                section_button(
                    ui,
                    f,
                    &n.to_string(),
                    t.tr_args("section-ending", &[("n", n.into())]),
                    has(s),
                    state.look(|x| x == s),
                    Request::Ending(v),
                    three,
                );
            }
        });
    });
    group(ui, t.tr("section-group-main"), width, |ui| {
        for v in Variation::ALL {
            let s = Section::Main(v);
            let letter = v.letter().to_string();
            let look = match state.look(|x| x == s) {
                Look::Plain if state.current.is_none() && selected == v.index() => Look::Selected,
                look => look,
            };
            section_button(
                ui,
                f,
                &letter,
                t.tr_args("section-main", &[("v", letter.as_str().into())]),
                has(s),
                look,
                Request::Variation(v),
                four,
            );
        }
    });
    group(ui, t.tr("section-group-fill"), width, |ui| {
        for v in Variation::ALL {
            let own = Section::Fill { from: v, to: v };
            let letter = v.letter().to_string();
            section_button(
                ui,
                f,
                &letter,
                t.tr_args("section-fill-to", &[("v", letter.as_str().into())]),
                has_fill && has(Section::Main(v)),
                state.look(|x| x == own),
                Request::FillTo(v),
                four,
            );
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = KEY_GAP;
        let two = vec2(share(width, 2), key_h);
        let brk = t.tr("section-break");
        section_button(
            ui,
            f,
            &brk.to_uppercase(),
            brk,
            has(BREAK),
            state.look(|x| x == BREAK),
            Request::Break,
            two,
        );
        let auto = t.tr("transport-auto-fill");
        let on = f.snap.config.arranger.fill_on_change;
        let look = if on { Look::On } else { Look::Plain };
        if button(ui, &auto.to_uppercase(), &auto, true, look, two).clicked() {
            f.send(Command::Control(ControlAction::AutoFill));
        }
    });
    presets(ui, f, width, key_h);
}

/// The style's keyboard presets: one key each, applied when pressed
/// (never on a style load).
fn presets(ui: &mut Ui, f: &Frame<'_>, width: f32, key_h: f32) {
    let t = f.t;
    // A preview's style is not the one whose presets would apply.
    let count = match f.snap.preview {
        Some(_) => 0,
        None => f.snap.style.as_ref().map_or(0, |s| s.presets),
    };
    let size = vec2(share(width, 4), key_h);
    group(ui, t.tr("section-group-preset"), width, |ui| {
        for n in 0..4u8 {
            let name = t.tr_args("action-style-preset", &[("n", u32::from(n + 1).into())]);
            if action(ui, &(n + 1).to_string(), &name, n < count, size).clicked() {
                f.send(Command::Control(ControlAction::StylePreset(n)));
            }
        }
    });
}

/// The transport switches over `width`: accompaniment, sync start, sync
/// stop, harmony.
pub fn switches(ui: &mut Ui, f: &Frame<'_>, width: f32, key_h: f32) {
    let t = f.t;
    let tr = &f.snap.transport;
    let size = vec2(share(width, 4), key_h);
    let running = State::of(f).current.is_some();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = KEY_GAP;
        let switch = |ui: &mut Ui, text: String, name: String, on: bool, request: Request| {
            let look = if on { Look::On } else { Look::Plain };
            if button(ui, &text, &name, true, look, size).clicked() {
                f.send(Command::Transport(request));
            }
        };
        switch(
            ui,
            t.tr("transport-acmp"),
            t.tr("transport-accompaniment"),
            tr.accompaniment,
            Request::Accompaniment(!tr.accompaniment),
        );
        // Armed while stopped, sync start waits for the first chord and
        // blinks with the tempo, as an arranger's lamp does.
        let sync_start = t.tr("transport-sync-start");
        let waiting = tr.sync_start && !running;
        let (look, name) = if waiting {
            let name = t.tr_args("transport-waiting", &[("name", sync_start.clone().into())]);
            (Look::Waiting, name)
        } else if tr.sync_start {
            (Look::On, sync_start.clone())
        } else {
            (Look::Plain, sync_start.clone())
        };
        if button(
            ui,
            &t.tr("transport-sync-start-key").to_uppercase(),
            &name,
            true,
            look,
            size,
        )
        .clicked()
        {
            f.send(Command::Transport(Request::SyncStart));
        }
        let sync_stop = t.tr("transport-sync-stop");
        switch(
            ui,
            t.tr("transport-sync-stop-key").to_uppercase(),
            sync_stop,
            tr.sync_stop,
            Request::SetSyncStop(!tr.sync_stop),
        );
        let harmony = t.tr("transport-harmony");
        let on = f.snap.config.arranger.harmony.enabled;
        let look = if on { Look::On } else { Look::Plain };
        if button(ui, &harmony.to_uppercase(), &harmony, true, look, size).clicked() {
            f.send(Command::Control(ControlAction::Harmony));
        }
    });
}

/// *Rec chords*, *Chord loop* and *Section* over `width` (R75–R79).
pub fn loop_keys(ui: &mut Ui, f: &Frame<'_>, width: f32, key_h: f32) {
    let t = f.t;
    let view = f.loop_view();
    // The loop is the player's style's (R75–R80).
    let usable =
        f.snap.front == Front::Style && f.snap.preview.is_none() && f.snap.editor.is_none();
    let size = vec2(share(width, 3), key_h);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = KEY_GAP;
        let mut key = |text: &str, name: &str, light: LoopLight, enabled: bool, a| {
            let name = t.tr(name);
            let (look, name) = match light {
                LoopLight::Off => (Look::Plain, name),
                LoopLight::On => (Look::On, name),
                LoopLight::Waiting => (
                    Look::Waiting,
                    t.tr_args("transport-waiting", &[("name", name.into())]),
                ),
            };
            if button(ui, &t.tr(text).to_uppercase(), &name, enabled, look, size).clicked() {
                f.send(Command::Control(a));
            }
        };
        key(
            "transport-chord-record",
            "action-chord-record",
            view.recording,
            usable,
            ControlAction::ChordRecord,
        );
        key(
            "transport-chord-loop",
            "action-chord-loop",
            view.looping,
            usable && (view.bars > 0 || view.recording == LoopLight::On),
            ControlAction::ChordLoop,
        );
        let text = t.tr("transport-restart-section").to_uppercase();
        let name = t.tr("action-restart-section");
        if action(ui, &text, &name, true, size).clicked() {
            f.send(Command::Control(ControlAction::RestartSection));
        }
    });
}

/// Start/Stop: lit and flashing with the beat while the style plays.
pub fn start_stop(ui: &mut Ui, f: &Frame<'_>, size: Vec2) {
    let t = f.t;
    let playing = State::of(f).current.is_some();
    let label = t.tr("transport-start-stop");
    let look = if playing { Look::Beat } else { Look::Plain };
    let sub = label.to_uppercase();
    let key = super::key::Key {
        icons: &[egui_phosphor::fill::PLAY, egui_phosphor::fill::STOP],
        text: "",
        sub: &sub,
        name: &label,
        enabled: true,
        look: Some(look),
        min: size,
        font: super::fonts::medium(20.0),
    };
    if key.show(ui).clicked() {
        f.send(Command::Transport(Request::StartStop));
    }
}

/// The phrase pads over `width`: lit while playing, pending while waiting
/// for the beat, enabled once their phrase is loaded; and a stop for
/// them all.
pub fn pads(ui: &mut Ui, f: &Frame<'_>, width: f32, key_h: f32) {
    let t = f.t;
    let bits = f.c.telemetry().pads();
    let stop_w = 40.0;
    let size = vec2(share(width - stop_w - KEY_GAP, 4), key_h);
    group(ui, t.tr("section-group-pad"), width, |ui| {
        for n in 0..4u8 {
            let name = t.tr_args("action-pad", &[("n", u32::from(n + 1).into())]);
            let look = if bits & (1 << n) != 0 {
                Look::Lit
            } else if bits & (1 << (4 + n)) != 0 {
                Look::Pending
            } else {
                Look::Plain
            };
            let ready = f.snap.pads.get(usize::from(n)).copied().unwrap_or(false);
            if button(ui, &(n + 1).to_string(), &name, ready, look, size).clicked() {
                f.send(Command::Control(ControlAction::Pad(n)));
            }
        }
        let stop = t.tr("action-pads-stop");
        if super::widgets::icon_action(ui, &[egui_phosphor::fill::STOP], &stop, vec2(stop_w, key_h))
            .clicked()
        {
            f.send(Command::Control(ControlAction::PadsStop));
        }
    });
}
