# Full-keyboard chord mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Chords read from every held key, after a short window, in the `FullKeyboard` chord mode (R9).

**Architecture:** `fk-model` gets the rule: recognition in `FullKeyboard` needs three pitch classes, zones route every key to the right parts and to recognition, and a pure `ChordWindow` counts the window in frames. `fk-engine`'s keyboard arms the window on key-down and the render advances it each block. `fk-app` offers the mode and the window setting.

**Tech Stack:** Rust, egui, Fluent.

**Spec:** `docs/superpowers/specs/2026-12-10-phase5-musicality-design.md` §5.1 (R9).

## Global Constraints

- No allocation, lock or panic on the render (rule 5); `assert_no_alloc` wraps model rule tests.
- New config field with default, range in `Config::validate`, lenient load (rule 4).
- Every UI string in en-US and es-ES.
- `clippy::indexing_slicing` denied in `fk-model` and `fk-engine`.

## Review Focus

- A melody note played while a chord is held must not change the chord unless the whole set forms another chord of three or more pitch classes.
- Releasing all keys during a pending window must not later apply a chord.
- Switching chord mode while keys are held must not leave stuck notes (note-offs follow R3).
- Window 0 must still recognize in the same block.
- With the accompaniment off, full-keyboard mode must not feed recognition.

---

### Task 1: Model rules

**Files:** Modify `crates/fk-model/src/recognize.rs`, `crates/fk-model/src/zones.rs`, `crates/fk-model/src/config.rs`. Test `crates/fk-model/tests/it/recognize.rs`, `zones.rs`, `config.rs`.

**Interfaces — Produces:**
- `recognize(keys, ChordMode::FullKeyboard, bass_inversion)`: `NoChange` below three pitch classes, else as `Fingered` (with bass inversion).
- `pub struct ChordWindow` (`Default`, `Copy`): `arm(&mut self, frames: u32)`, `cancel(&mut self)`, `advance(&mut self, frames: u32) -> bool` (true once, when the armed window has elapsed), `pending(&self) -> bool`.
- `ZoneSettings.full_keyboard: bool` (default false): with `accompaniment` on, every key routes to `enabled.right()` and feeds chords.
- `ArrangerConfig.full_keyboard_window_ms: u16`, default 50, clamped 0..=500.

- [ ] Tests: `r9_full_keyboard_needs_three_pitch_classes` (C-E → NoChange; C-E-G spread over octaves 2–5 → C major; C-E-G-B♭ → C7), `r9_full_keyboard_bass_inversion` (E2 + C-G-C → C/E), `r9_window_counts_frames` (arm 100: advance 60 false, advance 40 true, advance 10 false), `r9_window_restarts_on_key_down`, `r9_window_cancel`, `r9_window_zero_fires_on_next_advance` (arm 0; advance 0 → true), `r9_full_keyboard_routes_every_key_to_right_and_chords`, `r9_full_keyboard_without_accompaniment_splits`, config default and clamp.
- [ ] Watch them fail; implement; pass; commit `feat(model): full-keyboard chord rules`.

### Task 2: Engine

**Files:** Modify `crates/fk-engine/src/keyboard.rs`, `crates/fk-engine/src/render.rs`. Test `crates/fk-engine/tests/it/` (the keyboard/arranger test file that drives chords).

**Interfaces — Consumes:** Task 1. **Produces:** `Context.window_frames: u32`; `Keyboard::tick(&mut self, frames: u32, ctx: &Context) -> KeyNews`.

- In `press`, route with `zones.full_keyboard = chord_mode == FullKeyboard`.
- In `chord_zone`, in `FullKeyboard`: a growing key set arms the window (no immediate recognition); an empty set cancels it.
- The render calls `tick(frames)` after `drain_input` and before the sequencer renders; a changed chord goes through `chord_news`.
- [ ] Tests: `full_keyboard_chord_follows_both_hands` (keys C2, E4, G5 held, a block past 50 ms → chord C), `full_keyboard_melody_note_keeps_chord` (C-E-G held, then D6 → still C... D added gives C(9) → spec: matched as fingered; use F#6 which forms no chord → C stays), `full_keyboard_waits_for_the_window` (chord not changed in a block shorter than the window), `full_keyboard_release_cancels`.
- [ ] Fail, implement, pass, commit `feat(engine): full-keyboard chord mode`.

### Task 3: UI and docs

**Files:** `crates/fk-app/src/ui/settings/arranger.rs`, `settings/mod.rs`, locales en-US and es-ES, `docs/user/` arranger page, `docs/technical/persistence.md`, README if it lists chord modes.

- Mode selector lists Full keyboard (`chord-mode-full` = "Full keyboard" / "Teclado completo"); a "Recognition window (ms)" number (`settings-full-keyboard-window` = "Full-keyboard window (ms)" / "Ventana de teclado completo (ms)") shown when the mode is Full keyboard.
- [ ] UI test: the selector offers three modes. Commit `feat(app): full-keyboard chord mode setting`.
