//! The style editor's state in the conductor (Phase 7 design §7.4,
//! R61–R65): the style being edited, what the screen shows of it, and a
//! recording in progress. The edits themselves are `fk_style::edit`'s.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::chord::Chord;
use fk_model::section::{Section, Variation};
use fk_model::transpose::ChannelRules;
use fk_style::edit::{self, bar_ticks, part_notes, part_setup};
pub use fk_style::edit::{PartSetup, RecordMode, RecordedNote};
use fk_style::{SectionData, Style, StyleEvent, StyleEventKind};

/// The accompaniment parts.
pub const PARTS: u8 = 8;

/// What a recording writes into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordTarget {
    pub section: Section,
    /// 0–7: rhythm 1, rhythm 2, bass, chord 1, chord 2, pad, phrase 1,
    /// phrase 2.
    pub part: u8,
    pub mode: RecordMode,
}

/// One change to the edited style.
#[derive(Clone, Debug, PartialEq)]
pub enum EditorEdit {
    AddSection {
        section: Section,
        bars: u32,
    },
    DeleteSection(Section),
    SetBars {
        section: Section,
        bars: u32,
    },
    DeletePart {
        section: Section,
        part: u8,
    },
    /// From the source style (`Command::EditorOpenSource`).
    CopyPart {
        section: Section,
        part: u8,
        from_section: Section,
    },
    CopySection {
        from_section: Section,
        as_section: Section,
    },
    SetPartSetup {
        part: u8,
        setup: PartSetup,
    },
    SetSourceChord {
        section: Section,
        part: u8,
        chord: Chord,
    },
    /// The part's notes become exactly these (R66).
    SetNotes {
        section: Section,
        part: u8,
        notes: Vec<RecordedNote>,
    },
    /// The part's transposition rules (R67).
    SetRules {
        section: Section,
        part: u8,
        rules: ChannelRules,
    },
}

/// A section as the editor shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionView {
    pub section: Section,
    pub bars: u32,
    /// The section's length as written, in ticks (may end inside a bar).
    pub length_ticks: u32,
    /// Whether each part has notes.
    pub parts: [bool; PARTS as usize],
    pub notes: [Vec<RecordedNote>; PARTS as usize],
    /// Each part's source chord.
    pub chords: [Option<Chord>; PARTS as usize],
    /// Each part's transposition rules.
    pub rules: [Option<ChannelRules>; PARTS as usize],
}

/// The other style parts and sections are copied from.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceView {
    pub name: String,
    pub path: PathBuf,
    pub sections: Vec<Section>,
}

/// What the editor screen shows.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorView {
    pub name: String,
    /// Where Save writes; `None` until saved (a new style or a copy).
    pub path: Option<PathBuf>,
    /// Changed since opened or saved.
    pub dirty: bool,
    pub tempo: u32,
    pub meter: (u8, u8),
    pub ticks_per_quarter: u16,
    pub sections: Vec<SectionView>,
    pub setups: [PartSetup; PARTS as usize],
    pub source: Option<SourceView>,
    pub recording: Option<RecordTarget>,
    /// The section playing on its own, to hear the edits (R66).
    pub playing: Option<Section>,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// A recording in progress: the notes played on the looping section.
/// Times are absolute (lap × length + tick), so a note may cross the
/// loop's end and a start snaps to the next lap's downbeat.
pub(crate) struct Recording {
    pub target: RecordTarget,
    grid: u64,
    len: u64,
    /// Each key's snapped absolute start and velocity.
    open: [Option<(u64, u8)>; 128],
    notes: Vec<RecordedNote>,
}

impl Recording {
    fn new(target: RecordTarget, grid: u32, len: u32) -> Recording {
        Recording {
            target,
            grid: u64::from(grid),
            len: u64::from(len.max(1)),
            open: [None; 128],
            notes: Vec::new(),
        }
    }

    fn at(&self, tick: u32, lap: u32) -> u64 {
        u64::from(lap) * self.len + u64::from(tick)
    }

    fn snap(&self, at: u64) -> u64 {
        at.saturating_add(self.grid / 2)
            .checked_div(self.grid)
            .map_or(at, |n| n * self.grid)
    }

    /// The note from `start` (snapped, absolute) to `at`: placed in the
    /// section, at least a grid step long, ending with the section when
    /// held over its end.
    fn close(&mut self, key: u8, start: u64, vel: u8, at: u64) {
        let begin = start % self.len;
        let length = self.snap(at).saturating_sub(start).max(self.grid.max(1));
        let end = begin.saturating_add(length).min(self.len);
        self.notes.push(RecordedNote {
            start: u32::try_from(begin).unwrap_or(0),
            end: u32::try_from(end).unwrap_or(u32::MAX),
            key,
            vel,
        });
    }

    /// A message played at `tick` of the section's `lap`-th pass.
    pub fn note(&mut self, tick: u32, lap: u32, msg: MidiMessage) {
        let (key, vel) = match msg {
            MidiMessage::NoteOn { key, vel, .. } => (key & 127, vel),
            MidiMessage::NoteOff { key, .. } => (key & 127, 0),
            _ => return,
        };
        let at = self.at(tick, lap);
        if let Some((start, v)) = self.open.get_mut(usize::from(key)).and_then(Option::take) {
            self.close(key, start, v, at);
        }
        if vel > 0 {
            let start = self.snap(at);
            if let Some(slot) = self.open.get_mut(usize::from(key)) {
                *slot = Some((start, vel));
            }
        }
    }

    /// The notes played; keys still held end at `stop` (tick and lap where
    /// playing stopped), or a grid step after they began when unknown.
    fn finish(mut self, stop: Option<(u32, u32)>) -> (RecordTarget, Vec<RecordedNote>) {
        for key in 0..128u8 {
            if let Some((start, vel)) = self.open.get_mut(usize::from(key)).and_then(Option::take) {
                let at = stop.map_or(start, |(t, l)| self.at(t, l));
                self.close(key, start, vel, at);
            }
        }
        (self.target, self.notes)
    }
}

/// A click on every beat of `bars` bars on channel `ch` (the first beat
/// of a bar higher), none past `len`.
fn clicks(bars: u32, beats: u32, bar: u32, ch: u8, len: u32) -> Vec<StyleEvent> {
    let beat = bar / beats.max(1);
    let mut events = Vec::new();
    for i in 0..bars.saturating_mul(beats) {
        let at = i * beat;
        if at >= len {
            break;
        }
        let key = if i % beats == 0 { 76 } else { 77 };
        events.push(StyleEvent {
            tick: at,
            kind: StyleEventKind::Channel(MidiMessage::NoteOn { ch, key, vel: 100 }),
        });
        events.push(StyleEvent {
            tick: at + beat / 4,
            kind: StyleEventKind::Channel(MidiMessage::NoteOff { ch, key, vel: 0 }),
        });
    }
    events
}

/// The style being edited.
pub(crate) struct Editor {
    pub style: Style,
    pub name: String,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub source: Option<(PathBuf, Arc<Style>)>,
    pub source_loading: Option<PathBuf>,
    /// The library style to load again when the editor closes.
    pub restore: Option<PathBuf>,
    pub recording: Option<Recording>,
    /// The recording ends: waiting for the render to say where.
    pub stopping: bool,
    /// The section playing on its own, and whether the render has run it
    /// yet (a stop after that ends it).
    pub playing: Option<Section>,
    pub play_seen_running: bool,
    /// The styles before each change, oldest first, and those undone, as
    /// the writer writes them (a step takes what its file takes; reading
    /// it back gives the same style).
    undo: VecDeque<Vec<u8>>,
    redo: Vec<Vec<u8>>,
    undo_limit: usize,
}

impl Editor {
    pub fn new(style: Style, name: String, restore: Option<PathBuf>, undo_limit: usize) -> Editor {
        Editor {
            style,
            name,
            path: None,
            dirty: false,
            source: None,
            source_loading: None,
            restore,
            recording: None,
            stopping: false,
            playing: None,
            play_seen_running: false,
            undo: VecDeque::new(),
            redo: Vec::new(),
            undo_limit: undo_limit.max(1),
        }
    }

    /// Keeps `before` as the step to undo a change back to; what was
    /// undone can no longer be redone (R68).
    fn remember(&mut self, before: Vec<u8>) {
        if self.undo.len() >= self.undo_limit {
            self.undo.pop_front();
        }
        self.undo.push_back(before);
        self.redo.clear();
    }

    /// The bytes the history keeps.
    #[cfg(test)]
    pub fn history_bytes(&self) -> usize {
        self.undo.iter().chain(&self.redo).map(Vec::len).sum()
    }

    /// The style a history step holds.
    fn read(step: &[u8]) -> Option<Style> {
        match fk_style::parse_style(step, usize::MAX) {
            Ok(mut s) => {
                s.warnings.clear();
                Some(s)
            }
            Err(e) => {
                tracing::warn!("an editor history step did not read back: {e}");
                None
            }
        }
    }

    /// Goes back one change; whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop_back().as_deref().and_then(Self::read) else {
            return false;
        };
        let now = fk_style::write_style(&self.style);
        self.style = before;
        self.redo.push(now);
        self.dirty = true;
        true
    }

    /// Does again the last change undone; whether there was one.
    pub fn redo(&mut self) -> bool {
        let Some(after) = self.redo.pop().as_deref().and_then(Self::read) else {
            return false;
        };
        let now = fk_style::write_style(&self.style);
        self.style = after;
        self.undo.push_back(now);
        self.dirty = true;
        true
    }

    /// Applies an edit; whether the style changed.
    pub fn apply(&mut self, e: EditorEdit) -> bool {
        let before = fk_style::write_style(&self.style);
        let s = &mut self.style;
        let changed = match e {
            EditorEdit::AddSection { section, bars } => {
                if s.available.contains(section) {
                    false
                } else {
                    let tables = edit::new_style(s.tempo, s.time_signature, &[(section, 1)]);
                    // A section of this style's division, with the default
                    // tables.
                    let mut empty = tables;
                    empty.ticks_per_quarter = s.ticks_per_quarter;
                    if let Some(d) = empty.sections.first_mut() {
                        d.length_ticks = bar_ticks(s).saturating_mul(bars.max(1));
                    }
                    edit::copy_section(s, &empty, section, section)
                }
            }
            EditorEdit::DeleteSection(section) => {
                let had = s.available.contains(section);
                edit::delete_section(s, section);
                had
            }
            EditorEdit::SetBars { section, bars } => {
                let had = s.available.contains(section);
                edit::set_bars(s, section, bars);
                had
            }
            EditorEdit::DeletePart { section, part } => {
                edit::delete_part(s, section, part);
                true
            }
            EditorEdit::CopyPart {
                section,
                part,
                from_section,
            } => match &self.source {
                Some((_, from)) => edit::copy_part(s, section, part, from, from_section),
                None => false,
            },
            EditorEdit::CopySection {
                from_section,
                as_section,
            } => match &self.source {
                Some((_, from)) => edit::copy_section(s, from, from_section, as_section),
                None => false,
            },
            EditorEdit::SetPartSetup { part, setup } => {
                edit::set_part_setup(s, part, setup);
                true
            }
            EditorEdit::SetSourceChord {
                section,
                part,
                chord,
            } => {
                edit::set_source_chord(s, section, part, chord);
                true
            }
            EditorEdit::SetNotes {
                section,
                part,
                notes,
            } => {
                edit::set_part_notes(s, section, part, &notes);
                s.available.contains(section)
            }
            EditorEdit::SetRules {
                section,
                part,
                rules,
            } => {
                edit::set_rules(s, section, part, rules);
                s.available.contains(section)
            }
        };
        let changed = changed && fk_style::write_style(&self.style) != before;
        if changed {
            self.remember(before);
        }
        self.dirty |= changed;
        changed
    }

    /// Starts recording `target`; `false` when its section is missing.
    pub fn start_recording(&mut self, target: RecordTarget, grid: u32) -> bool {
        let Some(len) = self.style.section(target.section).map(|d| d.length_ticks) else {
            return false;
        };
        self.recording = Some(Recording::new(target, grid, len));
        true
    }

    /// Ends the recording, keys still held ending at `stop`, and writes
    /// what was played; whether there was one.
    pub fn stop_recording(&mut self, stop: Option<(u32, u32)>) -> bool {
        let Some(r) = self.recording.take() else {
            return false;
        };
        let (target, notes) = r.finish(stop);
        self.remember(fk_style::write_style(&self.style));
        edit::record(
            &mut self.style,
            target.section,
            target.part,
            &notes,
            target.mode,
        );
        self.dirty = true;
        true
    }

    /// The source chord the player records `target` in.
    pub fn source_chord(&self, target: RecordTarget) -> Option<Chord> {
        self.style
            .section(target.section)?
            .channels
            .get(usize::from(8 + (target.part & 7)))
            .copied()
            .flatten()
            .map(|r| r.source_chord)
    }

    /// The style the recording plays: the target section alone as Main A
    /// (which loops), after `count_in` bars as Intro A, with a click on
    /// every beat (on Rhythm 2, or Rhythm 1 while Rhythm 2 records).
    pub fn loop_style(&self, section: Section, click: Option<u8>, count_in: u32) -> Option<Style> {
        let main = Section::Main(Variation::A);
        let mut l = self.style.clone();
        if section != main && !edit::copy_section(&mut l, &self.style, section, main) {
            return None;
        }
        let others: Vec<Section> = l
            .sections
            .iter()
            .map(|d| d.section)
            .filter(|s| *s != main)
            .collect();
        for s in others {
            edit::delete_section(&mut l, s);
        }
        let click_ch = click.map(|part| if part == 1 { 8 } else { 9 });
        let bar = bar_ticks(&l);
        let beats = u32::from(l.time_signature.0.max(1));
        let data = l.sections.iter_mut().find(|d| d.section == main)?;
        let len = data.length_ticks;
        if let Some(ch) = click_ch {
            data.events
                .extend(clicks(len.div_ceil(bar.max(1)), beats, bar, ch, len));
        }
        data.events.sort_by_key(|e| {
            let on = matches!(e.kind, StyleEventKind::Channel(MidiMessage::NoteOn { vel, .. }) if vel > 0);
            (e.tick, on)
        });
        if count_in > 0 {
            let intro = Section::Intro(Variation::A);
            let len = bar.saturating_mul(count_in);
            l.available.insert(intro);
            l.sections.insert(
                0,
                SectionData {
                    section: intro,
                    length_ticks: len,
                    events: clicks(count_in, beats, bar, click_ch.unwrap_or(9), len),
                    channels: fk_style::default_channels(),
                },
            );
        }
        Some(l)
    }

    pub fn view(&self) -> EditorView {
        let s = &self.style;
        let bar = bar_ticks(s).max(1);
        EditorView {
            name: self.name.clone(),
            path: self.path.clone(),
            dirty: self.dirty,
            tempo: s.tempo,
            meter: s.time_signature,
            ticks_per_quarter: s.ticks_per_quarter,
            sections: s
                .sections
                .iter()
                .map(|d| {
                    let notes: [Vec<RecordedNote>; PARTS as usize] =
                        std::array::from_fn(|p| part_notes(s, d.section, p as u8));
                    SectionView {
                        section: d.section,
                        bars: d.length_ticks.div_ceil(bar),
                        length_ticks: d.length_ticks,
                        parts: std::array::from_fn(|p| {
                            let ch = 8 + p as u8;
                            d.events.iter().any(|e| {
                                matches!(e.kind, StyleEventKind::Channel(m) if m.channel() == ch)
                            })
                        }),
                        notes,
                        rules: std::array::from_fn(|p| d.channels.get(8 + p).copied().flatten()),
                        chords: std::array::from_fn(|p| {
                            d.channels
                                .get(8 + p)
                                .copied()
                                .flatten()
                                .map(|r| r.source_chord)
                        }),
                    }
                })
                .collect(),
            setups: std::array::from_fn(|p| part_setup(s, p as u8)),
            source: self.source.as_ref().map(|(path, st)| SourceView {
                name: path
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: path.clone(),
                sections: st.sections.iter().map(|d| d.section).collect(),
            }),
            recording: self.recording.as_ref().map(|r| r.target),
            playing: self.playing,
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEN: u32 = 7680;

    fn rec() -> Recording {
        Recording::new(
            RecordTarget {
                section: Section::Main(Variation::A),
                part: 2,
                mode: RecordMode::Replace,
            },
            480,
            LEN,
        )
    }

    fn on(key: u8) -> MidiMessage {
        MidiMessage::NoteOn {
            ch: 0,
            key,
            vel: 90,
        }
    }

    fn off(key: u8) -> MidiMessage {
        MidiMessage::NoteOff { ch: 0, key, vel: 0 }
    }

    fn spans(notes: &[RecordedNote]) -> Vec<(u8, u32, u32)> {
        let mut v: Vec<_> = notes.iter().map(|n| (n.key, n.start, n.end)).collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn r62_a_downbeat_played_early_is_a_short_note_at_the_start() {
        let mut r = rec();
        r.note(LEN - 80, 0, on(40));
        r.note(200, 1, off(40));
        let (_, notes) = r.finish(None);
        assert_eq!(spans(&notes), vec![(40, 0, 480)]);
    }

    #[test]
    fn r62_a_note_held_over_a_wrap_with_no_event_between_ends_with_the_section() {
        let mut r = rec();
        r.note(1000, 0, on(40));
        r.note(1500, 1, on(43));
        r.note(1600, 1, off(40));
        r.note(1900, 1, off(43));
        let (_, notes) = r.finish(None);
        assert_eq!(spans(&notes), vec![(40, 960, LEN), (43, 1440, 1920)]);
    }

    #[test]
    fn r68_undo_gives_back_the_style_exactly() {
        let mut style = edit::new_style(
            12_000,
            (4, 4),
            &[
                (Section::Main(Variation::A), 2),
                (Section::Main(Variation::B), 1),
            ],
        );
        style.warnings.clear();
        let mut e = Editor::new(style.clone(), "S".into(), None, 10);
        let notes = vec![RecordedNote {
            start: 0,
            end: 480,
            key: 40,
            vel: 90,
        }];
        assert!(e.apply(EditorEdit::SetNotes {
            section: Section::Main(Variation::A),
            part: 2,
            notes,
        }));
        let edited = e.style.clone();
        assert!(e.apply(EditorEdit::DeleteSection(Section::Main(Variation::B))));
        assert!(e.undo());
        assert_eq!(e.style, edited);
        assert!(e.undo());
        assert_eq!(e.style, style);
        assert!(!e.undo());
        assert!(e.redo());
        assert_eq!(e.style, edited);
    }

    #[test]
    fn r68_a_step_takes_about_what_the_file_takes() {
        let mut style = edit::new_style(12_000, (4, 4), &[(Section::Main(Variation::A), 8)]);
        let notes: Vec<RecordedNote> = (0..2000)
            .map(|i| RecordedNote {
                start: i * 7,
                end: i * 7 + 5,
                key: (i % 60 + 30) as u8,
                vel: 90,
            })
            .collect();
        edit::record(
            &mut style,
            Section::Main(Variation::A),
            2,
            &notes,
            RecordMode::Replace,
        );
        let file = fk_style::write_style(&style).len();
        let mut e = Editor::new(style, "S".into(), None, 10);
        assert!(e.apply(EditorEdit::SetBars {
            section: Section::Main(Variation::A),
            bars: 4,
        }));
        assert!(
            e.history_bytes() <= file + 64,
            "{} > {file}",
            e.history_bytes()
        );
    }

    #[test]
    fn r62_a_key_held_at_stop_ends_where_playing_stopped() {
        let mut r = rec();
        r.note(0, 0, on(40));
        let (_, notes) = r.finish(Some((3840, 0)));
        assert_eq!(spans(&notes), vec![(40, 0, 3840)]);
    }
}
