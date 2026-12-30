//! The main screen (spec §6.2).

use std::sync::Arc;

use egui::{RichText, Ui, vec2};

use fk_engine::conductor::Command;
use fk_engine::snapshot::AppSnapshot;
use fk_engine::snapshot::LoopView;
use fk_model::chord_loop::LoopLight;

use super::controller::Controller;
use super::keyboard::KeyboardView;
use super::library::LibraryBrowser;
use super::parts::PartsState;
use super::picker::Picker;
use super::settings::{self, Outcome, SettingsState};
use super::status::StatusList;
use super::{about, display, fonts, parts, shortcuts, status, theme, wings};
use crate::i18n::{Arg, I18n};
use crate::session::ServiceRequest;

/// What one frame draws from: the strings, the controller and the
/// snapshot read once at its start.
pub(crate) struct Frame<'a> {
    pub t: &'a I18n,
    pub c: &'a dyn Controller,
    pub snap: Arc<AppSnapshot>,
}

impl Frame<'_> {
    /// The chord loop as the render plays it now.
    pub fn loop_view(&self) -> LoopView {
        LoopView::from_bits(self.c.telemetry().chord_loop())
    }

    pub fn send(&self, cmd: Command) {
        if !self.c.send(cmd) {
            tracing::warn!("the conductor refused a command from the interface");
        }
    }

    pub fn request(&self, r: ServiceRequest) {
        if !self.c.request(r) {
            tracing::warn!("the services thread refused a request");
        }
    }
}

/// Whether the main view shows the song's score and the live staff.
fn staves_shown(f: &Frame<'_>) -> (bool, bool) {
    let song = f.snap.front == fk_engine::snapshot::Front::Song && f.snap.song.is_some();
    let score = &f.snap.config.score;
    (song && score.show_song, score.show_live)
}

/// What the window's size has to hold ([`zoom_for`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// The main view, or one that takes its place.
    Panel,
    /// The main view with the score or the live staff.
    Staves,
    Stage,
}

/// How much larger the interface is drawn in a window of `window` points
/// (at zoom 1), for the player's own `scale`. A window larger than the
/// panel was designed for draws it larger, rather than leaving room
/// empty; the staves need the design's height, so a smaller window draws
/// it smaller while they show.
pub fn zoom_for(window: egui::Vec2, scale: f32, shown: Shown) -> f32 {
    /// The points a grown panel is laid out in, at least: a little more
    /// than the design's, for longer faders and the staves.
    const GROWN: egui::Vec2 = vec2(1360.0, 850.0);
    /// The stage view shows less, to be read from farther.
    const STAGE: egui::Vec2 = vec2(1120.0, 700.0);
    const DESIGN_H: f32 = 800.0;
    const SMALLEST: f32 = 0.75;
    /// In steps, so a window being resized is not redrawn at every size.
    const STEP: f32 = 0.05;
    if window.x < 1.0 || window.y < 1.0 {
        return scale;
    }
    let least = if shown == Shown::Stage { STAGE } else { GROWN };
    let grow = (window.x / least.x).min(window.y / least.y);
    let fit = if grow > 1.0 {
        ((grow / STEP + 1e-3).floor() * STEP).max(1.0)
    } else if shown == Shown::Staves {
        (window.y / DESIGN_H).clamp(SMALLEST, 1.0)
    } else {
        1.0
    };
    // Growing on top of the player's scale never leaves the panel less
    // than the least window.
    let most = (window.x / MIN_WINDOW.x).min(window.y / MIN_WINDOW.y);
    (scale * fit).min(scale.max(most))
}

/// The least window the interface fits, points.
pub const MIN_WINDOW: egui::Vec2 = vec2(960.0, 640.0);

/// What the central area shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum View {
    #[default]
    Main,
    Settings,
    /// The style editor (Phase 7).
    Editor,
}

/// What the cockpit draws with: the main view's state it changes.
struct Cockpit<'a> {
    parts: &'a mut PartsState,
    registrations: &'a mut super::registrations::RegistrationBar,
    setlists: &'a mut super::setlists::SetlistPanel,
    score: &'a mut super::score::ScoreView,
    live: &'a mut super::score::LiveStaff,
    keyboard: &'a mut KeyboardView,
}

pub struct AppUi {
    controller: Arc<dyn Controller>,
    i18n: I18n,
    themed: bool,
    about_open: bool,
    view: View,
    settings: SettingsState,
    /// The language and zoom last applied (`None` before the first
    /// frame, which takes them as the app started with them).
    applied: Option<(Option<String>, f32)>,
    /// The gear asked to leave the settings.
    leave_settings: bool,
    parts: PartsState,
    keyboard: KeyboardView,
    /// The beat the panel's lamps blink with.
    pulse: super::pulse::Pulse,
    computer: super::computer_keys::ComputerKeys,
    picker: Option<Picker>,
    library: LibraryBrowser,
    registrations: super::registrations::RegistrationBar,
    setlists: super::setlists::SetlistPanel,
    /// Whether the window was last set full screen for the stage view.
    stage_shown: bool,
    status: StatusList,
    score: super::score::ScoreView,
    live: super::score::LiveStaff,
    editor: super::editor::EditorState,
    #[cfg(feature = "test-hooks")]
    fail_next_frame: bool,
}

impl AppUi {
    pub fn new(controller: Arc<dyn Controller>, i18n: I18n) -> Self {
        AppUi {
            controller,
            i18n,
            themed: false,
            about_open: false,
            view: View::Main,
            settings: SettingsState::default(),
            applied: None,
            leave_settings: false,
            parts: PartsState::default(),
            keyboard: KeyboardView::default(),
            pulse: super::pulse::Pulse::default(),
            computer: Default::default(),
            picker: None,
            library: LibraryBrowser::default(),
            registrations: super::registrations::RegistrationBar::default(),
            setlists: super::setlists::SetlistPanel::default(),
            stage_shown: false,
            status: StatusList::None,
            score: super::score::ScoreView::default(),
            live: super::score::LiveStaff::default(),
            editor: super::editor::EditorState::default(),
            #[cfg(feature = "test-hooks")]
            fail_next_frame: false,
        }
    }

    pub fn i18n(&self) -> &I18n {
        &self.i18n
    }

    /// The computer keyboard as a piano: this frame's letter presses and
    /// releases while it is switched on. Presses wait while a text field
    /// has the keyboard; releases always end their notes. Losing the
    /// window's focus lets every local note go.
    fn computer_keys(
        computer: &mut super::computer_keys::ComputerKeys,
        keyboard: &mut KeyboardView,
        ctx: &egui::Context,
        f: &Frame<'_>,
        typing: bool,
    ) {
        let on = f.snap.config.ui.computer_keyboard_notes;
        let mut out = Vec::new();
        let mut lost = false;
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::WindowFocused(false) => lost = true,
                    // A release always ends what its key holds, whatever
                    // the switch, the modifiers or the focus say now.
                    egui::Event::Key {
                        key,
                        pressed: false,
                        ..
                    } => computer.key(*key, false, false, &mut out),
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } if on
                        && !(modifiers.ctrl || modifiers.alt || modifiers.command)
                        && !typing =>
                    {
                        computer.key(*key, true, *repeat, &mut out);
                    }
                    _ => {}
                }
            }
            // A key no longer down whose release never came (some systems
            // swallow it while Command is held, or Shift renames the key).
            computer.sweep(&i.keys_down, &mut out);
        });
        for m in out {
            f.c.play(m);
        }
        if lost {
            computer.clear();
            keyboard.release();
            f.c.release_local();
        }
    }

    /// The switch that makes the computer keyboard play, and its octave.
    fn computer_switch(
        computer: &mut super::computer_keys::ComputerKeys,
        ui: &mut egui::Ui,
        f: &Frame<'_>,
    ) {
        let on = f.snap.config.ui.computer_keyboard_notes;
        ui.horizontal(|ui| {
            let name = f.t.tr("keyboard-computer");
            let look = if on {
                super::widgets::Look::On
            } else {
                super::widgets::Look::Plain
            };
            let r = super::widgets::button(ui, &name, &name, true, look, egui::Vec2::ZERO)
                .on_hover_text(f.t.tr("keyboard-computer-help"));
            if r.clicked() {
                if on {
                    computer.clear();
                    f.c.release_local();
                }
                super::widgets::edit_config(f, |c| c.ui.computer_keyboard_notes = !on);
            }
            if on {
                let octave = i64::from(computer.octave());
                ui.label(f.t.tr_args("keyboard-computer-octave", &[("octave", Arg::from(octave))]));
            }
            ui.add_space(12.0);
            super::score::live_toggle(ui, f);
        });
    }

    /// The main view (cockpit panel design): the style wing, the display
    /// and the performance wing on top; the transport block and the fader
    /// bank under them; the staves, when shown; the keyboard at the
    /// bottom. The top block takes the height the others leave.
    fn cockpit(c: Cockpit<'_>, ui: &mut Ui, f: &Frame<'_>) -> Option<wings::Ask> {
        const GAP: f32 = 8.0;
        /// The top block's height below which the wings' keys would not fit.
        const TOP_MIN: f32 = 372.0;
        const FADER_MAX: f32 = 190.0;
        /// Between the song's score and the live staff.
        const STAVES_GAP: f32 = 24.0;
        let area = ui.available_rect_before_wrap();
        let width = area.width();
        let (show_song, show_live) = staves_shown(f);
        // Both side by side, so each keeps the height it needs.
        let staff_w = if show_song && show_live {
            (width - STAVES_GAP) / 2.0
        } else {
            width
        };
        let mut staff = super::score::Want::default();
        if show_song {
            staff = staff.beside(super::score::prepare_song(f, c.score, staff_w));
        }
        if show_live {
            staff = staff.beside(super::score::live_want());
        }
        let staves = show_song || show_live;
        let keyboard_want = super::keyboard::view_height(width);
        let keyboard_min = super::keyboard::view_height(0.0);
        let bank_min = parts::bank_height(parts::FADER_MIN);
        // The staves take what is to spare, and never less than reads well
        // while the others can give it: the faders first; then the top
        // block, down to what its wings need; then the keyboard, down to
        // its floor. Last the staves are drawn smaller.
        let staff_want = if staves {
            let spare = area.height() - TOP_MIN - 3.0 * GAP - keyboard_want - bank_min;
            spare.clamp(staff.least, staff.most.max(staff.least)) + GAP
        } else {
            0.0
        };
        let spare = area.height() - TOP_MIN - 2.0 * GAP - staff_want - keyboard_want - bank_min;
        let fader = (parts::FADER_MIN + spare.max(0.0) * 0.5).min(FADER_MAX);
        let bank_h = parts::bank_height(fader);
        let mut keyboard_h = keyboard_want;
        let mut staff_room = staff_want;
        let mut over =
            wings::TOP_FLOOR - (area.height() - 2.0 * GAP - staff_room - bank_h - keyboard_h);
        if over > 0.0 {
            let give = over.min(keyboard_h - keyboard_min).max(0.0);
            keyboard_h -= give;
            over -= give;
        }
        if over > 0.0 {
            staff_room = (staff_room - over).max(0.0);
        }
        let top_h = area.height() - 2.0 * GAP - staff_room - bank_h - keyboard_h;
        let top = egui::Rect::from_min_size(area.min, vec2(width, top_h));
        let wing_w = wings::wing_width(width);
        let left = egui::Rect::from_min_size(top.min, vec2(wing_w, top_h));
        let right = egui::Rect::from_min_max(egui::pos2(top.right() - wing_w, top.top()), top.max);
        let screen = egui::Rect::from_min_max(
            egui::pos2(left.right() + 14.0, top.top()),
            egui::pos2(right.left() - 14.0, top.bottom()),
        );
        let ask = wings::style_wing(ui, f, left);
        display::show(ui, f, c.parts, screen);
        let ask = ask.or(wings::performance_wing(
            ui,
            f,
            right,
            c.registrations,
            c.setlists,
        ));
        let controls = egui::Rect::from_min_size(
            egui::pos2(area.left(), top.bottom() + GAP),
            vec2(width, bank_h),
        );
        // Wider when the fader bank has the room to spare.
        let transport_w = (width - parts::BANK_WIDTH).clamp(wing_w, wings::transport_width(wing_w));
        let transport = egui::Rect::from_min_size(controls.min, vec2(transport_w, bank_h));
        wings::transport_block(ui, f, transport);
        let bank = egui::Rect::from_min_max(
            egui::pos2(transport.right() + 14.0, controls.top()),
            controls.max,
        );
        parts::fader_bank(ui, f, c.parts, bank);
        parts::panels(ui, f, c.parts);
        let mut y = controls.bottom() + GAP;
        if staves {
            let room = egui::Rect::from_min_max(
                egui::pos2(area.left(), y),
                egui::pos2(area.right(), y + (staff_room - GAP).max(0.0)),
            );
            let (left, right) = if show_song && show_live {
                (
                    room.with_max_x(room.left() + staff_w),
                    room.with_min_x(room.right() - staff_w),
                )
            } else {
                (room, room)
            };
            if show_song {
                super::score::show_song(ui, f, c.score, left);
            }
            if show_live {
                super::score::show_live(ui, f, c.live, right);
            }
            y += staff_room;
        }
        let board = egui::Rect::from_min_max(
            egui::pos2(area.left(), y.max(area.bottom() - keyboard_h)),
            area.max,
        );
        let names = (
            f.t.tr("keyboard-name"),
            f.t.tr("keyboard-split"),
            f.t.tr("keyboard-pitch-wheel"),
        );
        let zones = f.snap.zones;
        // The keys give no chords while the loop plays (R78).
        let chord_zone = zones.accompaniment
            && f.snap.transport.accompaniment
            && f.loop_view().looping != LoopLight::On;
        let controller = f.c;
        let mut play = |m| controller.play(m);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(board)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        if let Some(split) = c.keyboard.show(
            &mut child,
            f.c.telemetry(),
            zones.split_point,
            chord_zone,
            (&names.0, &names.1, &names.2),
            &mut play,
        ) {
            f.send(Command::SetZones(fk_model::zones::ZoneSettings {
                split_point: split,
                ..zones
            }));
        }
        ui.advance_cursor_after_rect(area);
        ask
    }

    pub fn controller(&self) -> &Arc<dyn Controller> {
        &self.controller
    }

    /// Makes the next frame panic (the panic-isolation test).
    #[cfg(feature = "test-hooks")]
    pub fn fail_next_frame(&mut self) {
        self.fail_next_frame = true;
    }

    /// Closes windows and popups: what "Restart interface" starts from.
    pub fn reset_view(&mut self) {
        self.about_open = false;
        if self.controller.snapshot().learn.is_some() && !self.controller.send(Command::Learn(None))
        {
            tracing::warn!("the conductor refused to cancel learning");
        }
        self.leave_settings = false;
        self.view = View::Main;
        self.settings = SettingsState::default();
        self.parts = PartsState::default();
        self.keyboard = KeyboardView::default();
        self.computer.clear();
        self.controller.release_local();
        self.picker = None;
        if self.library.open {
            self.library.open = false;
            if !self.controller.send(Command::Preview(None)) {
                tracing::warn!("the conductor refused to stop a preview");
            }
        }
        self.status = StatusList::None;
    }

    /// The keys the on-screen keyboard drew lit in the last frame.
    pub fn lit_keys(&self) -> Vec<u8> {
        self.keyboard.lit_keys()
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        // Every view keeps clear of the window's edges; the stage view,
        // read from a distance on a full screen, more so.
        let stage = self.view == View::Main && self.controller.snapshot().config.ui.stage_mode;
        let margin = if stage {
            egui::Margin::symmetric(theme::MARGIN_X * 2, theme::MARGIN_Y * 2)
        } else {
            egui::Margin::symmetric(theme::MARGIN_X, theme::MARGIN_Y)
        };
        egui::Frame::new()
            .inner_margin(margin)
            .show(ui, |ui| self.body(ui));
    }

    fn body(&mut self, ui: &mut Ui) {
        #[cfg(feature = "test-hooks")]
        if std::mem::take(&mut self.fail_next_frame) {
            #[allow(clippy::panic)]
            {
                panic!("injected interface failure");
            }
        }
        let ctx = ui.ctx().clone();
        if !self.themed {
            fonts::install(&ctx);
            theme::apply(&ctx);
            self.themed = true;
        }
        self.apply_interface(&ctx);
        let stage = self.view == View::Main && self.controller.snapshot().config.ui.stage_mode;
        let entering = stage && !self.stage_shown;
        if stage != self.stage_shown {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(stage));
            self.stage_shown = stage;
        }
        // The main view's read-out carries these keys.
        if !stage && self.view != View::Main {
            self.top_bar(ui);
        }
        let f = Frame {
            t: &self.i18n,
            c: self.controller.as_ref(),
            snap: self.controller.snapshot(),
        };
        let tel = f.c.telemetry();
        let now = ctx.input(|i| i.time);
        let phase = self.pulse.update(now, tel.bar(), tel.beat(), tel.tempo());
        super::widgets::set_beat(
            &ctx,
            super::widgets::Beat {
                phase,
                downbeat: self.pulse.downbeat(),
            },
        );
        if entering {
            // The stage view draws none of these windows: close them, so
            // the shortcuts (Escape for Panic, F11 to leave) keep working.
            self.setlists.close(&f);
            self.about_open = false;
            if self.registrations.naming() {
                self.registrations.cancel(&f);
            }
            if self.library.open {
                self.library.open = false;
                f.send(Command::Preview(None));
            }
        }
        self.library.follow_action(&f);
        let typing = ctx.egui_wants_keyboard_input();
        Self::computer_keys(&mut self.computer, &mut self.keyboard, &ctx, &f, typing);
        // Shortcuts first: this frame's key presses, unless a field is
        // being typed in or a window is open (Escape closes the window).
        if !self.about_open
            && !self.library.open
            && !self.registrations.naming()
            && !self.setlists.open
            && self.view == View::Main
        {
            let notes = f.snap.config.ui.computer_keyboard_notes;
            let rest = |k: egui::Key| notes && super::computer_keys::is_taken(k);
            for action in shortcuts::pressed(&ctx, &f.snap.config.controls.shortcuts, &rest) {
                match action {
                    // In store mode a slot key asks for a name first, as
                    // the slot button does.
                    fk_model::control::ControlAction::Registration(n)
                        if f.snap.memory
                            && u32::from(n) < f.snap.config.registration.slots_per_bank =>
                    {
                        self.registrations.ask_name(usize::from(n), &f);
                    }
                    _ => {
                        f.send(Command::Control(action));
                    }
                }
            }
        }
        if stage || self.view != View::Main {
            // The board is not drawn: a key the mouse holds lets go.
            if let Some(key) = self.keyboard.release() {
                f.c.play(fk_midi::MidiMessage::NoteOff { ch: 0, key, vel: 0 });
            }
        }
        if stage {
            super::stage::show(ui, &f);
            ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(
                f.snap.config.ui.refresh_ms,
            )));
            return;
        }
        let main_view = self.view == View::Main;
        let computer = &mut self.computer;
        let list = &mut self.status;
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // The switches of the on-screen keyboard's view.
                    if main_view {
                        Self::computer_switch(computer, ui, &f);
                        ui.add_space(12.0);
                    }
                    status::show(ui, &f, list);
                });
            });
        if std::mem::take(&mut self.leave_settings) {
            settings::leave(&f, &mut self.settings);
            self.view = View::Main;
        }
        if self.view == View::Editor {
            super::editor::show(ui, &f, &mut self.editor);
            ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(
                f.snap.config.ui.refresh_ms,
            )));
            if self.about_open && !about::show(&ctx, &self.i18n) {
                self.about_open = false;
            }
            return;
        }
        if self.view == View::Settings {
            if settings::show(ui, &f, &mut self.settings) == Outcome::Leave {
                self.view = View::Main;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(
                f.snap.config.ui.refresh_ms,
            )));
            if self.about_open && !about::show(&ctx, &self.i18n) {
                self.about_open = false;
            }
            return;
        }
        let ask = Self::cockpit(
            Cockpit {
                parts: &mut self.parts,
                registrations: &mut self.registrations,
                setlists: &mut self.setlists,
                score: &mut self.score,
                live: &mut self.live,
                keyboard: &mut self.keyboard,
            },
            ui,
            &f,
        );
        match ask {
            Some(wings::Ask::Library(kind)) => self.library.open_on(Some(kind)),
            Some(wings::Ask::Editor) => self.view = View::Editor,
            Some(wings::Ask::Settings) => self.view = View::Settings,
            Some(wings::Ask::About) => self.about_open = true,
            None => {}
        }
        if let Some(part) = self.parts.picker.take() {
            self.picker = Some(Picker::new(part));
        }
        if let Some(p) = &mut self.picker
            && !p.show(&ctx, &f)
        {
            self.picker = None;
        }
        self.library.show(&ctx, &f);
        self.setlists.window(&ctx, &f);
        // Held keys, bar, chord and the snapshot change with no input
        // event: redraw on a timer.
        ctx.request_repaint_after(std::time::Duration::from_millis(u64::from(
            f.snap.config.ui.refresh_ms,
        )));
        if self.about_open && !about::show(&ctx, &self.i18n) {
            self.about_open = false;
        }
    }

    /// Follows the configured language and scale, so a change in the
    /// settings shows at once, and the window's size ([`zoom_for`]).
    fn apply_interface(&mut self, ctx: &egui::Context) {
        let f = Frame {
            t: &self.i18n,
            c: self.controller.as_ref(),
            snap: self.controller.snapshot(),
        };
        let ui = &f.snap.config.ui;
        let (song, live) = staves_shown(&f);
        let shown = match self.view {
            View::Main if ui.stage_mode => Shown::Stage,
            View::Main if song || live => Shown::Staves,
            _ => Shown::Panel,
        };
        let window = ctx.viewport_rect().size() * ctx.zoom_factor();
        let zoom = zoom_for(window, ui.scale, shown);
        let now = (ui.language.clone(), zoom);
        match &self.applied {
            Some((lang, was)) => {
                if (*was - zoom).abs() > 1e-3 {
                    ctx.set_zoom_factor(zoom);
                }
                if *lang != now.0 {
                    self.i18n = I18n::new(now.0.as_deref());
                }
            }
            None => ctx.set_zoom_factor(zoom),
        }
        self.applied = Some(now);
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(self.i18n.tr("app-name"))
                    .font(fonts::semibold(15.0))
                    .color(theme::TEXT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let about = self.i18n.tr("about-open");
                let button = ui
                    .add(egui::Button::new(egui_phosphor::regular::INFO))
                    .on_hover_text(&about);
                button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &about));
                if button.clicked() {
                    self.about_open = true;
                }
                let name = self.i18n.tr("settings-open");
                let gear = ui
                    .add(egui::Button::new(egui_phosphor::regular::GEAR_SIX))
                    .on_hover_text(&name);
                gear.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                let name = self.i18n.tr("editor-open");
                let pencil = ui
                    .add(egui::Button::new(egui_phosphor::regular::PENCIL_SIMPLE))
                    .on_hover_text(&name);
                pencil.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                if pencil.clicked() {
                    self.view = match self.view {
                        View::Editor => View::Main,
                        _ => View::Editor,
                    };
                }
                if gear.clicked() {
                    match self.view {
                        View::Main | View::Editor => self.view = View::Settings,
                        // Left once the frame's snapshot is read.
                        View::Settings => self.leave_settings = true,
                    }
                }
            });
        });
    }
}
