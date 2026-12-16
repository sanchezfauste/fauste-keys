# Style editor: record, combine, save — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Style editor screen that opens a new or copied style, records the accompaniment parts from the keyboard, copies and deletes parts and sections, sets each part's setup, and saves a style file (R61–R65).

**Architecture:** `fk-style` gains a writer (`write_style`) and pure edit functions on an owned `Style` (`edit` module). The conductor owns the edited style while the editor is open and hands it to the render as an ordinary `LoadStyle` after each change; the render reports what the keyboard plays during recording as `RenderEvent::Recorded` with the section tick, which the conductor quantises and merges. The app adds an editor screen.

**Tech Stack:** Rust, egui; no new dependency.

**Spec:** `docs/superpowers/specs/2026-12-15-phase7-advanced-design.md` §7.4.

## Global Constraints

- Real-time rule 5 for everything the render runs (the recording tap pushes into a bounded queue; nothing allocates).
- The original file is never written unless the player saves over it (R61).
- New config: `editor.quantise` (default `Sixteenth`; off, 1/4 … 1/32, triplets), `editor.count_in_bars` (1, 0..=4); `editor.undo_steps` belongs to plan 7.5.
- Strings in en-US and es-ES.

## Review Focus

1. A copied style with chunks the parser does not model (presets, songs database, unknown) keeps them on save.
2. A recording that crosses the section's loop point (a note held over the end) ends inside the section.
3. Saving a style whose section has an event at or past its length (the parser never yields one; edits could).
4. Recording on a drum part (rhythm 1/2: every key, no transposition into the source chord).
5. Opening the editor while a style plays stops nothing the player did not ask to stop; closing it brings the library style back.

---

### Task 1: The writer (`fk-style`)

**Files:** create `crates/fk-style/src/write.rs`; modify `style.rs` (`Style::extra_chunks`), `lib.rs`; test `crates/fk-style/tests/it/write.rs`; fuzz `fuzz/fuzz_targets/style.rs`; corpus test.

**Interfaces — produces:** `pub fn write_style(style: &Style) -> Vec<u8>`; `Style::extra_chunks: Vec<([u8; 4], Vec<u8>)>` (every chunk after the track but `CASM`, in order).

- Format 0, the style's division; tempo, time signature, the generation marker (`SFF1`/`SFF2`, none when unmarked), `SInt`, the setup events at their ticks; the setup lasts whole bars (at least one) past its last event; each section's marker at its start, its events, its length; the end of track after the last.
- At equal ticks a marker comes before the events. Events at or past a section's length are dropped.
- `CASM`: one `CSEG` per group, `Sdec` the section names joined by `,`, the tables' records as stored, then the `Cntt` records.
- Tests: `r65_round_trip_*` on generated styles (each generation, sysex, setup, all section kinds, chord tables with `Cntt`, extra chunks, odd meter), event-past-length dropped, and `parse(write(parse(b)))` equal to `parse(b)` but warnings over the opt-in corpus; the fuzz target asserts the same for every input that parses.

### Task 2: Edit functions (`fk-style::edit`)

**Interfaces — produces:** `new_style(tempo, meter, sections: &[(Section, u32 bars)]) -> Style` (generation 2, one `Ctb2` table group for the parts with defaults, source chord CM7); `copy_part(to, section, part, from: &Style, from_section)`; `copy_section(to, from, section, as_section)`; `delete_part(style, section, part)`; `delete_section(style, section)`; `set_bars(style, section, bars)` (cuts events past the end, ends cut notes there); `set_part_setup(style, part, PartSetup { bank, program, volume, pan, reverb, chorus })` and `part_setup(style, part)`; `record(style, section, part, notes: &[RecordedNote], mode: Replace | Add)`; `set_source_chord(style, section, part, chord)`; `quantise(tick, grid) `.
- A part is a source channel 9–16 (index 0–7) whose table sends it to its own part.
- Notes are stored as played (in the source chord the player was told); recorded notes past the end close at the section's end.
- Tests: one per function (`r61_…`–`r64_…`), each round-tripped through the writer.

### Task 3: The engine

**Interfaces — produces:** conductor `Command::{EditorNew { tempo, meter, bars }, EditorCopy, EditorClose, Editor(EditorEdit), EditorRecord(Option<RecordTarget>), EditorSave(PathBuf)}`; snapshot `editor: Option<EditorView>`; `RenderCommand::SetRecordTap(Option<RecordTarget>)`, `RenderEvent::Recorded { tick, msg }`.
- While recording the keyboard's notes play on the target part's channel of the accompaniment group (its sound), not the keyboard parts, and the render reports each note with the playing section's tick; the section loops (the transport holds it: a Main variation loops natively; for the others the sequencer's loop flag); a count-in of `editor.count_in_bars` clicks first.
- Saving writes through the services thread; the editor keeps the path of a copy so "Save" never targets the original unless chosen in the save dialog.
- Tests: recording quantised and merged, loop-crossing notes, drum part, save writes a file that loads.

### Task 4: The editor screen

- A Style editor view (header button): section list with bars, parts grid (record, copy from, delete, setup), record controls (section, part, replace/add, quantise, source chord), Save / Save as, Close.
- UI tests for each control sending its command; docs (user guide page `docs/user/style-editor.md`, architecture, persistence config rows, spec as-built).

## As built

- Ruling: the render reports notes as `RenderEvent::EditorNote { tick, msg }` and the tap is `RenderCommand::SetEditorTap(Option<u8>)` (the part only) instead of `Recorded` and `SetRecordTap(Option<RecordTarget>)` — the render needs only the channel; the section and mode stay with the conductor — cost if wrong: a rename.
- Ruling: `Command::EditorNew` takes `sections: Vec<(Section, u32)>` (each section with its bars) instead of `bars`, and `Command::EditorOpenSource(PathBuf)` was added to load the style parts are copied from — copying needs a second style; per-section lengths are what R61 asks — cost if wrong: none.
- Ruling: the section loops as Main A of a loop style built from the edited one (the count-in as Intro A) instead of a sequencer loop flag — no new state in the sequencer, and any section records the same way — cost if wrong: a fill's or ending's own transport behaviour is not heard while recording it.
- Ruling: a click plays on every beat while the section loops (Rhythm 2, or Rhythm 1 while Rhythm 2 records), and a new style's setup gives drum kits to the rhythm parts — R62's "loops with a click" — cost if wrong: a click on a melodic Rhythm part of a copied style.
- Ruling: saving runs on the conductor (a small write, temporary file then rename); only the Save as dialog runs on the services thread — cost if wrong: a slow disk delays the conductor for one write.

