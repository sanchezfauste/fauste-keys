# Song text in stage mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** A setlist entry carries a multi-line text (lyrics, chords, cues) that stage mode shows large.

**Spec:** `docs/superpowers/specs/2026-12-10-phase5-musicality-design.md` §5.5.

## Global Constraints

- Setlist files load leniently: an entry without `text` loads with an empty one.
- Strings in en-US and es-ES.

## Review Focus

- Text typed and then a button pressed in the same frame (sent first, as notes).
- An entry moved or removed while its text is open.
- A MIDI song with lyrics in front (its lyrics win) and one without.

### Task 1: Model and conductor
`SetlistEntry::text`, `Command::SetSetlistText`. Tests `setlist::an_entry_without_text_loads_with_none`, `setlists::an_entry_keeps_its_text`.

### Task 2: Interface and docs
The editor's text button and field; the stage column. Tests `ui_setlists::an_entrys_text_is_typed_in_the_editor`, `ui_setlists::stage_mode_shows_the_current_entrys_text`. User guide, persistence, spec as built.
