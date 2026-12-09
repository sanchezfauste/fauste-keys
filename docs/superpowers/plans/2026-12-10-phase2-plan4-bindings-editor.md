# Bindings Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Settings › Controls tab that lists every bindable action with
its MIDI control and computer key, each learnable, removable and
resettable, asking before taking a control or key from another action.

**Architecture:** The assignment rules are pure functions in
`fk-model::control` (one control and one key per action, one action per
control and per key). The conductor owns both lists (`SetBindings`, a new
`SetShortcuts`) and, when a learned MIDI control belongs to another
action, holds it as an offer in the snapshot until the UI confirms or
drops it. Key learning happens in the UI, which reads the next key press.

**Tech Stack:** Rust, egui 0.37 (kittest tests), Fluent.

**Spec:** `docs/superpowers/specs/2026-12-09-phase2-stage-ready-design.md`
§2.4, with the main spec §4.6 (bindings, pedals as switches).

## Global Constraints

- No product or brand names anywhere (CLAUDE.md rule 2).
- Every new UI string goes into `en-US` and `es-ES` `main.ftl`.
- No `unwrap`/`expect`/`panic` outside tests; the UI never blocks.
- Pedals keep their switch semantics (threshold, hysteresis, debounce),
  which stay `Config` fields with their ranges.

## Review Focus

1. Learning a control or key already used by another action asks first;
   choosing Keep leaves both lists unchanged.
2. Escape while learning a key cancels the learning and is not bound;
   modifier chords (Ctrl, Alt, Command) are never learned.
3. Reset of an action whose default control or key now belongs to
   another action asks too, and Restore all defaults resets both lists.
4. A Settings edit made from an older snapshot never undoes a learned
   control or key (`SetConfig` keeps the conductor-owned lists).
5. Leaving the Controls tab or Settings while learning cancels the
   learning (no binding lands later by surprise).

---

### Task 1: Assignment rules, shortcuts in the conductor, learn offers

**Files:**
- Modify: `crates/fk-model/src/control.rs`, `crates/fk-model/src/config.rs` (doc comment of `shortcuts`)
- Modify: `crates/fk-engine/src/conductor.rs`
- Test: `crates/fk-model/tests/it/control.rs`, `crates/fk-engine/tests/it/bindings.rs` (new, with `mod bindings;`)

**Interfaces:**
- Produces in `fk_model::control`:
  - `pub fn control_owner(bindings: &[Binding], source: &ControlSource, action: ControlAction) -> Option<ControlAction>`: another action bound to `source`.
  - `pub fn bind_control(bindings: &mut Vec<Binding>, b: Binding)`: removes `b.action`'s binding and `b.source`'s binding, then pushes `b`.
  - `pub fn key_owner(shortcuts: &[Shortcut], key: &str, action: ControlAction) -> Option<ControlAction>` and `pub fn bind_key(shortcuts: &mut Vec<Shortcut>, s: Shortcut)`: the same for keys.
  - `pub fn default_control(action) -> Option<ControlSource>`, `pub fn default_key(action) -> Option<String>`: from the default lists.
- Produces in `fk_engine::conductor`:
  - `Command::SetShortcuts(Vec<Shortcut>)`.
  - `Command::ConfirmLearn(bool)`: applies (true) or drops the offer.
  - `Snapshot::learn_offer: Option<(Binding, ControlAction)>`: a learned control and the action that has it now.
  - `set_config` keeps `controls.shortcuts` from the conductor, like `bindings`.

- [ ] **Step 1: Write the failing tests**
  - model: `bind_control_moves_a_control_between_actions`, `bind_key_keeps_one_key_per_action`, `owners_ignore_the_action_itself`, `defaults_per_action` (`default_key(StageMode) == Some("F11")`, `default_control(StartStop)` is CC 66, `default_key(Fill) == Some("F5")`, `default_control(Fill) == None`).
  - engine: `learning_a_free_control_binds_it`, `learning_a_used_control_waits_for_confirmation` (offer published, bindings unchanged; `ConfirmLearn(true)` moves it; a second learn then `ConfirmLearn(false)` leaves the lists unchanged), `cancel_learn_drops_the_offer`, `set_shortcuts_is_kept_by_set_config`.
- [ ] **Step 2: Run them, watch them fail** (`cargo test -p fk-model --test it control`, `cargo test -p fk-engine --test it bindings`).
- [ ] **Step 3: Implement**; the conductor's `Learned` uses `control_owner`/`bind_control`; `Learn(None)` clears the offer.
- [ ] **Step 4: Run them, watch them pass.**
- [ ] **Step 5: Commit** `feat(engine): shortcuts and learn offers for the bindings editor`.

### Task 2: Settings › Controls

**Files:**
- Create: `crates/fk-app/src/ui/settings/controls.rs`
- Modify: `crates/fk-app/src/ui/settings/mod.rs` (new tab `Controls` after `Midi`; leaving Settings or the tab cancels learning), `crates/fk-app/src/ui/settings/midi.rs` (its bindings section moves out), `crates/fk-app/locales/*/main.ftl`
- Test: `crates/fk-app/tests/it/ui_controls.rs` (new); existing binding tests in `ui_settings.rs` move to it
- Docs: `docs/user/settings.md`, `docs/user/getting-started.md`, `docs/technical/architecture.md`, `docs/technical/persistence.md`, spec §2.4 as built, `README.md` status

**Interfaces:**
- Consumes: Task 1's functions and commands; `format::bindable_actions`, `action_name`, `source_name`.

The tab shows, at the top, the pedal fields **Switch threshold**
(1..=127), **Switch hysteresis** (0..=32) and **Debounce (ms)**
(0..=500) through `edit_config`; then one row per bindable action:
the action, its control or "–", **Learn** / remove, its key or "–",
**Learn** / remove, and **Reset**; at the end **Restore all defaults**
(both lists). Labels (for tests and screen readers):
"Learn a control for { $action }", "Remove the control of { $action }",
"Learn a key for { $action }", "Remove the key of { $action }",
"Reset { $action }".

Key learning: the next key press without Ctrl, Alt or Command; Escape
cancels. A key or reset that would take a control or key from another
action opens a window "{ $what } is used by { $other }. Move it to
{ $action }?" with **Move** and **Keep**; the conductor's `learn_offer`
opens the same window, answered with `ConfirmLearn`.

- [ ] **Step 1: Write the failing tests** in `ui_controls.rs`:
  `rows_show_control_and_key`, `learn_a_key_sets_it`,
  `learning_a_used_key_asks_and_keep_changes_nothing`,
  `escape_cancels_key_learning`, `learn_offer_asks_and_move_confirms`,
  `remove_and_reset_send_lists`, `reset_of_a_taken_default_asks`,
  `restore_all_resets_both_lists`, `pedal_fields_edit_config`,
  `leaving_the_tab_cancels_learning`.
- [ ] **Step 2: Run them, watch them fail.**
- [ ] **Step 3: Implement** the tab and the move window; strings in en-US and es-ES.
- [ ] **Step 4: Run the whole gate.**
- [ ] **Step 5: Docs**, then commit `feat(app): bindings editor in Settings › Controls`.
