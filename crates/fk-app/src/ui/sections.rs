//! Section buttons and the transport switches (spec §6.2, second band).

use egui::{Ui, vec2};
use fk_engine::conductor::Command;
use fk_model::section::{BREAK, Section, Variation};
use fk_model::transport::Request;

use super::app::Frame;
use super::widgets::{Look, button, caption, icon_key};

const SECTION: egui::Vec2 = egui::Vec2::new(40.0, 30.0);
/// The pads' caption, keys and stop, laid out at a row's right end.
const PADS_WIDTH: f32 = 290.0;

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

fn section_button(
    ui: &mut Ui,
    f: &Frame<'_>,
    text: &str,
    base: String,
    available: bool,
    look: Look,
    request: Request,
) {
    let name = name(f, base, look);
    if button(ui, text, &name, available, look, SECTION).clicked() {
        f.send(Command::Transport(request));
    }
}

/// The phrase pads: lit while playing, pending while waiting for the
/// beat, enabled once their phrase is loaded; and a stop for them all.
fn pads(ui: &mut Ui, f: &Frame<'_>) {
    use fk_model::control::ControlAction;
    let t = f.t;
    let bits = f.c.telemetry().pads();
    {
        caption(ui, t.tr("section-group-pad"));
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
            if button(ui, &(n + 1).to_string(), &name, ready, look, SECTION).clicked() {
                f.send(Command::Control(ControlAction::Pad(n)));
            }
        }
        let stop = t.tr("action-pads-stop");
        if super::widgets::icon_action(ui, &[egui_phosphor::fill::STOP], &stop, SECTION).clicked() {
            f.send(Command::Control(ControlAction::PadsStop));
        }
    }
}

/// The style's keyboard presets: one button each, applied when pressed
/// (never on a style load).
fn presets(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    // A preview's style is not the one whose presets would apply.
    let count = match f.snap.preview {
        Some(_) => 0,
        None => f.snap.style.as_ref().map_or(0, |s| s.presets),
    };
    ui.add_space(16.0);
    caption(ui, t.tr("section-group-preset"));
    for n in 0..4u8 {
        let name = t.tr_args("action-style-preset", &[("n", u32::from(n + 1).into())]);
        if super::widgets::action(ui, &(n + 1).to_string(), &name, n < count, SECTION).clicked() {
            f.send(Command::Control(
                fk_model::control::ControlAction::StylePreset(n),
            ));
        }
    }
}

pub fn show(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    let tel = f.c.telemetry();
    let state = State {
        current: section_at(tel.section()),
        next: section_at(tel.pending()),
    };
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
    ui.horizontal(|ui| {
        caption(ui, t.tr("section-group-intro"));
        for (i, v) in [Variation::A, Variation::B, Variation::C]
            .into_iter()
            .enumerate()
        {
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
            );
        }
        ui.add_space(16.0);
        caption(ui, t.tr("section-group-main"));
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
            );
        }
        ui.add_space(16.0);
        caption(ui, t.tr("section-group-fill"));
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
            );
        }
        let brk = t.tr("section-break");
        section_button(
            ui,
            f,
            &brk.to_uppercase(),
            brk,
            has(BREAK),
            state.look(|x| x == BREAK),
            Request::Break,
        );
        ui.add_space(16.0);
        caption(ui, t.tr("section-group-ending"));
        for (i, v) in [Variation::A, Variation::B, Variation::C]
            .into_iter()
            .enumerate()
        {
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
            );
        }
        presets(ui, f);
    });
    let tr = &f.snap.transport;
    ui.horizontal(|ui| {
        let switch = |ui: &mut Ui, text: String, name: String, on: bool, request: Request| {
            let look = if on { Look::On } else { Look::Plain };
            if button(ui, &text, &name, true, look, vec2(0.0, 30.0)).clicked() {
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
        let waiting = tr.sync_start && state.current.is_none();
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
            &sync_start.to_uppercase(),
            &name,
            true,
            look,
            vec2(0.0, 30.0),
        )
        .clicked()
        {
            f.send(Command::Transport(Request::SyncStart));
        }
        let sync_stop = t.tr("transport-sync-stop");
        switch(
            ui,
            sync_stop.to_uppercase(),
            sync_stop,
            tr.sync_stop,
            Request::SetSyncStop(!tr.sync_stop),
        );
        let harmony = t.tr("transport-harmony");
        let on = f.snap.config.arranger.harmony.enabled;
        let look = if on { Look::On } else { Look::Plain };
        if button(
            ui,
            &harmony.to_uppercase(),
            &harmony,
            true,
            look,
            vec2(0.0, 30.0),
        )
        .clicked()
        {
            f.send(Command::Control(fk_model::control::ControlAction::Harmony));
        }
        let auto = t.tr("transport-auto-fill");
        let on = f.snap.config.arranger.fill_on_change;
        let look = if on { Look::On } else { Look::Plain };
        if button(ui, &auto.to_uppercase(), &auto, true, look, vec2(0.0, 30.0)).clicked() {
            f.send(Command::Control(fk_model::control::ControlAction::AutoFill));
        }
        ui.add_space(16.0);
        let playing = state.current.is_some();
        let label = t.tr("transport-start-stop");
        let look = if playing { Look::Beat } else { Look::Plain };
        if icon_key(
            ui,
            &[egui_phosphor::fill::PLAY, egui_phosphor::fill::STOP],
            &label.to_uppercase(),
            &label,
            true,
            look,
            vec2(160.0, 36.0),
        )
        .clicked()
        {
            f.send(Command::Transport(Request::StartStop));
        }
        // The pads close the row at its right end.
        ui.add_space((ui.available_width() - PADS_WIDTH).max(16.0));
        pads(ui, f);
    });
}
