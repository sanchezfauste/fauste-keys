//! The registration bar (Phase 2 design §2.2): the selected bank, its
//! slots, store mode and the freeze set.

use egui::{Ui, vec2};
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;
use fk_model::registration::FreezeGroup;

use super::app::Frame;
use super::widgets::{Look, action, button, caption, edit_config};

const SLOT: egui::Vec2 = egui::Vec2::new(84.0, 30.0);
const SMALL: egui::Vec2 = egui::Vec2::new(26.0, 30.0);

/// The bar's own state: the name being typed for a store.
#[derive(Default)]
pub struct RegistrationBar {
    /// The slot being stored and the name typed so far.
    naming: Option<(usize, String)>,
    focus_name: bool,
}

fn freeze_key(g: FreezeGroup) -> &'static str {
    match g {
        FreezeGroup::Style => "freeze-style",
        FreezeGroup::Sounds => "freeze-sounds",
        FreezeGroup::Split => "freeze-split",
        FreezeGroup::Transpose => "freeze-transpose",
        FreezeGroup::Effects => "freeze-effects",
    }
}

impl RegistrationBar {
    /// Opens the name window to store into `slot`, prefilled with the
    /// loaded style's name.
    pub fn ask_name(&mut self, slot: usize, f: &Frame<'_>) {
        let name = f.snap.style.as_ref().map_or_else(
            || {
                f.t.tr_args("registration-default-name", &[("n", (slot + 1).into())])
            },
            |s| s.name.clone(),
        );
        self.naming = Some((slot, name));
        self.focus_name = true;
    }

    /// Whether the name window is open (it takes the keyboard).
    pub fn naming(&self) -> bool {
        self.naming.is_some()
    }

    /// Closes the name window as its Cancel does.
    pub fn cancel(&mut self, f: &Frame<'_>) {
        f.send(Command::SetStoreMode(false));
        self.naming = None;
    }

    pub fn show(&mut self, ui: &mut Ui, f: &Frame<'_>) {
        let t = f.t;
        let snap = &f.snap;
        let bank = snap.banks.get(snap.bank);
        ui.horizontal(|ui| {
            caption(ui, t.tr("registration-group"));
            let prev = t.tr("action-previous-bank");
            if action(ui, egui_phosphor::regular::CARET_LEFT, &prev, true, SMALL).clicked() {
                f.send(Command::Control(ControlAction::PreviousBank));
            }
            let name = bank.map_or_else(String::new, |b| b.name.clone());
            ui.label(t.tr_args("registration-bank", &[("name", name.as_str().into())]));
            let next = t.tr("action-next-bank");
            if action(ui, egui_phosphor::regular::CARET_RIGHT, &next, true, SMALL).clicked() {
                f.send(Command::Control(ControlAction::NextBank));
            }
            let add = t.tr("registration-add-bank");
            if action(ui, egui_phosphor::regular::PLUS, &add, true, SMALL).clicked() {
                f.send(Command::AddBank);
            }
            ui.add_space(12.0);
            // The slot last recalled, when it is in the bank shown.
            let current = snap
                .recalled
                .as_ref()
                .filter(|(name, _)| bank.is_some_and(|b| &b.name == name))
                .map(|(_, slot)| usize::from(*slot));
            let slots = snap.config.registration.slots_per_bank as usize;
            for i in 0..slots {
                let reg = bank.and_then(|b| b.slots.get(i)).and_then(Option::as_ref);
                let n = i + 1;
                let (text, label, look) = match reg {
                    Some(r) if current == Some(i) => (
                        format!("{n} {}", short(&r.name)),
                        t.tr_args(
                            "registration-slot-current",
                            &[("n", n.into()), ("name", r.name.as_str().into())],
                        ),
                        Look::Lit,
                    ),
                    Some(r) => (
                        format!("{n} {}", short(&r.name)),
                        t.tr_args(
                            "registration-slot",
                            &[("n", n.into()), ("name", r.name.as_str().into())],
                        ),
                        Look::Plain,
                    ),
                    None => (
                        n.to_string(),
                        t.tr_args("registration-slot-empty", &[("n", n.into())]),
                        Look::Plain,
                    ),
                };
                // An empty slot only matters when storing.
                let usable = reg.is_some() || snap.memory;
                if button(ui, &text, &label, usable, look, SLOT).clicked() {
                    if snap.memory {
                        self.ask_name(i, f);
                    } else {
                        f.send(Command::Control(ControlAction::Registration(i as u8)));
                    }
                }
            }
            ui.add_space(12.0);
            let memory = t.tr("action-store-mode");
            let look = if snap.memory { Look::On } else { Look::Plain };
            if button(
                ui,
                &t.tr("registration-store-mode"),
                &memory,
                true,
                look,
                vec2(70.0, 30.0),
            )
            .clicked()
            {
                f.send(Command::Control(ControlAction::StoreMode));
            }
            // A switch: lit while any group is frozen; a click opens the
            // groups.
            let freeze_name = t.tr("registration-freeze");
            let frozen = !snap.config.registration.freeze.is_empty();
            let look = if frozen { Look::On } else { Look::Plain };
            let r = button(
                ui,
                &freeze_name.to_uppercase(),
                &freeze_name,
                true,
                look,
                vec2(70.0, 30.0),
            );
            egui::Popup::menu(&r)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    let freeze = &snap.config.registration.freeze;
                    for g in FreezeGroup::ALL {
                        let mut on = freeze.contains(&g);
                        if ui.checkbox(&mut on, t.tr(freeze_key(g))).changed() {
                            edit_config(f, |c| {
                                let list = &mut c.registration.freeze;
                                list.retain(|x| *x != g);
                                if on {
                                    list.push(g);
                                }
                            });
                        }
                    }
                });
        });
        self.name_window(ui.ctx(), f);
    }

    fn name_window(&mut self, ctx: &egui::Context, f: &Frame<'_>) {
        let Some((slot, name)) = &mut self.naming else {
            return;
        };
        let t = f.t;
        let mut done: Option<bool> = None;
        let modal = egui::Modal::new(egui::Id::unique("registration-name")).show(ctx, |ui| {
            ui.set_width(320.0);
            let label = ui.label(t.tr("registration-name"));
            let r = ui
                .add(egui::TextEdit::singleline(name).desired_width(300.0))
                .labelled_by(label.id);
            if std::mem::take(&mut self.focus_name) {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                if ui.button(t.tr("registration-store")).clicked() || enter {
                    done = Some(true);
                }
                if ui.button(t.tr("registration-cancel")).clicked() {
                    done = Some(false);
                }
            });
        });
        if modal.should_close() && done.is_none() {
            done = Some(false);
        }
        match done {
            Some(true) => {
                let name = name.trim().to_owned();
                f.send(Command::StoreRegistration { slot: *slot, name });
                self.naming = None;
            }
            Some(false) => self.cancel(f),
            None => {}
        }
    }
}

/// A slot name cut to fit its button.
fn short(name: &str) -> String {
    const MAX: usize = 9;
    if name.chars().count() <= MAX {
        name.to_owned()
    } else {
        let mut s: String = name.chars().take(MAX - 1).collect();
        s.push('…');
        s
    }
}
