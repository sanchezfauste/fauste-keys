# Setlists and Stage Mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Play a gig from an ordered list of registrations (a setlist) with a pedal, on a full-screen stage view with large targets.

**Architecture:** `fk-model` gets `Setlist` and its entries, the setlist and stage-mode actions, and `ui.stage_mode` plus `setlists.active` settings. `fk-store` reads and writes one JSON file per setlist, like the banks. The conductor owns the setlists next to the banks: navigation finds the entry's bank by name, selects it and recalls the slot (plan 2.2's recall). The UI adds a setlist line and editor window to the registration bar, and a stage screen drawn instead of the main screen while `ui.stage_mode` is on.

**Tech Stack:** Rust, serde/serde_json, egui 0.37 + egui_kittest.

**Spec:** `docs/superpowers/specs/2026-12-09-phase2-stage-ready-design.md` §2.3; main spec §3.6.

## Global Constraints

- English code and docs; Fluent strings in en-US and es-ES.
- No brand or product names, and no vendor marketing names for features.
- Every user-changeable value lives in `Config`, with a default and a range.
- Nothing new runs on the audio callback.
- No `unwrap`/`expect`/`panic` outside tests.
- The UI never blocks; setlist files are written on the services thread.
- A damaged setlist file degrades: an unreadable entry is dropped with a warning, and a damaged file is set aside.
- Navigation never starts or stops the style (rule 10).

## Review Focus

1. A setlist entry whose bank was renamed or deleted, or whose slot is empty, is shown greyed and skipped by Next/Previous, and selecting it does nothing.
2. Next at the last usable entry (and Previous at the first) stays put; it does not wrap round on stage.
3. A setlist file copied under another name, with the same setlist name, does not overwrite the original.
4. Stage mode survives a restart (it is a setting), and F11 leaves it; Escape stays Panic.
5. The active setlist is remembered by name across restarts, and falls back to the first one when that name is gone.

---

### Task 1: Setlist types, settings and actions (`fk-model`)

**Files:** create `crates/fk-model/src/setlist.rs`. Modify `lib.rs`, `config.rs`, `control.rs`, and in fk-app `format.rs` and the locales. Test: `crates/fk-model/tests/it/setlist.rs`.

**Produces:**
- `pub struct SetlistEntry { pub bank: String, pub slot: u8, pub note: String }` (serde default).
- `pub struct Setlist { pub name: String, pub entries: Vec<SetlistEntry>, #[serde(skip)] pub file: String, #[serde(skip)] pub revision: u64 }`, with `Setlist::new(name)` (`file` = `setlist_file_name(name)`, the same safe-name rule as `bank_file_name`).
- `Config.ui.stage_mode: bool` (default false).
- `Config.setlists: SetlistConfig { active: String }` (default empty = the first setlist).
- `ControlAction::{SetlistNext, SetlistPrevious, SetlistSelect(u8), StageMode}`, with no transport request. Default keys: `F11` → `StageMode`, `Period` → `SetlistNext`, `Comma` → `SetlistPrevious`.
- `bindable_actions` adds Next, Previous, `SetlistSelect(0..16)` and StageMode, with names `action-setlist-next`, `action-setlist-previous`, `action-setlist-select` (`$n`) and `action-stage-mode`.

- [ ] **Step 1: Write the failing tests.**
  - `setlist::round_trip_and_defaults`: `{}` reads as an empty setlist, and `file` is not written.
  - `setlist::file_names_are_safe`.
  - `setlist::actions_and_keys`: no request; F11, Period and Comma are bound.
  - `setlist::settings_defaults`.
- [ ] **Step 2: Run, watch fail.** **Step 3: Implement.** **Step 4: Run `fk-model` and `fk-app`.** **Step 5: Commit** `feat(model): setlists, stage mode and their actions`.

### Task 2: Setlist files (`fk-store`)

**Files:** create `crates/fk-store/src/setlists_io.rs`, sharing the file reading, the set-aside rule and the unique-name rule with `banks_io.rs`. Modify `paths.rs` (`setlists_dir()` = `<data>/setlists`). Test: `crates/fk-store/tests/it/setlists.rs`.

**Produces:**
- `load_setlists(dir, backups) -> (Vec<Setlist>, Vec<String>)`: sorted by name. An entry that does not parse is dropped with a warning; a second file with the same setlist name is renamed `Name (2)`.
- `save_setlist(dir, &Setlist, backups)`: writes `{"schema_version":1,"name","entries"}` to its own file.

- [ ] **Step 1: Write the failing tests.**
  - `setlists::round_trip`.
  - `setlists::a_bad_entry_is_dropped`.
  - `setlists::copies_keep_their_file`.
  - `setlists::missing_dir_is_none`.
- [ ] **Steps 2–5:** watch fail, implement, run, commit `feat(store): read and write setlists`.

### Task 3: Setlists and stage mode in the conductor (`fk-engine`)

**Files:** modify `conductor.rs` and `snapshot.rs`. Test: `crates/fk-engine/tests/it/setlists.rs`.

**Produces:**
- **Commands:**
  - `SetSetlists(Vec<Setlist>)`: at start. The active one is chosen by `config.setlists.active`, falling back to index 0. This is not counted as a change to save.
  - `AddSetlist`: named `Setlist N`, avoiding names and files already in use; it becomes the active one.
  - `EditSetlist(Setlist)`: replaces the active setlist's name, entries and note, keeping its file, and bumps its revision. The position is clamped to the new length.
  - `SelectSetlist(usize)`: sets the active setlist and `config.setlists.active`, and clears the position.
- **Snapshot:**
  - `setlists: Arc<Vec<Setlist>>`, `setlist: usize`, `setlist_entry: Option<usize>`, `setlists_revision: u64`;
  - `recalled: Option<(String, u8)>`: the bank name and slot last recalled, by any means.
- **Navigation:** an entry is usable when a bank with its name exists and its slot holds a registration.
  - `SetlistNext` goes to the next usable entry after the position (the first one when there is no position) and stays put at the end.
  - `SetlistPrevious` goes the other way; with no position it does nothing.
  - `SetlistSelect(n)` goes to entry n if it is usable.
  - Going to an entry selects its bank and recalls its slot.
- **Stage mode:** the `StageMode` action toggles `config.ui.stage_mode` and bumps the config revision.

- [ ] **Step 1: Write the failing tests.**
  - `next_and_previous_skip_unusable_and_stop_at_the_ends`.
  - `select_goes_to_an_entry_and_recalls_it`: the bank is selected, and tempo and the recalled pair are as stored.
  - `select_of_an_unusable_entry_does_nothing`.
  - `add_edit_select_setlists`: covers names, revision, active in config, and the position clamped.
  - `set_setlists_picks_the_active_by_name`.
  - `stage_mode_action_toggles_the_setting`.
- [ ] **Steps 2–5:** watch fail, implement, run, commit `feat(engine): setlist navigation and stage mode`.
- *As built:* the gate found a pre-existing shutdown race (commands sent just before `Session::shutdown` could be left unapplied); the run loop now does one more round on the stop flag, in its own commit.

### Task 4: Setlist editor, stage screen, start-up and saving (`fk-app`)

**Files:** create `crates/fk-app/src/ui/setlists.rs` (the setlist line and editor window) and `crates/fk-app/src/ui/stage.rs` (the stage screen). Modify `ui/app.rs`, `ui/registrations.rs` *(as built: untouched; `ui/app.rs` draws the setlist line under the bar)*, `session.rs`, `services.rs`, `ui/settings/interface.rs` (a stage mode switch), the locales and the docs (`docs/user/setlists.md` new, user README, getting-started keys, settings, architecture, persistence, README status, spec as-built). Test: `crates/fk-app/tests/it/ui_setlists.rs` and `session.rs`.

**Produces:**
- **Session and services:** the session loads `setlists/` and sends `SetSetlists`. The services thread saves each setlist whose revision moved.
- **Setlist line,** in the registration bar: the active setlist's name, ◀ entry ▶ (`SetlistPrevious` / `SetlistNext`), and **Setlists…**, which opens the editor.
- **Editor** (a window):
  - a setlist chooser (`SelectSetlist`) and **New setlist** (`AddSetlist`);
  - the name field;
  - one row per entry: bank, slot and registration name (greyed when unusable), a note field, and ↑ ↓ ✕;
  - **Add the current registration** (from `recalled`; disabled without one).
  - Every change sends `EditSetlist` with the edited copy. Notes and the name are sent when their field loses focus. *(As built, after review: `EditSetlist` became edits by file — `RenameSetlist`, `SetSetlistNote`, `MoveSetlistEntry`, `RemoveSetlistEntry`, `AddSetlistEntry` — so a same-frame tap cannot edit the wrong setlist or drop typed text.)*
  - Shortcuts are off while it is open.
- **Stage screen,** when `config.ui.stage_mode` is on:
  - the viewport is full screen, set once on entering and cleared on leaving;
  - the current song, large: the entry's note, else the registration name;
  - "Next:" with the next usable entry;
  - Start/Stop, Main A–D, Fill and Break buttons, each at least 64 px;
  - the chord, tempo and bar;
  - the setlist, with the current entry marked;
  - a **Leave stage mode** button (`Control(StageMode)`).

- [ ] **Step 1: Write the failing tests.**
  - `session::setlists_are_loaded_and_saved`.
  - `ui_setlists::add_current_registration_sends_edit`.
  - `ui_setlists::reorder_and_remove_send_edits`.
  - `ui_setlists::setlist_arrows_send_actions`.
  - `ui_setlists::stage_screen_shows_song_next_and_large_buttons`: Main A is at least 64 px high, and the main screen's style button is gone.
  - `ui_setlists::leave_stage_mode_button`.
- [ ] **Steps 2–4:** watch fail, implement, then run the gate.
- [ ] **Step 5:** commit `feat(app): setlist editor and stage screen`.
