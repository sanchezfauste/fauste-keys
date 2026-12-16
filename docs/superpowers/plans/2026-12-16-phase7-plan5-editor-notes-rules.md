# Style editor: notes and rules — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (inline) to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the style editor, edit a part's notes on a grid, edit each part's transposition rules, hear both while the section plays, and undo or redo every change (R66–R68).

**Architecture:** `fk-style::edit` gains `set_part_notes` and `set_rules` (pure, round-trip tested). The engine's `Editor` keeps an undo history of whole styles (bounded by `editor.undo_steps`), and a new `RenderCommand::ReplaceStyle` swaps the edited style in at once while it plays (keeping the section and position; the sounding notes end). `Command::EditorPlay` loops a section of the edited style without the record tap, so the keyboard plays chords and the edit is heard. The app adds a piano-roll grid (drum lanes on rhythm parts) and a rules panel.

**Tech Stack:** Rust, egui; no new dependency.

**Spec:** `docs/superpowers/specs/2026-12-15-phase7-advanced-design.md` §7.5.

## Global Constraints

- Rule 5: `ReplaceStyle` in the render never frees: the old style leaves through the garbage queue (`needs` asks for one place).
- `editor.undo_steps`: default 200, range 10..=10000, lenient loading.
- New strings in en-US and es-ES.
- No brand names; the drum lane names are the General MIDI percussion names.

## Review Focus

1. An edit while the section plays: notes that were sounding end, nothing hangs, the new notes play from the current position.
2. Undo after a recording, after a copy from another style, and across a section deleted and restored: the view and the playing style follow.
3. History bound: the oldest step goes when the bound is reached; a new edit after undo drops the redo steps.
4. Rules edited on a section that shares its chord table with others: only that section changes.
5. Grid gestures: a note dragged past the section end or below key 0 stays inside; a zero-length note is never written.

---

### Task 1: Edits for notes and rules (`fk-style`)

**Produces:** `edit::set_part_notes(style, section, part, &[RecordedNote])` (the part's notes become exactly these, other events kept; notes clamped inside the section, at least one tick long); `edit::part_rules(style, section, part) -> Option<ChannelRules>`; `edit::set_rules(style, section, part, ChannelRules)` (the section's own table, re-routed).

- [ ] Tests `r66_notes_set_on_a_part_replace_its_notes_only`, `r66_notes_are_kept_inside_the_section`, `r67_rules_set_on_one_section_leave_the_others`, each round-tripped through the writer. Watch them fail, implement, pass, commit `feat(style): set a part's notes and rules`.

### Task 2: Undo, redo and live edits (`fk-model`, `fk-engine`)

**Produces:** config `editor.undo_steps`; `EditorEdit::{SetNotes { section, part, notes }, SetRules { section, part, rules }}`; `Command::{EditorUndo, EditorRedo, EditorPlay(Option<Section>)}`; `EditorView::{can_undo, can_redo, playing, rules: per section and part}`; `RenderCommand::ReplaceStyle(Arc<Style>)`.

- [ ] Tests: `editor_undo_steps_default_and_range` (fk-model); engine `r68_undo_and_redo_walk_every_change`, `r68_the_history_is_bounded`, `r68_a_new_edit_drops_redo`, `r66_an_edit_is_heard_while_the_section_plays` (the event log shows the new note within a bar, the old one no more), `r67_edited_rules_play_at_once`. Render: `replace_style_keeps_the_position_and_ends_sounding_notes`. Commit `feat(engine): undo, redo and live edits in the style editor`.

### Task 3: The grid and the rules panel (`fk-app`)

- [ ] A grid for the chosen section and part: rows are keys (rhythm parts: lanes named by General MIDI percussion), columns bars and beats; click an empty cell to add a note one grid step long, click a note to select it (Shift adds), drag to move, drag its end to lengthen, Delete removes, a velocity field for the selection, a zoom slider, snapping to `editor.quantise`. Each gesture sends one `SetNotes`.
- [ ] A rules panel per part: NTR, NTT (with bass), high key, low and high note, RTR, for the three ranges, and the middle range; changes send `SetRules`.
- [ ] Undo / Redo buttons and Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y; a Play / Stop button for the chosen section.
- [ ] UI tests for each; docs (user guide, architecture, persistence row, spec as-built). Commit.

## As built

- Ruling: `render.rs` has no separate `replace_style_keeps_the_position_and_ends_sounding_notes` test; the engine test `r66_an_edit_while_playing_goes_on_from_the_position_and_ends_sounding_notes` drives the same path through the conductor — one path to keep in step — cost if wrong: none.
- Ruling: Play starts on the C major seventh preview chord — the accompaniment needs a chord to sound before the left hand plays one — cost if wrong: the first bar plays in C.
- Ruling: the editor's UI tests use a 1600-point-tall window (`fake::harness_sized`) — the grid lies below the parts list and kittest clicks by position — cost if wrong: none.
- Ruling: undo steps are kept as the bytes the style writer writes, not as whole in-memory styles (review I2) — a step then takes about what the file takes and reads back to the same style — cost if wrong: an undo that fails to read back is refused with a log line.
- Ruling: when the section the editor plays is stopped another way (Start/Stop, a pedal, a song), Play ends and the whole edited style loads again (review I1) — later edits would otherwise reach only the one-section loop — cost if wrong: none.

