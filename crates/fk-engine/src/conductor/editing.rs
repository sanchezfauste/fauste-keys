//! The style editor's commands (Phase 7 design §7.4, R61–R65): the
//! conductor keeps the edited style, plays it, records into it and saves
//! it. The edits are `fk_style::edit`'s.

use std::path::PathBuf;
use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;
use fk_style::Style;
use fk_style::edit::new_style;

use super::{Conductor, stem};
use crate::command::RenderCommand;
use crate::editor::{Editor, EditorEdit, RecordTarget};
use crate::loader::{Job, LoadError};
use crate::snapshot::{Notice, StyleInfo};

impl Conductor {
    fn refresh_editor(&mut self) {
        self.editor_view = self.editor.as_ref().map(|e| Arc::new(e.view()));
        self.changed = true;
    }

    /// Stops whatever plays and gives the render `style`, shown as the
    /// editor's.
    fn play_edited(&mut self, style: Style) {
        let Some(e) = &self.editor else {
            return;
        };
        let info = StyleInfo {
            name: e.name.clone(),
            path: e.path.clone().unwrap_or_default(),
            sections: style.sections.iter().map(|s| s.section).collect(),
            tempo: style.tempo,
            presets: 0,
            time_signature: style.time_signature,
        };
        // No library file is wanted now: one still loading arrives stale.
        self.wanted_style = Some(PathBuf::new());
        self.on_load = None;
        self.style = Some(info);
        self.presets.clear();
        self.style_sounds.clear();
        self.substitutions.clear();
        self.reported.clear();
        let style = Arc::new(style);
        self.loaded_style = Some(Arc::clone(&style));
        self.send(RenderCommand::LoadStyle(style));
        // The editor's volumes are the file's: no override hides them; the
        // style it came from gets its mix back when the editor closes.
        self.apply_mix(false);
    }

    fn open_editor(&mut self, style: Style, name: String) {
        self.end_preview(false);
        self.request(Request::StopNow);
        let restore = match &self.editor {
            Some(e) => e.restore.clone(),
            None => self
                .style
                .as_ref()
                .map(|s| s.path.clone())
                .filter(|p| !p.as_os_str().is_empty()),
        };
        let undo = self.config.editor.undo_steps as usize;
        self.editor = Some(Editor::new(style.clone(), name, restore, undo));
        self.sync_loop_suspension();
        self.play_edited(style);
        self.refresh_editor();
    }

    pub(super) fn editor_new(&mut self, tempo: u32, meter: (u8, u8), sections: &[(Section, u32)]) {
        let tempo = tempo.clamp(
            fk_model::transport::TEMPO_MIN,
            fk_model::transport::TEMPO_MAX,
        );
        let style = new_style(tempo, meter, sections);
        self.open_editor(style, "New style".to_owned());
    }

    pub(super) fn editor_copy(&mut self) {
        let Some(style) = self.loaded_style.as_deref().cloned() else {
            return;
        };
        let name = self
            .style
            .as_ref()
            .map(|s| s.name.clone())
            .unwrap_or_default();
        self.open_editor(style, name);
    }

    pub(super) fn editor_close(&mut self) {
        let Some(e) = self.editor.take() else {
            return;
        };
        if e.recording.is_some() {
            self.send(RenderCommand::SetEditorTap(None));
        }
        self.request(Request::StopNow);
        self.send(RenderCommand::SetChord(None));
        self.sync_loop_suspension();
        self.editor_view = None;
        self.changed = true;
        if let Some(p) = e.restore {
            self.open_style(p);
        }
    }

    pub(super) fn editor_edit(&mut self, edit: EditorEdit) {
        let Some(e) = &mut self.editor else {
            return;
        };
        if e.recording.is_some() || !e.apply(edit) {
            return;
        }
        self.show_edits();
    }

    /// The render takes the edited style: the section playing on its own
    /// goes on with the change at once (R66), else the style loads.
    fn show_edits(&mut self) {
        let Some(e) = &mut self.editor else {
            return;
        };
        match e.playing {
            Some(section) => match e.loop_style(section, None, 0) {
                Some(l) => {
                    let l = Arc::new(l);
                    self.loaded_style = Some(Arc::clone(&l));
                    self.send(RenderCommand::ReplaceStyle(l));
                }
                // Its section was deleted: it stops.
                None => {
                    e.playing = None;
                    let style = e.style.clone();
                    self.request(Request::StopNow);
                    self.send(RenderCommand::SetChord(None));
                    self.play_edited(style);
                }
            },
            None => {
                let style = e.style.clone();
                self.play_edited(style);
            }
        }
        self.refresh_editor();
    }

    /// The section the editor plays on its own was stopped another way
    /// (Start/Stop, a pedal, a song): Play ends and the whole edited style
    /// loads again, so later edits reach it.
    pub(super) fn editor_follow_transport(&mut self) {
        let running = self.link.telemetry.section() != u32::MAX;
        let Some(e) = &mut self.editor else {
            return;
        };
        if e.playing.is_none() || e.recording.is_some() {
            return;
        }
        if running {
            e.play_seen_running = true;
            return;
        }
        if !e.play_seen_running {
            return;
        }
        e.playing = None;
        e.play_seen_running = false;
        let style = e.style.clone();
        self.send(RenderCommand::SetChord(None));
        self.play_edited(style);
        self.refresh_editor();
    }

    pub(super) fn editor_undo(&mut self, redo: bool) {
        let Some(e) = &mut self.editor else {
            return;
        };
        if e.recording.is_some() || !(if redo { e.redo() } else { e.undo() }) {
            return;
        }
        self.show_edits();
    }

    /// Plays `section` of the edited style on its own, in a loop, or
    /// stops it (R66): the keyboard plays chords as usual.
    pub(super) fn editor_play(&mut self, section: Option<Section>) {
        let Some(e) = &mut self.editor else {
            return;
        };
        if e.recording.is_some() {
            return;
        }
        let looped = section.and_then(|s| e.loop_style(s, None, 0).map(|l| (s, l)));
        e.playing = looped.as_ref().map(|(s, _)| *s);
        e.play_seen_running = false;
        let style = e.style.clone();
        self.request(Request::StopNow);
        match looped {
            Some((_, l)) => {
                self.play_edited(l);
                self.send(RenderCommand::SetChord(Some(super::PREVIEW_CHORD)));
                self.request(Request::StartStop);
            }
            None => {
                self.send(RenderCommand::SetChord(None));
                self.play_edited(style);
            }
        }
        self.refresh_editor();
    }

    pub(super) fn editor_open_source(&mut self, path: PathBuf) {
        let Some(e) = &mut self.editor else {
            return;
        };
        e.source_loading = Some(path.clone());
        self.loader.submit(Job::Style {
            path,
            max_bytes: self.config.limits.max_style_file_bytes,
        });
    }

    /// Takes a loaded style that is the editor's source; anything else
    /// goes on to the library's handling.
    pub(super) fn editor_source_loaded(
        &mut self,
        path: PathBuf,
        result: Result<Arc<Style>, LoadError>,
    ) -> Option<(PathBuf, Result<Arc<Style>, LoadError>)> {
        let Some(e) = &mut self.editor else {
            return Some((path, result));
        };
        if e.source_loading.as_ref() != Some(&path) {
            return Some((path, result));
        }
        e.source_loading = None;
        match result {
            Ok(style) => e.source = Some((path, style)),
            Err(error) => {
                tracing::warn!("{}: not opened as a source: {error}", path.display());
                self.push_notice(Notice {
                    file: stem(&path),
                    error,
                });
            }
        }
        self.refresh_editor();
        None
    }

    pub(super) fn editor_record(&mut self, target: Option<RecordTarget>) {
        let Some(e) = &mut self.editor else {
            return;
        };
        match target {
            Some(target) => {
                if e.recording.is_some() {
                    return;
                }
                let count_in = self.config.editor.count_in_bars;
                e.playing = None;
                let Some(style) = e.loop_style(target.section, Some(target.part), count_in) else {
                    return;
                };
                let grid = self.config.editor.quantise.ticks(style.ticks_per_quarter);
                if !e.start_recording(target, grid) {
                    return;
                }
                let chord = e.source_chord(target);
                self.request(Request::StopNow);
                self.play_edited(style);
                self.send(RenderCommand::SetChord(chord));
                self.send(RenderCommand::SetEditorTap(Some(target.part)));
                if count_in > 0 {
                    self.request(Request::Intro(Variation::A));
                }
                self.request(Request::StartStop);
            }
            None => {
                if e.recording.is_none() || e.stopping {
                    return;
                }
                // Finished when the render says where playing stopped.
                e.stopping = true;
                self.send(RenderCommand::SetEditorTap(None));
            }
        }
        self.refresh_editor();
    }

    pub(super) fn editor_note(&mut self, tick: u32, lap: u32, msg: MidiMessage) {
        if let Some(r) = self.editor.as_mut().and_then(|e| e.recording.as_mut()) {
            r.note(tick, lap, msg);
        }
    }

    /// The render ended the tap at `at`: the recording is written.
    pub(super) fn editor_recorded(&mut self, at: Option<(u32, u32)>) {
        let Some(e) = &mut self.editor else {
            return;
        };
        if !e.stopping {
            return;
        }
        e.stopping = false;
        e.stop_recording(at);
        let style = e.style.clone();
        self.request(Request::StopNow);
        self.send(RenderCommand::SetChord(None));
        self.play_edited(style);
        self.refresh_editor();
    }

    pub(super) fn editor_save(&mut self, path: PathBuf) {
        let Some(e) = &mut self.editor else {
            return;
        };
        let bytes = fk_style::write_style(&e.style);
        match write_file(&path, &bytes) {
            Ok(()) => {
                e.path = Some(path.clone());
                e.name = stem(&path);
                e.dirty = false;
                if let Some(s) = &mut self.style {
                    s.path = path;
                    s.name = e.name.clone();
                }
                tracing::info!("style saved: {}", e.name);
            }
            Err(err) => {
                tracing::warn!("{}: not saved: {err}", path.display());
                self.push_notice(Notice {
                    file: stem(&path),
                    error: LoadError::StyleNotSaved(err.to_string()),
                });
            }
        }
        self.refresh_editor();
    }
}

/// Writes `bytes` beside `path` and renames it into place, so a failed
/// write never leaves half a file.
fn write_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}
