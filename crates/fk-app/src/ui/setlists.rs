//! The setlist line and the setlist editor (Phase 2 design §2.3).

use egui::{RichText, Ui};
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;
use fk_model::setlist::{Setlist, SetlistEntry};

use super::app::Frame;
use super::widgets::{Look, button, caption};
use super::{fonts, theme};

const SMALL: egui::Vec2 = egui::Vec2::new(26.0, 26.0);

/// What an entry plays: its note, else its registration's name; `None`
/// when its bank or slot is gone.
pub(crate) fn entry_text(f: &Frame<'_>, e: &SetlistEntry) -> Option<String> {
    let bank = f.snap.banks.iter().find(|b| b.name == e.bank)?;
    let slots = f.snap.config.registration.slots_per_bank as usize;
    let reg = bank
        .slots
        .get(usize::from(e.slot))
        .filter(|_| usize::from(e.slot) < slots)?
        .as_ref()?;
    Some(if e.note.trim().is_empty() {
        reg.name.clone()
    } else {
        e.note.clone()
    })
}

/// The setlist in use, if any.
pub(crate) fn active<'a>(f: &'a Frame<'_>) -> Option<&'a Setlist> {
    f.snap.setlists.get(f.snap.setlist)
}

/// The first usable entry after the current one (the first when none).
pub(crate) fn next_entry(f: &Frame<'_>) -> Option<(usize, String)> {
    let list = active(f)?;
    let from = f.snap.setlist_entry.map_or(0, |e| e + 1);
    list.entries
        .iter()
        .enumerate()
        .skip(from)
        .find_map(|(i, e)| entry_text(f, e).map(|t| (i, t)))
}

/// The setlist window's state.
#[derive(Default)]
pub struct SetlistPanel {
    pub open: bool,
    /// The setlist as being edited; follows the snapshot while no field
    /// is being typed in.
    draft: Option<Setlist>,
    typing: bool,
}

impl SetlistPanel {
    /// The line under the registration bar: the setlist, ◀ song ▶, and the
    /// editor button.
    pub fn line(&mut self, ui: &mut Ui, f: &Frame<'_>) {
        let t = f.t;
        ui.horizontal(|ui| {
            caption(ui, t.tr("setlist-group"));
            match active(f) {
                Some(list) => {
                    ui.label(list.name.clone());
                    let prev = t.tr("action-setlist-previous");
                    if button(
                        ui,
                        egui_phosphor::regular::CARET_LEFT,
                        &prev,
                        true,
                        Look::Plain,
                        SMALL,
                    )
                    .clicked()
                    {
                        f.send(Command::Control(ControlAction::SetlistPrevious));
                    }
                    let song = f
                        .snap
                        .setlist_entry
                        .and_then(|n| list.entries.get(n).map(|e| (n, e)))
                        .and_then(|(n, e)| entry_text(f, e).map(|s| format!("{}. {s}", n + 1)))
                        .unwrap_or_else(|| "–".to_owned());
                    ui.label(RichText::new(song).font(fonts::semibold(13.0)));
                    let next = t.tr("action-setlist-next");
                    if button(
                        ui,
                        egui_phosphor::regular::CARET_RIGHT,
                        &next,
                        true,
                        Look::Plain,
                        SMALL,
                    )
                    .clicked()
                    {
                        f.send(Command::Control(ControlAction::SetlistNext));
                    }
                }
                None => {
                    ui.label(t.tr("setlist-none"));
                }
            }
            if ui.button(t.tr("setlist-open")).clicked() {
                self.open = true;
            }
        });
    }

    /// The editor window, while open.
    pub fn window(&mut self, ctx: &egui::Context, f: &Frame<'_>) {
        if !self.open {
            return;
        }
        if !self.typing || self.draft.is_none() {
            self.draft = active(f).cloned();
        }
        let t = f.t;
        let mut open = true;
        let mut send: Option<Setlist> = None;
        let mut typing = false;
        egui::Window::new(t.tr("setlists-title"))
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let shown = active(f).map_or_else(|| t.tr("setlist-none"), |l| l.name.clone());
                    egui::ComboBox::from_id_salt("setlist-choice")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for (i, l) in f.snap.setlists.iter().enumerate() {
                                if ui.selectable_label(i == f.snap.setlist, &l.name).clicked() {
                                    f.send(Command::SelectSetlist(i));
                                }
                            }
                        });
                    if ui.button(t.tr("setlist-new")).clicked() {
                        f.send(Command::AddSetlist);
                    }
                });
                let Some(draft) = self.draft.as_mut() else {
                    return;
                };
                let Some(saved) = active(f) else {
                    return;
                };
                ui.horizontal(|ui| {
                    let label = ui.label(t.tr("setlist-name"));
                    let r = ui
                        .text_edit_singleline(&mut draft.name)
                        .labelled_by(label.id);
                    typing |= r.has_focus();
                    if r.lost_focus()
                        && draft.name.trim() != saved.name
                        && !draft.name.trim().is_empty()
                    {
                        let mut s = saved.clone();
                        s.name = draft.name.trim().to_owned();
                        send = Some(s);
                    }
                });
                ui.separator();
                let n = draft.entries.len();
                egui::Grid::new("setlist-entries")
                    .striped(true)
                    .show(ui, |ui| {
                        for i in 0..n {
                            let Some(e) = draft.entries.get_mut(i) else {
                                continue;
                            };
                            let number = i + 1;
                            let text = match entry_text(f, e) {
                                Some(_) => {
                                    let reg = f
                                        .snap
                                        .banks
                                        .iter()
                                        .find(|b| b.name == e.bank)
                                        .and_then(|b| b.slots.get(usize::from(e.slot)))
                                        .and_then(Option::as_ref)
                                        .map_or_else(String::new, |r| r.name.clone());
                                    RichText::new(t.tr_args(
                                        "setlist-entry",
                                        &[
                                            ("n", number.into()),
                                            ("bank", e.bank.as_str().into()),
                                            ("slot", (usize::from(e.slot) + 1).into()),
                                            ("name", reg.as_str().into()),
                                        ],
                                    ))
                                }
                                None => RichText::new(t.tr_args(
                                    "setlist-entry-missing",
                                    &[
                                        ("n", number.into()),
                                        ("bank", e.bank.as_str().into()),
                                        ("slot", (usize::from(e.slot) + 1).into()),
                                    ],
                                ))
                                .color(theme::NEUTRAL_500),
                            };
                            ui.label(text);
                            let note_name = t.tr_args("setlist-note", &[("n", number.into())]);
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut e.note)
                                    .hint_text(t.tr("setlist-note-hint"))
                                    .desired_width(160.0),
                            );
                            r.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::TextInput, true, &note_name)
                            });
                            typing |= r.has_focus();
                            if r.lost_focus()
                                && saved.entries.get(i).is_some_and(|s| s.note != e.note)
                            {
                                let mut s = saved.clone();
                                if let Some(x) = s.entries.get_mut(i) {
                                    x.note.clone_from(&e.note);
                                }
                                send = Some(s);
                            }
                            let up = t.tr_args("setlist-move-up", &[("n", number.into())]);
                            if button(
                                ui,
                                egui_phosphor::regular::ARROW_UP,
                                &up,
                                i > 0,
                                Look::Plain,
                                SMALL,
                            )
                            .clicked()
                            {
                                let mut s = saved.clone();
                                s.entries.swap(i - 1, i);
                                send = Some(s);
                            }
                            let down = t.tr_args("setlist-move-down", &[("n", number.into())]);
                            if button(
                                ui,
                                egui_phosphor::regular::ARROW_DOWN,
                                &down,
                                i + 1 < n,
                                Look::Plain,
                                SMALL,
                            )
                            .clicked()
                            {
                                let mut s = saved.clone();
                                s.entries.swap(i, i + 1);
                                send = Some(s);
                            }
                            let remove = t.tr_args("setlist-remove", &[("n", number.into())]);
                            if button(
                                ui,
                                egui_phosphor::regular::X,
                                &remove,
                                true,
                                Look::Plain,
                                SMALL,
                            )
                            .clicked()
                            {
                                let mut s = saved.clone();
                                if i < s.entries.len() {
                                    s.entries.remove(i);
                                }
                                send = Some(s);
                            }
                            ui.end_row();
                        }
                    });
                ui.separator();
                let add = t.tr("setlist-add-current");
                let recalled = f.snap.recalled.clone();
                if ui
                    .add_enabled(recalled.is_some(), egui::Button::new(&add))
                    .clicked()
                    && let Some((bank, slot)) = recalled
                {
                    let mut s = saved.clone();
                    s.entries.push(SetlistEntry {
                        bank,
                        slot,
                        note: String::new(),
                    });
                    send = Some(s);
                }
            });
        self.typing = typing;
        if let Some(s) = send {
            f.send(Command::EditSetlist(s));
            self.draft = None;
        }
        if !open {
            self.open = false;
            self.draft = None;
            self.typing = false;
        }
    }
}
