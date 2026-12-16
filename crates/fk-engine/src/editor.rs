//! The style editor's state in the conductor (Phase 7 design §7.4,
//! R61–R65): the style being edited, what the screen shows of it, and a
//! recording in progress. The edits themselves are `fk_style::edit`'s.

use std::path::PathBuf;
use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::chord::Chord;
use fk_model::section::{Section, Variation};
use fk_style::edit::{self, bar_ticks, part_notes, part_setup, quantise};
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
}

/// A section as the editor shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionView {
    pub section: Section,
    pub bars: u32,
    /// Whether each part has notes.
    pub parts: [bool; PARTS as usize],
    pub notes: [Vec<RecordedNote>; PARTS as usize],
    /// Each part's source chord.
    pub chords: [Option<Chord>; PARTS as usize],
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
    pub sections: Vec<SectionView>,
    pub setups: [PartSetup; PARTS as usize],
    pub source: Option<SourceView>,
    pub recording: Option<RecordTarget>,
}

/// A recording in progress: the notes played on the looping section.
pub(crate) struct Recording {
    pub target: RecordTarget,
    grid: u32,
    len: u32,
    /// Each key's start, velocity and the lap it began in.
    open: [Option<(u32, u8, u32)>; 128],
    laps: u32,
    last: u32,
    notes: Vec<RecordedNote>,
}

impl Recording {
    fn new(target: RecordTarget, grid: u32, len: u32) -> Recording {
        Recording {
            target,
            grid,
            len: len.max(1),
            open: [None; 128],
            laps: 0,
            last: 0,
            notes: Vec::new(),
        }
    }

    fn end_of(&self, start: u32, began: u32, tick: u32) -> u32 {
        if self.laps > began {
            // Held over the loop's end: it ends with the section.
            return self.len;
        }
        let min = start.saturating_add(self.grid.max(1));
        quantise(tick, self.grid).max(min).min(self.len)
    }

    /// A message played at `tick` of the section.
    pub fn note(&mut self, tick: u32, msg: MidiMessage) {
        if tick < self.last {
            self.laps += 1;
        }
        self.last = tick;
        let (key, vel) = match msg {
            MidiMessage::NoteOn { key, vel, .. } => (key, vel),
            MidiMessage::NoteOff { key, .. } => (key, 0),
            _ => return,
        };
        let laps = self.laps;
        let Some(slot) = self.open.get_mut(usize::from(key & 127)) else {
            return;
        };
        let held = slot.take();
        if let Some((start, v, began)) = held {
            let end = self.end_of(start, began, tick);
            self.notes.push(RecordedNote {
                start,
                end,
                key,
                vel: v,
            });
        }
        if vel > 0 {
            let mut start = quantise(tick, self.grid);
            if start >= self.len {
                start = 0;
            }
            if let Some(slot) = self.open.get_mut(usize::from(key & 127)) {
                *slot = Some((start, vel, laps));
            }
        }
    }

    /// The notes played, keys still held ending where the playing stopped.
    fn finish(mut self) -> (RecordTarget, Vec<RecordedNote>) {
        let last = self.last;
        for key in 0..128u8 {
            if let Some((start, vel, began)) =
                self.open.get_mut(usize::from(key)).and_then(Option::take)
            {
                let end = self.end_of(start, began, last);
                self.notes.push(RecordedNote {
                    start,
                    end,
                    key,
                    vel,
                });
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
}

impl Editor {
    pub fn new(style: Style, name: String, restore: Option<PathBuf>) -> Editor {
        Editor {
            style,
            name,
            path: None,
            dirty: false,
            source: None,
            source_loading: None,
            restore,
            recording: None,
        }
    }

    /// Applies an edit; whether the style changed.
    pub fn apply(&mut self, e: EditorEdit) -> bool {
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
        };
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

    /// Ends the recording and writes what was played; whether there was
    /// one.
    pub fn stop_recording(&mut self) -> bool {
        let Some(r) = self.recording.take() else {
            return false;
        };
        let (target, notes) = r.finish();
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
    pub fn loop_style(&self, target: RecordTarget, count_in: u32) -> Option<Style> {
        let main = Section::Main(Variation::A);
        let mut l = self.style.clone();
        if target.section != main && !edit::copy_section(&mut l, &self.style, target.section, main)
        {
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
        let click_ch = if target.part == 1 { 8 } else { 9 };
        let bar = bar_ticks(&l);
        let beats = u32::from(l.time_signature.0.max(1));
        let data = l.sections.iter_mut().find(|d| d.section == main)?;
        let len = data.length_ticks;
        data.events
            .extend(clicks(len.div_ceil(bar.max(1)), beats, bar, click_ch, len));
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
                    events: clicks(count_in, beats, bar, click_ch, len),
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
            sections: s
                .sections
                .iter()
                .map(|d| {
                    let notes: [Vec<RecordedNote>; PARTS as usize] =
                        std::array::from_fn(|p| part_notes(s, d.section, p as u8));
                    SectionView {
                        section: d.section,
                        bars: d.length_ticks.div_ceil(bar),
                        parts: std::array::from_fn(|p| {
                            let ch = 8 + p as u8;
                            d.events.iter().any(|e| {
                                matches!(e.kind, StyleEventKind::Channel(m) if m.channel() == ch)
                            })
                        }),
                        notes,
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
        }
    }
}
