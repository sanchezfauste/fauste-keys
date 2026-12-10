//! The library browser (Phase 2 design §2.1, Phase 3 §3.3): search the
//! indexed styles and MIDI songs by name, folder or title, filter by kind,
//! folder or favourites, preview a style, and load either. Every search goes to the library thread; the window
//! only reads what it published.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Key, Modifiers, RichText, ScrollArea};
use fk_engine::conductor::Command;
use fk_library::{FileKind, LibraryRequest, Query, StyleHit};

use super::app::Frame;
use super::{fonts, format, theme};
use crate::i18n::Arg;
use crate::session::ServiceRequest;

/// The browser's state, kept between frames.
#[derive(Default)]
pub(crate) struct LibraryBrowser {
    pub open: bool,
    text: String,
    /// One first-level folder, or all.
    folder: Option<String>,
    favourites_only: bool,
    /// Styles, songs, or both (`None`).
    kind: Option<FileKind>,
    selected: Option<usize>,
    /// The last search number sent (never reused, so a late answer to an
    /// older search is recognised).
    seq: u64,
    /// What the last search sent asked, and the library state it was sent
    /// in: a change of either sends a new search.
    asked: Option<Asked>,
    /// The rows shown: the answer to the last search, or the one before
    /// until it arrives.
    shown: Option<Arc<[StyleHit]>>,
    /// The style a preview was asked for.
    preview: Option<PathBuf>,
    focus_search: bool,
    scroll_to_selected: bool,
    /// The snapshot's `open_library` count last seen.
    seen_open: Option<u64>,
    /// The snapshot's `open_songs` count last seen.
    seen_open_songs: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Asked {
    text: String,
    folder: Option<String>,
    favourites: Option<Arc<Vec<String>>>,
    kind: Option<FileKind>,
    count: usize,
    scanning: bool,
}

impl LibraryBrowser {
    /// Opens the window on one kind of file (or both).
    pub(crate) fn open_on(&mut self, kind: Option<FileKind>) {
        self.kind = kind;
        self.open_now();
    }

    pub(crate) fn open_now(&mut self) {
        self.open = true;
        self.focus_search = true;
        self.selected = None;
        self.asked = None;
    }

    /// Closes the window, stopping a preview.
    pub(crate) fn close(&mut self, f: &Frame<'_>) {
        self.open = false;
        if self.preview.take().is_some() {
            f.send(Command::Preview(None));
        }
    }

    /// Opens the window when the `OpenLibrary` action ran since the last
    /// frame (not for the count the app started with).
    pub(crate) fn follow_action(&mut self, f: &Frame<'_>) {
        let now = f.snap.open_library;
        if self.seen_open.is_some_and(|seen| now > seen) {
            self.open_on(Some(FileKind::Style));
        }
        self.seen_open = Some(now);
        let songs = f.snap.open_songs;
        if self.seen_open_songs.is_some_and(|seen| songs > seen) {
            self.open_on(Some(FileKind::Song));
        }
        self.seen_open_songs = Some(songs);
    }

    fn rows(&self) -> &[StyleHit] {
        self.shown.as_deref().unwrap_or(&[])
    }

    fn selected_hit(&self) -> Option<&StyleHit> {
        self.selected.and_then(|i| self.rows().get(i))
    }

    /// Sends a search when what is asked or the library changed.
    fn search(&mut self, f: &Frame<'_>, count: usize, scanning: bool) {
        let favourites = self.favourites_only.then(|| f.c.favourites());
        let asked = Asked {
            text: self.text.clone(),
            folder: self.folder.clone(),
            favourites: favourites.clone(),
            kind: self.kind,
            count,
            scanning,
        };
        if self.asked.as_ref() == Some(&asked) {
            return;
        }
        // A new question starts with no selection.
        if self.asked.as_ref().is_some_and(|a| {
            (&a.text, &a.folder, &a.favourites, a.kind)
                != (&asked.text, &asked.folder, &asked.favourites, asked.kind)
        }) {
            self.selected = None;
        }
        self.seq += 1;
        let query = Query {
            text: self.text.clone(),
            folder: self.folder.clone(),
            favourites: favourites.map(|l| Vec::clone(&l)),
            kind: self.kind,
            limit: usize::try_from(f.snap.config.library.max_results).unwrap_or(usize::MAX),
        };
        if !f.c.library(LibraryRequest::Search {
            seq: self.seq,
            query,
        }) {
            tracing::warn!("the library refused a search");
        }
        self.asked = Some(asked);
    }

    /// Loads the row: a MIDI song, or a style (at the song's tempo when
    /// a song with a tempo matched).
    fn load(&mut self, f: &Frame<'_>, hit: &StyleHit) {
        if hit.kind == FileKind::Song {
            f.send(Command::OpenSong(hit.path.clone()));
            if self.preview.take().is_some() {
                f.send(Command::Preview(None));
            }
            self.open = false;
            return;
        }
        let tempo = hit.song.as_ref().and_then(|s| s.tempo_bpm);
        match tempo {
            Some(bpm) if bpm.is_finite() && bpm > 0.0 => f.send(Command::OpenStyleAt {
                path: hit.path.clone(),
                tempo: (bpm * 100.0).round() as u32,
            }),
            _ => f.send(Command::OpenStyle(hit.path.clone())),
        }
        // Loading ends a preview in the conductor.
        self.preview = None;
        self.open = false;
    }

    fn toggle_preview(&mut self, f: &Frame<'_>, path: PathBuf) {
        if self.preview.as_ref() == Some(&path) {
            self.preview = None;
            f.send(Command::Preview(None));
        } else {
            self.preview = Some(path.clone());
            f.send(Command::Preview(Some(path)));
        }
    }

    /// Draws the browser while it is open.
    pub(crate) fn show(&mut self, ctx: &egui::Context, f: &Frame<'_>) {
        if !self.open {
            return;
        }
        let view = f.c.library_view();
        let fresh = self
            .shown
            .as_ref()
            .is_none_or(|s| !Arc::ptr_eq(s, &view.results));
        if self.seq > 0 && view.results_seq == self.seq && fresh {
            // The selection follows its style when the rows move (a scan
            // answers the search again).
            let keep = self.selected_hit().map(|h| h.path.clone());
            self.shown = Some(Arc::clone(&view.results));
            self.selected = keep.and_then(|p| self.rows().iter().position(|h| h.path == p));
        }
        let no_folders = f.snap.config.library.folders.is_empty();
        if !no_folders {
            self.search(f, view.count, view.scanning.is_some());
        }
        let len = self.rows().len();
        if self.selected.is_some_and(|i| i >= len) {
            self.selected = len.checked_sub(1);
        }
        let search_id = egui::Id::unique("library-search");
        self.keys(ctx, f, search_id, len);
        if !self.open {
            return;
        }

        let t = f.t;
        let mut loaded: Option<usize> = None;
        let mut star: Option<String> = None;
        let modal = egui::Modal::new(egui::Id::unique("library")).show(ctx, |ui| {
            ui.set_width(760.0);
            ui.label(
                RichText::new(t.tr("library-title"))
                    .font(fonts::semibold(15.0))
                    .color(theme::TEXT),
            );
            ui.horizontal(|ui| {
                let label = ui.label(t.tr(match self.kind {
                    Some(FileKind::Style) => "library-search",
                    Some(FileKind::Song) => "library-search-songs",
                    None => "library-search-all",
                }));
                let r = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.text)
                            .id(search_id)
                            .desired_width(280.0),
                    )
                    .labelled_by(label.id);
                if std::mem::take(&mut self.focus_search) {
                    r.request_focus();
                }
                ui.selectable_value(
                    &mut self.kind,
                    Some(FileKind::Style),
                    t.tr("library-kind-styles"),
                );
                ui.selectable_value(
                    &mut self.kind,
                    Some(FileKind::Song),
                    t.tr("library-kind-songs"),
                );
                ui.selectable_value(&mut self.kind, None, t.tr("library-kind-all"));
                ui.separator();
                ui.selectable_value(&mut self.favourites_only, false, t.tr("library-all"));
                ui.selectable_value(&mut self.favourites_only, true, t.tr("library-favourites"));
                let all = t.tr("library-all-folders");
                let shown = self.folder.clone().unwrap_or_else(|| all.clone());
                egui::ComboBox::from_id_salt("library-folder")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.folder, None, &all);
                        for folder in view.folders.iter().filter(|d| !d.is_empty()) {
                            ui.selectable_value(&mut self.folder, Some(folder.clone()), folder);
                        }
                    });
                if ui.button(t.tr("library-open-file")).clicked() {
                    f.request(if self.kind == Some(FileKind::Song) {
                        ServiceRequest::OpenSong
                    } else {
                        ServiceRequest::OpenStyle
                    });
                    self.close(f);
                }
            });
            ui.separator();
            if no_folders {
                ui.label(t.tr("library-no-folders"));
                if ui.button(t.tr("library-add-folder")).clicked() {
                    f.request(ServiceRequest::AddLibraryFolder);
                }
            } else if self.rows().is_empty() && view.scanning.is_none() {
                ui.label(t.tr("library-no-match"));
            } else {
                let (picked, starred) = self.table(ui, f);
                loaded = picked;
                star = starred;
            }
            ui.separator();
            status(ui, f, &view);
        });
        if let Some(p) = star {
            f.request(ServiceRequest::ToggleFavourite(p));
        }
        if let Some(hit) = loaded.and_then(|i| self.rows().get(i).cloned()) {
            self.load(f, &hit);
        } else if modal.should_close() {
            self.close(f);
        }
    }

    /// The browser's keys, taken before the search field sees them.
    fn keys(&mut self, ctx: &egui::Context, f: &Frame<'_>, search_id: egui::Id, len: usize) {
        let typing = ctx.memory(|m| m.has_focus(search_id));
        let (down, up, enter, escape, fav) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.consume_key(Modifiers::CTRL, Key::D) || i.consume_key(Modifiers::COMMAND, Key::D),
            )
        });
        // Space types in the search field; elsewhere it previews.
        let space = !typing && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space));
        if escape {
            self.close(f);
            return;
        }
        if (down || up) && len > 0 {
            let last = len - 1;
            self.selected = Some(match (self.selected, down) {
                (None, _) => 0,
                (Some(i), true) => (i + 1).min(last),
                (Some(i), false) => i.saturating_sub(1),
            });
            self.scroll_to_selected = true;
            // The list takes the keys: Space previews from here on.
            ctx.memory_mut(|m| m.surrender_focus(search_id));
        }
        let Some(hit) = self.selected_hit().cloned() else {
            return;
        };
        if enter {
            self.load(f, &hit);
        } else if space && hit.kind == FileKind::Style {
            self.toggle_preview(f, hit.path);
        } else if fav {
            f.request(ServiceRequest::ToggleFavourite(
                hit.path.to_string_lossy().into_owned(),
            ));
        }
    }

    /// The results; the row double-clicked, and the path whose star was
    /// clicked.
    fn table(&mut self, ui: &mut egui::Ui, f: &Frame<'_>) -> (Option<usize>, Option<String>) {
        let t = f.t;
        let favourites = f.c.favourites();
        let playing = f.snap.preview.as_ref();
        let rows = self.shown.clone().unwrap_or_else(|| Arc::from([]));
        let mut loaded = None;
        let mut star = None;
        let scroll = std::mem::take(&mut self.scroll_to_selected);
        ScrollArea::vertical()
            .max_height(420.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("library-rows")
                    .striped(true)
                    .num_columns(6)
                    .show(ui, |ui| {
                        ui.label("");
                        for key in [
                            "library-col-name",
                            "library-col-folder",
                            "library-col-tempo",
                            "library-col-meter",
                            "library-col-song",
                        ] {
                            ui.label(RichText::new(t.tr(key)).font(fonts::semibold(12.0)));
                        }
                        ui.end_row();
                        for (i, hit) in rows.iter().enumerate() {
                            let path = hit.path.to_string_lossy().into_owned();
                            let fav = favourites.contains(&path);
                            let mark = if fav {
                                egui_phosphor::fill::STAR
                            } else {
                                egui_phosphor::regular::STAR
                            };
                            let name = t.tr_args(
                                "library-toggle-favourite",
                                &[("name", Arg::from(hit.name.as_str()))],
                            );
                            ui.horizontal(|ui| {
                                let r = ui.add(egui::Button::new(mark).frame(false));
                                r.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::Role::Button, true, &name)
                                });
                                if r.on_hover_text(&name).clicked() {
                                    star = Some(path.clone());
                                }
                                if playing == Some(&hit.path) {
                                    ui.label(egui_phosphor::fill::PLAY);
                                }
                            });
                            let mut text = RichText::new(match hit.kind {
                                FileKind::Song => {
                                    format!("{} {}", egui_phosphor::regular::MUSIC_NOTES, hit.name)
                                }
                                FileKind::Style => hit.name.clone(),
                            });
                            if !hit.ok {
                                text = text.color(theme::NEUTRAL_500);
                            }
                            let mut r = ui.selectable_label(self.selected == Some(i), text);
                            if let Some(e) = &hit.error {
                                r = r.on_hover_text(e);
                            }
                            if scroll && self.selected == Some(i) {
                                r.scroll_to_me(None);
                            }
                            if r.double_clicked() {
                                loaded = Some(i);
                            } else if r.clicked() {
                                self.selected = Some(i);
                            }
                            ui.label(&hit.folder);
                            ui.label(
                                hit.tempo_bpm
                                    .map(|b| format::tempo((b * 100.0).round() as u32))
                                    .unwrap_or_default(),
                            );
                            ui.label(
                                hit.time_signature
                                    .map(|(n, d)| format!("{n}/{d}"))
                                    .unwrap_or_default(),
                            );
                            ui.label(match hit.kind {
                                FileKind::Song => song_column(t, hit),
                                FileKind::Style => hit
                                    .song
                                    .as_ref()
                                    .map(|s| {
                                        if s.genre.is_empty() {
                                            s.title.clone()
                                        } else {
                                            format!("{} ({})", s.title, s.genre)
                                        }
                                    })
                                    .unwrap_or_default(),
                            });
                            ui.end_row();
                        }
                    });
            });
        (loaded, star)
    }
}

/// A song's last column: its title, length and a lyrics mark.
fn song_column(t: &crate::i18n::I18n, hit: &StyleHit) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(title) = &hit.title {
        parts.push(title.clone());
    }
    if let Some(bars) = hit.bars {
        parts.push(t.tr_args("library-bars", &[("bars", Arg::from(bars))]));
    }
    if hit.lyrics {
        parts.push(t.tr("library-lyrics"));
    }
    parts.join(" · ")
}

/// "N styles", indexing progress, and the files that could not be read.
pub(crate) fn status(ui: &mut egui::Ui, f: &Frame<'_>, view: &fk_library::LibraryView) {
    let t = f.t;
    ui.horizontal(|ui| {
        ui.weak(t.tr_args("library-count", &[("count", Arg::from(view.count))]));
        if let Some(p) = view.scanning {
            ui.weak(t.tr_args(
                "library-indexing",
                &[("done", Arg::from(p.done)), ("total", Arg::from(p.total))],
            ));
        }
        if view.failed > 0 {
            ui.weak(t.tr_args("library-failed", &[("count", Arg::from(view.failed))]));
        }
    });
}
