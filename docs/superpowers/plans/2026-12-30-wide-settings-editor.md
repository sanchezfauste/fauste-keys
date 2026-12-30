# Wide settings and style editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** the settings and the style editor use the whole window.

**Architecture:** a small `ui/cards.rs` lays titled cards out in columns and
is used by every settings tab; the bindings table is drawn in slices, one
per column. `ui/editor.rs` splits its body in two scrolling sides, and
`ui/grid.rs` takes the size it is given.

**Tech Stack:** egui, egui_kittest, Fluent.

**Spec:** `docs/superpowers/specs/2026-12-30-wide-settings-editor-design.md`

## Global Constraints

- Cards: up to 3 columns, at least 420 points each. Bindings: at least 500.
- Editor: two sides from 1000 points; grid at least 25 keys; a quarter note
  at least 24 points at zoom 1.
- New strings in `en-US` and `es-ES`. Accessible names do not change.
- No change of behaviour, commands or configuration.

## Review Focus

- A long translation in a narrow card: nothing overlaps or leaves the card.
- A window at its minimum (960 × 640) or scaled up: one column, all reachable.
- Every microphone option on: its card grows and the tab scrolls.
- Opening the transposition rules: the grid gives way, the rules are reachable.
- Delete pressed while recording: no note is removed.

### Task 1: settings in cards

**Files:** create `ui/cards.rs`; modify `ui/settings/*.rs`, locales; test `tests/it/ui_settings.rs`

**Interfaces:** produces
`cards::columns(width: f32, min: f32, max: usize) -> usize` and
`cards::show(ui, titles: &[String], add: impl FnMut(&mut Ui, usize))`.

- [x] Unit tests of `columns`: 400 → 1, 852 → 2, 1284 → 3, 4000 → 3.
- [x] UI tests: at 1600 × 870 the Arranger tab has "Chord mode" and "Bass
  inversion" in different columns and everything above the status bar; no
  caption meets its control at 960 × 640 in Spanish; the last binding of
  Controls starts to the right of the first.
- [x] See them fail, implement, see them pass, commit.

### Task 2: editor sides and grid

**Files:** modify `ui/editor.rs`, `ui/grid.rs`, locales; test `tests/it/ui_editor.rs`

- [x] UI tests: at 1600 × 870 the grid is right of the parts, whole, over
  half the window wide and over 25 keys high; stacked at 960; the sound
  panel follows the chosen part; opening the rules keeps the grid at 25
  keys or more; Delete while recording sends nothing.
- [x] Take the grid's geometry in the tests from its rectangle.
- [x] See them fail, implement, see them pass, commit.

### Task 3: documents, look, review

- [x] `docs/technical/ui.md`, `docs/user/style-editor.md`,
  `docs/user/settings.md` (`docs/i18n/es` in its own pull request, before
  the release).
- [x] Render every tab and the editor at 960×640, 1280×800, 1366×728,
  1920×1040 and 3440×1400 in Spanish and look at them.
- [ ] Gate, docs-sync and code review, pull request, merge, release.
