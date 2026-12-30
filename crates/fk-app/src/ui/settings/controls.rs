//! Controls: the pedal switch settings and the bindings editor (Phase 2
//! design §2.4): every bindable action with its MIDI control and its
//! computer key, each learnable, removable and resettable.

use egui::{Ui, vec2};
use fk_engine::conductor::Command;
use fk_model::config::Config;
use fk_model::control::{
    Binding, ControlAction, Shortcut, bind_control, bind_key, control_owner, default_bindings,
    default_control, default_key, default_shortcuts, key_owner,
};

use super::row;
use crate::i18n::Arg;
use crate::ui::app::Frame;
use crate::ui::cards;
use crate::ui::format::{action_name, bindable_actions, source_name};
use crate::ui::theme;
use crate::ui::widgets::{self, Look, edit_config, gesture_number};

/// As high as a key with a light window, so a row is even.
const ICON: egui::Vec2 = egui::Vec2::new(26.0, 30.0);
/// The width of a key's name, and the least a column of bindings takes.
const KEY_W: f32 = 68.0;
const LIST_MIN: f32 = 500.0;

/// What a question would do when answered Move.
#[derive(Clone, Debug)]
enum Intent {
    /// Give the action this key.
    Key(String),
    /// Give the action its default control and key.
    Reset,
}

/// A move that takes a control or key from another action, waiting for
/// Move or Keep. The lists are worked out again from the snapshot of the
/// frame Move is pressed in, so nothing learned meanwhile is lost.
#[derive(Clone, Debug)]
struct Ask {
    action: ControlAction,
    intent: Intent,
}

/// The lists an intent gives, from `f`'s snapshot, and what it would take
/// from other actions (as shown, and from which action).
struct Plan {
    taken: Vec<(String, ControlAction)>,
    bindings: Option<Vec<Binding>>,
    shortcuts: Option<Vec<Shortcut>>,
}

/// A key name as egui spells it (`ArrowUp` and `Up` are one key); a name
/// egui does not know stays as it is.
fn canon(key: &str) -> String {
    egui::Key::from_name(key).map_or_else(|| key.to_owned(), |k| k.name().to_owned())
}

/// The shortcuts with every key spelled one way.
fn canon_shortcuts(list: &[Shortcut]) -> Vec<Shortcut> {
    list.iter()
        .map(|s| Shortcut {
            key: canon(&s.key),
            action: s.action,
        })
        .collect()
}

fn plan(f: &Frame<'_>, action: ControlAction, intent: &Intent) -> Plan {
    let c = &f.snap.config.controls;
    let current = canon_shortcuts(&c.shortcuts);
    let mut taken = Vec::new();
    let mut shortcuts = current.clone();
    let mut bindings = c.bindings.clone();
    let key = match intent {
        Intent::Key(k) => Some(canon(k)),
        Intent::Reset => {
            shortcuts.retain(|s| s.action != action);
            bindings.retain(|b| b.action != action);
            if let Some(source) = default_control(action) {
                if let Some(other) = control_owner(&c.bindings, &source, action) {
                    taken.push((source_name(f.t, &source), other));
                }
                bind_control(&mut bindings, Binding { source, action });
            }
            default_key(action).map(|k| canon(&k))
        }
    };
    if let Some(key) = key {
        if let Some(other) = key_owner(&current, &key, action) {
            taken.push((key.clone(), other));
        }
        bind_key(&mut shortcuts, Shortcut { key, action });
    }
    Plan {
        taken,
        bindings: (bindings != c.bindings).then_some(bindings),
        shortcuts: (shortcuts != current || current != c.shortcuts).then_some(shortcuts),
    }
}

/// Works an intent out and applies it, or asks first when it takes
/// something from another action.
fn propose(f: &Frame<'_>, state: &mut ControlsState, action: ControlAction, intent: Intent) {
    let p = plan(f, action, &intent);
    if p.taken.is_empty() {
        apply(f, p);
    } else {
        state.ask = Some(Ask { action, intent });
    }
}

#[derive(Default)]
pub(crate) struct ControlsState {
    /// The action waiting for a computer key.
    key_learn: Option<ControlAction>,
    ask: Option<Ask>,
    threshold: Option<u8>,
    hysteresis: Option<u8>,
    debounce: Option<u16>,
}

impl ControlsState {
    /// Whether this tab takes the keyboard (Escape cancels here rather
    /// than leaving the settings).
    pub(crate) fn capturing(&self, f: &Frame<'_>) -> bool {
        self.key_learn.is_some()
            || self.ask.is_some()
            || f.snap.learn.is_some()
            || f.snap.learn_offer.is_some()
    }

    /// Drops any learning or question.
    pub(crate) fn cancel(&mut self) {
        self.key_learn = None;
        self.ask = None;
    }
}

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>, state: &mut ControlsState) {
    super::cards(ui, f, &["card-switches"], |ui, _| pedals(ui, f, state));
    let restore = f.t.tr("settings-restore-controls");
    if widgets::action(ui, &restore, &restore, true, egui::Vec2::ZERO).clicked() {
        state.cancel();
        if f.snap.learn.is_some() {
            f.send(Command::Learn(None));
        }
        f.send(Command::SetBindings(default_bindings()));
        f.send(Command::SetShortcuts(default_shortcuts()));
    }
    learning(ui, f, state);
    // Escape stops a MIDI learn (a key learn reads its own Escape).
    if f.snap.learn.is_some()
        && state.ask.is_none()
        && f.snap.learn_offer.is_none()
        && ui.input(|i| i.key_pressed(egui::Key::Escape))
    {
        f.send(Command::Learn(None));
    }
    read_key(ui, f, state);
    table(ui, f, state);
    ask(ui.ctx(), f, state);
}

fn pedals(ui: &mut Ui, f: &Frame<'_>, state: &mut ControlsState) {
    let c = &f.snap.config.controls;
    let n = cards::columns(ui.available_width(), 280.0, 3);
    cards::split(ui, n, |ui, column| {
        for i in (column..3).step_by(n) {
            match i {
                0 => {
                    let name = f.t.tr("settings-switch-threshold");
                    let (held, saved) = (&mut state.threshold, c.switch_threshold);
                    row(ui, &name, |ui| {
                        if let Some(v) = gesture_number(ui, held, saved, 1..=127, &name) {
                            edit_config(f, |c| c.controls.switch_threshold = v);
                        }
                    });
                }
                1 => {
                    let name = f.t.tr("settings-switch-hysteresis");
                    let (held, saved) = (&mut state.hysteresis, c.switch_hysteresis);
                    row(ui, &name, |ui| {
                        if let Some(v) = gesture_number(ui, held, saved, 0..=32, &name) {
                            edit_config(f, |c| c.controls.switch_hysteresis = v);
                        }
                    });
                }
                _ => {
                    let name = f.t.tr("settings-switch-debounce");
                    let (held, saved) = (&mut state.debounce, c.switch_debounce_ms);
                    row(ui, &name, |ui| {
                        if let Some(v) = gesture_number(ui, held, saved, 0..=500, &name) {
                            edit_config(f, |c| c.controls.switch_debounce_ms = v);
                        }
                    });
                }
            }
        }
    });
}

/// The line saying what is being learned, with Cancel.
fn learning(ui: &mut Ui, f: &Frame<'_>, state: &mut ControlsState) {
    let text = match (f.snap.learn, state.key_learn) {
        (Some(a), _) => f.t.tr_args(
            "settings-learning",
            &[("action", Arg::from(action_name(f.t, a).as_str()))],
        ),
        (None, Some(a)) => f.t.tr_args(
            "settings-learning-key",
            &[("action", Arg::from(action_name(f.t, a).as_str()))],
        ),
        (None, None) => return,
    };
    ui.horizontal(|ui| {
        ui.colored_label(theme::PENDING, text);
        let cancel = f.t.tr("settings-cancel");
        if widgets::action(ui, &cancel, &cancel, true, egui::Vec2::ZERO).clicked() {
            if f.snap.learn.is_some() {
                f.send(Command::Learn(None));
            }
            state.key_learn = None;
        }
    });
}

/// While a key is being learned: the next key press, without Ctrl, Alt or
/// Command; Escape cancels.
fn read_key(ui: &mut Ui, f: &Frame<'_>, state: &mut ControlsState) {
    let Some(action) = state.key_learn else {
        return;
    };
    if state.ask.is_some() {
        return;
    }
    let pressed = ui.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if !(modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd) => {
                Some(*key)
            }
            _ => None,
        })
    });
    let Some(key) = pressed else {
        return;
    };
    state.key_learn = None;
    if key == egui::Key::Escape {
        return;
    }
    propose(f, state, action, Intent::Key(key.name().to_owned()));
}

/// The bindings, running down as many columns as fit.
fn table(ui: &mut Ui, f: &Frame<'_>, state: &mut ControlsState) {
    let actions = bindable_actions();
    let n = cards::columns(ui.available_width(), LIST_MIN, 3);
    let each = actions.len().div_ceil(n).max(1);
    cards::split(ui, n, |ui, column| {
        if let Some(part) = actions.chunks(each).nth(column) {
            list(ui, f, state, column, part);
        }
    });
}

/// A text `width` points wide, cut (with the whole text on hover) when it
/// is longer.
fn cell(ui: &mut Ui, width: f32, text: String) {
    ui.horizontal(|ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(text).truncate());
    });
}

fn list(
    ui: &mut Ui,
    f: &Frame<'_>,
    state: &mut ControlsState,
    column: usize,
    actions: &[ControlAction],
) {
    let cfg: &Config = &f.snap.config;
    let t = f.t;
    // What the buttons, the key and the seven gaps leave to the two names.
    let gap = ui.spacing().item_spacing.x;
    let room = (ui.available_width() - 5.0 * ICON.x - KEY_W - 7.0 * gap).max(160.0);
    egui::Grid::new(("controls", column))
        .striped(true)
        .num_columns(8)
        .min_col_width(0.0)
        .show(ui, |ui| {
            for &action in actions {
                let name = action_name(t, action);
                let arg = |k: &str| t.tr_args(k, &[("action", Arg::from(name.as_str()))]);
                cell(ui, room * 0.55, name.clone());
                let control = cfg.controls.bindings.iter().find(|b| b.action == action);
                let source = control.map_or_else(|| "–".to_owned(), |b| source_name(t, &b.source));
                cell(ui, room * 0.45, source);
                let learn = arg("settings-learn-control");
                let look = if f.snap.learn == Some(action) {
                    Look::Lit
                } else {
                    Look::Plain
                };
                if widgets::button(
                    ui,
                    egui_phosphor::regular::CROSSHAIR,
                    &learn,
                    true,
                    look,
                    ICON,
                )
                .clicked()
                {
                    state.key_learn = None;
                    f.send(Command::Learn(Some(action)));
                }
                let remove = arg("settings-remove-control");
                if widgets::action(
                    ui,
                    egui_phosphor::regular::TRASH,
                    &remove,
                    control.is_some(),
                    ICON,
                )
                .clicked()
                {
                    let mut list = cfg.controls.bindings.clone();
                    list.retain(|b| b.action != action);
                    f.send(Command::SetBindings(list));
                }
                let key = cfg.controls.shortcuts.iter().find(|s| s.action == action);
                let shown = key.map_or_else(|| "–".to_owned(), |s| canon(&s.key));
                cell(ui, KEY_W, shown);
                let learn = arg("settings-learn-key");
                let look = if state.key_learn == Some(action) {
                    Look::Lit
                } else {
                    Look::Plain
                };
                if widgets::button(
                    ui,
                    egui_phosphor::regular::KEYBOARD,
                    &learn,
                    true,
                    look,
                    ICON,
                )
                .clicked()
                {
                    if f.snap.learn.is_some() {
                        f.send(Command::Learn(None));
                    }
                    state.key_learn = Some(action);
                }
                let remove = arg("settings-remove-key");
                if widgets::action(
                    ui,
                    egui_phosphor::regular::TRASH,
                    &remove,
                    key.is_some(),
                    ICON,
                )
                .clicked()
                {
                    let mut list = cfg.controls.shortcuts.clone();
                    list.retain(|s| s.action != action);
                    f.send(Command::SetShortcuts(list));
                }
                let reset = arg("settings-reset-action");
                if widgets::action(
                    ui,
                    egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
                    &reset,
                    true,
                    ICON,
                )
                .clicked()
                {
                    propose(f, state, action, Intent::Reset);
                }
                ui.end_row();
            }
        });
}

fn apply(f: &Frame<'_>, p: Plan) {
    if let Some(b) = p.bindings {
        f.send(Command::SetBindings(b));
    }
    if let Some(s) = p.shortcuts {
        f.send(Command::SetShortcuts(s));
    }
}

/// The Move / Keep window, for this tab's questions and the conductor's
/// learn offer.
fn ask(ctx: &egui::Context, f: &Frame<'_>, state: &mut ControlsState) {
    let t = f.t;
    let (lines, action) = match (&state.ask, &f.snap.learn_offer) {
        (Some(a), _) => (plan(f, a.action, &a.intent).taken, a.action),
        (None, Some((b, other))) => (vec![(source_name(t, &b.source), *other)], b.action),
        (None, None) => return,
    };
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("controls-move")).show(ctx, |ui| {
        ui.set_max_width(420.0);
        for (what, other) in &lines {
            ui.label(t.tr_args(
                "settings-move-question",
                &[
                    ("what", Arg::from(what.as_str())),
                    ("other", Arg::from(action_name(t, *other).as_str())),
                    ("action", Arg::from(action_name(t, action).as_str())),
                ],
            ));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let mv = t.tr("settings-move");
            if widgets::action(ui, &mv, &mv, true, vec2(90.0, 26.0)).clicked() {
                answer = Some(true);
            }
            let keep = t.tr("settings-keep");
            if widgets::action(ui, &keep, &keep, true, vec2(90.0, 26.0)).clicked() {
                answer = Some(false);
            }
        });
    });
    if modal.should_close() && answer.is_none() {
        answer = Some(false);
    }
    let Some(yes) = answer else {
        return;
    };
    match state.ask.take() {
        Some(a) => {
            if yes {
                apply(f, plan(f, a.action, &a.intent));
            }
        }
        None => {
            f.send(Command::ConfirmLearn(yes));
        }
    }
}
