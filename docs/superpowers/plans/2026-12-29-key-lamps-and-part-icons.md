# Key lamps and part icons implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans.

**Goal:** Only keys with a state have a light window, and a part's tile
shows its sound's family from the first start.

**Architecture:** Action keys move from `widgets::button` to
`widgets::action`. The conductor publishes the preset each keyboard part
really plays; the tile and its ◀ ▶ read that.

**Tech Stack:** Rust, egui, egui_kittest.

**Spec:** `docs/superpowers/specs/2026-12-29-key-lamps-and-part-icons-design.md`

## Global Constraints

- `CLAUDE.md` rules; no new strings; `config.sound.keyboard` stays `None`
  for a default.

## Review Focus

- A chosen sound whose source is removed: the tile shows the default that
  plays instead (Task 2, conductor test).
- ◀ ▶ on a default sound steps from it, not from the list's end (Task 2).
- No sound library: the note icon and "none" stay (Task 2).
- State keys keep their dark window (Task 1).

### Task 1: No light window on action keys

**Files:** `crates/fk-app/src/ui/{status,song,stage,setlists}.rs`,
`crates/fk-app/src/ui/settings/{mod,audio,library,sound,controls,arranger}.rs`;
tests in `crates/fk-app/tests/it/ui_lamps.rs` (new, `mod` line in `main.rs`).

- [x] Failing tests: `has_lamp(&h, label)` looks for a `theme::LAMP_OFF`
  rectangle inside the key. False for Panic, the song's stop and bar
  keys, leaving the stage, a setlist entry's move and remove keys, the
  settings' Back and every tab's action keys; true for Main A, Sync stop,
  the song's Play and an unselected settings tab.
- [x] The 28 calls with a constant `Look::Plain` use `widgets::action`
  (the song's glyph keys, `icon_action`).
- [x] Tests pass; commit `fix(app): no light on keys without a state`.

### Task 2: The tile shows the sound that plays

**Files:** `crates/fk-engine/src/{snapshot,conductor}.rs`,
`crates/fk-app/src/ui/parts.rs`, tests in `fk-engine/tests/it/conductor.rs`
and `fk-app/tests/it/{ui_strips,screenshots}.rs`.

**Produces:** `AppSnapshot::keyboard_choices: [Option<SoundChoice>; 4]`.

- [x] Failing tests: the conductor publishes the default (program 0 and 48)
  with the configuration still `None`, the chosen one after a choice, and
  the default again once its source is removed; the tile shows
  "Piano · 1 / 2" and ▶ sends program 1 with nothing in the configuration.
- [x] `install_keyboard` stores `sources.choice(sound)`; `display_of` and
  `step_sound` read it. The screenshot scene sets it.
- [x] Tests pass; commit `fix(app): part icons on the first start`.

### Task 3: Verify and merge

- [ ] fmt, clippy, the whole suite; look at a screenshot set; docs that
  describe the snapshot or the keys; review; PR.
