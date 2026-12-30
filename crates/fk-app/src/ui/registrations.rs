//! The registration bar (Phase 2 design §2.2): the selected bank, its
//! slots, store mode and the freeze set.

use egui::{Ui, vec2};
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;
use fk_model::registration::FreezeGroup;

use super::app::Frame;
use super::widgets::{Look, action, button, caption, edit_config, two_line_key};

/// The bar's own state: the name being typed for a store.
#[derive(Default)]
pub struct RegistrationBar {
    /// The slot being stored and the name typed so far.
    naming: Option<(usize, String)>,
    /// The chord loop goes in with it (R80).
    /// As the tick was set; `None` until it is touched.
    chord_loop: Option<bool>,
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
        self.chord_loop = None;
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

    /// The registration block of the performance wing over `width`: the
    /// bank's name, its slots in two rows (number over short name, the
    /// slot last recalled lit), the bank arrows, a new bank, Store and
    /// Freeze.
    pub fn wing(&mut self, ui: &mut Ui, f: &Frame<'_>, width: f32, key_h: f32) {
        let t = f.t;
        let snap = &f.snap;
        let bank = snap.banks.get(snap.bank);
        let gap = super::sections::KEY_GAP;
        ui.horizontal(|ui| {
            ui.set_width(width);
            caption(ui, t.tr("registration-group"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let name = bank.map_or_else(String::new, |b| b.name.clone());
                let text = t.tr_args("registration-bank", &[("name", name.as_str().into())]);
                let font = super::fonts::medium(11.0);
                let shown = super::display::fit(ui, &text, &font, width * 0.6);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(shown)
                            .font(font)
                            .color(super::theme::NEUTRAL_400),
                    )
                    .selectable(false),
                )
                .on_hover_text(text);
            });
        });
        // The slot last recalled, when it is in the bank shown.
        let current = snap
            .recalled
            .as_ref()
            .filter(|(name, _)| bank.is_some_and(|b| &b.name == name))
            .map(|(_, slot)| usize::from(*slot));
        let slots = snap.config.registration.slots_per_bank as usize;
        let per_row = slots.div_ceil(2).max(4);
        let slot = vec2(super::sections::share(width, per_row), key_h);
        for row in 0..slots.div_ceil(per_row) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for i in row * per_row..((row + 1) * per_row).min(slots) {
                    let reg = bank.and_then(|b| b.slots.get(i)).and_then(Option::as_ref);
                    let n = i + 1;
                    let (sub, label, look) = match reg {
                        Some(r) if current == Some(i) => (
                            r.name.clone(),
                            t.tr_args(
                                "registration-slot-current",
                                &[("n", n.into()), ("name", r.name.as_str().into())],
                            ),
                            Look::Lit,
                        ),
                        Some(r) => (
                            r.name.clone(),
                            t.tr_args(
                                "registration-slot",
                                &[("n", n.into()), ("name", r.name.as_str().into())],
                            ),
                            Look::Plain,
                        ),
                        None => (
                            String::new(),
                            t.tr_args("registration-slot-empty", &[("n", n.into())]),
                            Look::Plain,
                        ),
                    };
                    // An empty slot only matters when storing.
                    let usable = reg.is_some() || snap.memory;
                    if two_line_key(ui, &n.to_string(), &sub, &label, usable, look, slot).clicked()
                    {
                        if snap.memory {
                            self.ask_name(i, f);
                        } else {
                            f.send(Command::Control(ControlAction::Registration(i as u8)));
                        }
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let arrow = vec2(32.0, key_h);
            let prev = t.tr("action-previous-bank");
            if action(ui, egui_phosphor::regular::CARET_LEFT, &prev, true, arrow).clicked() {
                f.send(Command::Control(ControlAction::PreviousBank));
            }
            let next = t.tr("action-next-bank");
            if action(ui, egui_phosphor::regular::CARET_RIGHT, &next, true, arrow).clicked() {
                f.send(Command::Control(ControlAction::NextBank));
            }
            let add = t.tr("registration-add-bank");
            if action(ui, egui_phosphor::regular::PLUS, &add, true, arrow).clicked() {
                f.send(Command::AddBank);
            }
            let rest = vec2((width - 3.0 * arrow.x - 4.0 * gap) / 2.0, key_h);
            let memory = t.tr("action-store-mode");
            let look = if snap.memory { Look::On } else { Look::Plain };
            if button(
                ui,
                &t.tr("registration-store-mode").to_uppercase(),
                &memory,
                true,
                look,
                rest,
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
                rest,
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
        // What is stored there now: over the same loop, it stays (R80).
        let bank = f.snap.banks.get(f.snap.bank);
        let there = bank.and_then(|b| b.slots.get(*slot)?.as_ref());
        let info = f.snap.chord_loop.as_ref();
        let mut keeps = info.is_some_and(|l| {
            self.chord_loop
                .unwrap_or_else(|| l.stores(f.loop_view().looping, there))
        });
        let modal = egui::Modal::new(egui::Id::unique("registration-name")).show(ctx, |ui| {
            ui.set_width(320.0);
            let label = ui.label(t.tr("registration-name"));
            let r = ui
                .add(egui::TextEdit::singleline(name).desired_width(300.0))
                .labelled_by(label.id);
            if std::mem::take(&mut self.focus_name) {
                r.request_focus();
            }
            if let Some(l) = info {
                let text = t.tr_args("registration-chord-loop", &[("bars", l.chords.bars.into())]);
                if ui.checkbox(&mut keeps, text).changed() {
                    self.chord_loop = Some(keeps);
                }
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
                f.send(Command::StoreRegistration {
                    slot: *slot,
                    name,
                    chord_loop: keeps,
                });
                self.naming = None;
            }
            Some(false) => self.cancel(f),
            None => {}
        }
    }
}
