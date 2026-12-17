//! The setlist line and the setlist editor (Phase 2 design §2.3).

use egui::{RichText, Ui};
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;
use fk_model::setlist::{Setlist, SetlistEntry};

use super::app::Frame;
use super::widgets::{Look, button, caption};
use super::{fonts, theme};

const SMALL: egui::Vec2 = egui::Vec2::new(26.0, 26.0);

/// What an entry plays: its note, else its registration's name or its
/// song's file name; `None` when its bank or slot is gone.
pub(crate) fn entry_text(f: &Frame<'_>, e: &SetlistEntry) -> Option<String> {
    if let Some(song) = &e.song {
        return Some(if e.note.trim().is_empty() {
            song_name(song)
        } else {
            e.note.clone()
        });
    }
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

/// A song file's name without its folder and extension.
fn song_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .map_or_else(|| path.to_owned(), |s| s.to_string_lossy().into_owned())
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
    /// The entry whose stage text is open for editing.
    text_for: Option<usize>,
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
            let open = t.tr("setlist-open");
            if super::widgets::action(ui, &open, &open, true, egui::Vec2::ZERO).clicked() {
                self.open = true;
            }
        });
    }

    /// The typed name and notes not sent yet, as edits of the setlist
    /// they were typed into.
    fn pending(&self, f: &Frame<'_>) -> Vec<Command> {
        let Some(draft) = self.draft.as_ref() else {
            return Vec::new();
        };
        let Some(saved) = f.snap.setlists.iter().find(|l| l.file == draft.file) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let name = draft.name.trim();
        if !name.is_empty() && name != saved.name {
            out.push(Command::RenameSetlist {
                file: draft.file.clone(),
                name: name.to_owned(),
            });
        }
        for (index, (d, s)) in draft.entries.iter().zip(&saved.entries).enumerate() {
            if d.note != s.note {
                out.push(Command::SetSetlistNote {
                    file: draft.file.clone(),
                    index,
                    note: d.note.clone(),
                });
            }
            if d.text != s.text {
                out.push(Command::SetSetlistText {
                    file: draft.file.clone(),
                    index,
                    text: d.text.clone(),
                });
            }
        }
        out
    }

    /// Closes the editor, sending what was typed.
    pub fn close(&mut self, f: &Frame<'_>) {
        for c in self.pending(f) {
            f.send(c);
        }
        self.text_for = None;
        self.open = false;
        self.draft = None;
        self.typing = false;
    }

    /// The editor window, while open.
    pub fn window(&mut self, ctx: &egui::Context, f: &Frame<'_>) {
        if !self.open {
            return;
        }
        // Follow the snapshot unless a field is being typed in; a draft
        // keeps its file, so what is typed goes to the setlist it was
        // typed into even if another is chosen meanwhile.
        if !self.typing || self.draft.is_none() {
            self.draft = active(f).cloned();
        }
        let t = f.t;
        let mut open = true;
        // Typed text first, then the buttons pressed in the same frame.
        let mut commit = false;
        let mut actions: Vec<Command> = Vec::new();
        let mut typing = false;
        let mut text_for = self.text_for;
        egui::Window::new(t.tr("setlists-title"))
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let shown = active(f).map_or_else(|| t.tr("setlist-none"), |l| l.name.clone());
                    egui::ComboBox::from_id_salt("setlist-choice")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for (i, l) in f.snap.setlists.iter().enumerate() {
                                if ui.selectable_label(i == f.snap.setlist, &l.name).clicked() {
                                    actions.push(Command::SelectSetlist(i));
                                }
                            }
                        });
                    if ui.button(t.tr("setlist-new")).clicked() {
                        actions.push(Command::AddSetlist);
                    }
                });
                let Some(draft) = self.draft.as_mut() else {
                    return;
                };
                let file = draft.file.clone();
                ui.horizontal(|ui| {
                    let label = ui.label(t.tr("setlist-name"));
                    let r = ui
                        .text_edit_singleline(&mut draft.name)
                        .labelled_by(label.id);
                    typing |= r.has_focus();
                    commit |= r.lost_focus();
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
                                Some(_) if e.song.is_some() => RichText::new(
                                    t.tr_args(
                                        "setlist-entry-song",
                                        &[
                                            ("n", number.into()),
                                            (
                                                "name",
                                                song_name(e.song.as_deref().unwrap_or_default())
                                                    .as_str()
                                                    .into(),
                                            ),
                                        ],
                                    ),
                                ),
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
                            commit |= r.lost_focus();
                            let text = t.tr_args("setlist-text-open", &[("n", number.into())]);
                            let look = if text_for == Some(i) {
                                Look::On
                            } else {
                                Look::Plain
                            };
                            if button(
                                ui,
                                egui_phosphor::regular::TEXT_AA,
                                &text,
                                true,
                                look,
                                SMALL,
                            )
                            .clicked()
                            {
                                text_for = if text_for == Some(i) { None } else { Some(i) };
                                // The field closing or moving sends what was
                                // typed in it.
                                commit = true;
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
                                actions.push(Command::MoveSetlistEntry {
                                    file: file.clone(),
                                    from: i,
                                    to: i - 1,
                                });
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
                                actions.push(Command::MoveSetlistEntry {
                                    file: file.clone(),
                                    from: i,
                                    to: i + 1,
                                });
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
                                actions.push(Command::RemoveSetlistEntry {
                                    file: file.clone(),
                                    index: i,
                                });
                            }
                            ui.end_row();
                        }
                    });
                if let Some(i) = text_for
                    && let Some(e) = draft.entries.get_mut(i)
                {
                    let number = i + 1;
                    let name = t.tr_args("setlist-text", &[("n", number.into())]);
                    let r = ui.add(
                        egui::TextEdit::multiline(&mut e.text)
                            .id_salt(("setlist-text", file.as_str(), i))
                            .hint_text(t.tr("setlist-text-hint"))
                            .desired_rows(6)
                            .desired_width(f32::INFINITY),
                    );
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, &name));
                    typing |= r.has_focus();
                    commit |= r.lost_focus();
                }
                ui.separator();
                let add = t.tr("setlist-add-current");
                let recalled = f.snap.recalled.clone();
                if ui
                    .add_enabled(recalled.is_some(), egui::Button::new(&add))
                    .clicked()
                    && let Some((bank, slot)) = recalled
                {
                    actions.push(Command::AddSetlistEntry {
                        file: file.clone(),
                        entry: SetlistEntry {
                            bank,
                            slot,
                            ..SetlistEntry::default()
                        },
                    });
                }
                let add_song = t.tr("setlist-add-song");
                let song = f.snap.song.as_ref().map(|s| s.path.clone());
                if ui
                    .add_enabled(song.is_some(), egui::Button::new(&add_song))
                    .clicked()
                    && let Some(path) = song
                {
                    actions.push(Command::AddSetlistEntry {
                        file: file.clone(),
                        entry: SetlistEntry {
                            song: Some(path.to_string_lossy().into_owned()),
                            ..SetlistEntry::default()
                        },
                    });
                }
            });
        self.text_for = text_for;
        if !open {
            self.text_for = None;
            self.close(f);
            for c in actions {
                f.send(c);
            }
            return;
        }
        if commit || !actions.is_empty() {
            for c in self.pending(f) {
                f.send(c);
            }
        }
        if !actions.is_empty() {
            for c in actions {
                f.send(c);
            }
            self.draft = None;
            self.text_for = None;
            typing = false;
        }
        self.typing = typing;
    }
}
