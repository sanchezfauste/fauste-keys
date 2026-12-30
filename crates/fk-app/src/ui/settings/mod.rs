//! The settings (spec §6.3): one tab per area, each reading the snapshot
//! and sending commands; nothing here blocks.

mod arranger;
mod audio;
mod controls;
mod interface;
mod library;
mod mic;
mod midi;
mod sound;

use egui::{RichText, Ui};

use super::app::Frame;
use super::theme;
use super::widgets::{self, Look};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Audio,
    Midi,
    Controls,
    Arranger,
    Sound,
    Library,
    Interface,
}

impl Tab {
    const ALL: [Tab; 7] = [
        Tab::Audio,
        Tab::Midi,
        Tab::Controls,
        Tab::Arranger,
        Tab::Sound,
        Tab::Library,
        Tab::Interface,
    ];

    fn key(self) -> &'static str {
        match self {
            Tab::Audio => "settings-audio",
            Tab::Midi => "settings-midi",
            Tab::Controls => "settings-controls",
            Tab::Arranger => "settings-arranger",
            Tab::Sound => "settings-sound",
            Tab::Library => "settings-library",
            Tab::Interface => "settings-interface",
        }
    }
}

#[derive(Default)]
pub(crate) struct SettingsState {
    pub tab: Tab,
    /// The interface scale while its slider is held.
    pub scale: Option<f32>,
    /// The stage lyrics size while its slider is held.
    pub lyrics_scale: Option<f32>,
    pub live_bars: Option<f32>,
    pub audio: audio::AudioDraft,
    pub controls: controls::ControlsState,
    /// The late-fill point, split point and voice count while dragged.
    pub late_fill: Option<f32>,
    pub split: Option<u8>,
    pub voices: Option<u32>,
    /// The tap count and fixed velocity while dragged.
    pub taps: Option<u8>,
    pub chord_window: Option<u16>,
    pub late_chord: Option<u16>,
    /// The harmony volume and echo repeats while dragged.
    pub harmony_volume: Option<u8>,
    pub echo_repeats: Option<u8>,
    /// The microphone's numbers while dragged (Phase 6).
    pub mic: mic::MicDraft,
    pub slots: Option<u8>,
    pub fixed: Option<u8>,
    /// A combo popup was open at the end of the last frame.
    pub popup_open: bool,
    /// The sound picker, choosing for a sound-map entry.
    pub picker: Option<crate::ui::picker::Picker>,
}

/// What the settings ask of the app after a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Stay,
    Leave,
}

pub(crate) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut SettingsState) -> Outcome {
    let mut outcome = Outcome::Stay;
    ui.horizontal(|ui| {
        let back = f.t.tr("settings-back");
        if widgets::action(ui, &back, &back, true, egui::vec2(0.0, 0.0)).clicked() {
            outcome = Outcome::Leave;
        }
        ui.add_space(12.0);
        for tab in Tab::ALL {
            let name = f.t.tr(tab.key());
            let look = if state.tab == tab {
                Look::On
            } else {
                Look::Plain
            };
            if widgets::button(ui, &name, &name, true, look, egui::vec2(0.0, 0.0)).clicked()
                && state.tab != tab
            {
                state.tab = tab;
                state.audio = audio::AudioDraft::default();
                cancel_learn(f, state);
            }
        }
    });
    ui.separator();
    // Escape answers a learning or question of the Controls tab first.
    let capturing = state.controls.capturing(f);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| match state.tab {
            Tab::Interface => interface::show(ui, f, state),
            Tab::Audio => audio::show(ui, f, state),
            Tab::Midi => midi::show(ui, f, state),
            Tab::Controls => controls::show(ui, f, &mut state.controls),
            Tab::Arranger => arranger::show(ui, f, state),
            Tab::Sound => sound::show(ui, f, state),
            Tab::Library => library::show(ui, f),
        });
    let ctx = ui.ctx().clone();
    if let Some(p) = &mut state.picker {
        if !p.show(&ctx, f) {
            state.picker = None;
        }
        // Escape closes the picker, not the settings.
        return outcome;
    }
    // A popup open in the last frame took this Escape to close itself.
    let popup_was_open = std::mem::replace(&mut state.popup_open, egui::Popup::is_any_open(&ctx));
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if escape && !popup_was_open && !capturing && !ui.ctx().text_edit_focused() {
        outcome = Outcome::Leave;
    }
    if outcome == Outcome::Leave {
        leave(f, state);
    }
    outcome
}

/// A row: a caption on the left, the control on the right. Both wrap when
/// their card is narrow.
pub(crate) fn row(ui: &mut Ui, caption: &str, add: impl FnOnce(&mut Ui)) {
    let width = (ui.available_width() * 0.42).min(220.0);
    row_with(ui, caption, width, add);
}

/// A row whose caption takes `width` points.
pub(crate) fn row_with(ui: &mut Ui, caption: &str, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(width);
            if !caption.is_empty() {
                ui.add(
                    egui::Label::new(RichText::new(caption).color(theme::NEUTRAL_400))
                        .wrap()
                        .selectable(false),
                );
            }
        });
        ui.horizontal_wrapped(add);
    });
}

/// The cards of a tab, their titles given by message.
fn cards(ui: &mut Ui, f: &Frame<'_>, titles: &[&str], add: impl FnMut(&mut Ui, usize)) {
    let titles: Vec<String> = titles.iter().map(|k| f.t.tr(k)).collect();
    crate::ui::cards::show(ui, &titles, add);
}

/// A combo box named `name` for accessibility, showing `selected`.
pub(crate) fn combo(
    ui: &mut Ui,
    id: &str,
    name: &str,
    selected: impl Into<egui::WidgetText>,
    items: impl FnOnce(&mut Ui),
) {
    let r = egui::ComboBox::from_id_salt(id)
        .selected_text(selected)
        // Long lists (the actions) show whole, not in a short scroll.
        .height(600.0)
        .show_ui(ui, items);
    r.response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, name));
}

/// What leaving the settings does, however they are left (Back, Escape,
/// the gear): drafts are dropped and a waiting Learn is cancelled.
pub(crate) fn leave(f: &Frame<'_>, state: &mut SettingsState) {
    state.audio = audio::AudioDraft::default();
    state.picker = None;
    cancel_learn(f, state);
}

/// A Learn waiting for a control ends when its tab or the settings close,
/// so the next pedal press acts as usual.
fn cancel_learn(f: &Frame<'_>, state: &mut SettingsState) {
    state.controls.cancel();
    if f.snap.learn.is_some() || f.snap.learn_offer.is_some() {
        f.send(fk_engine::conductor::Command::Learn(None));
    }
}
