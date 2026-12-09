# Registrations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Store the whole panel set-up (style, tempo, variation, keyboard sounds, split, transpose, effects) in numbered slots grouped in banks, and recall it at once from the screen, a computer key or a MIDI control.

**Architecture:** `fk-model` gets the `Registration` and `Bank` data types and their settings. `fk-store` reads and writes one JSON file per bank. The conductor owns the banks: it captures a registration from its own state, recalls one by sending the commands and transport requests it already has (honouring the freeze set), and publishes the banks in the snapshot. The services thread saves the banks when they change. The UI draws a registration bar under the section buttons.

**Tech Stack:** Rust, serde/serde_json, egui 0.37 + egui_kittest.

**Spec:** `docs/superpowers/specs/2026-12-09-phase2-stage-ready-design.md` §2.2, main spec `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` §3.6.

## Global Constraints

- Code, docs and commits in English; UI strings are Fluent messages in en-US and es-ES.
- No brand or product names; established music terms ("registration", "bank", "freeze").
- Every user-changeable limit is a `Config` field with a default, a range in `Config::validate` and lenient loading: `registration.slots_per_bank` default 8, 1..=16.
- Nothing runs on the audio callback that is new: recall reuses existing `RenderCommand`s.
- `unwrap`/`expect`/`panic` denied outside tests; `fk-model`, `fk-engine`, `fk-store` prefer `get`.
- The UI never blocks: bank files are written on the services thread.
- Bad bank files degrade (a slot that cannot be read is empty, with a log line); they never crash.
- Recall never starts or stops the style (rule 10).

## Review Focus

1. A bank file with one damaged slot: the other slots load; the damaged one is empty and a warning is logged.
2. Recalling a slot whose style file is gone: the rest of the registration is applied and the current style stays (a notice, not a crash).
3. Recalling while running: the style switches at the next bar line (R13) and the transport keeps running.
4. A frozen group: nothing of it changes on recall, while the other groups do.
5. `slots_per_bank` lowered below the slots a bank file holds: the extra slots are kept in the file, only hidden.

---

### Task 1: Registration types, settings and actions (`fk-model`)

**Files:**
- Create: `crates/fk-model/src/registration.rs`
- Modify: `crates/fk-model/src/lib.rs`, `crates/fk-model/src/config.rs`, `crates/fk-model/src/control.rs`, `crates/fk-app/src/ui/format.rs`, `crates/fk-app/locales/*/main.ftl`
- Test: `crates/fk-model/tests/it/registration.rs` (+ `mod` line)

**Interfaces:**
- Produces:
  - `pub enum FreezeGroup { Style, Sounds, Split, Transpose, Effects }` (serde, `ALL: [FreezeGroup; 5]`).
  - `pub struct PartSettings { pub sound: Option<SoundChoice>, pub volume: u8, pub octave: i8, pub on: bool }` (default: `None`, 100, 0, `true`).
  - `pub struct Registration { pub name: String, pub style: Option<String>, pub tempo: u32 /* BPM × 100 */, pub variation: Variation, pub sync_start: bool, pub sync_stop: bool, pub accompaniment: bool, pub transpose: i8, pub mutes: u8, pub parts: [PartSettings; 4], pub split_point: u8, pub left_chords: bool, pub chord_mode: ChordMode, pub reverb_type: ReverbType, pub chorus_type: ChorusType, pub eq_low_db: f32, pub eq_mid_db: f32, pub eq_high_db: f32 }` with `#[serde(default)]` and `pub fn sanitize(&mut self)` (tempo to `TEMPO_MIN..=TEMPO_MAX`, transpose −12..=12, octave −2..=2, volume ≤ 127, split ≤ 127, EQ −12..=12 and finite).
  - `pub struct Bank { pub name: String, pub slots: Vec<Option<Registration>> }`, `Bank::new(name)`.
  - `pub struct RegistrationConfig { pub slots_per_bank: u32, pub freeze: Vec<FreezeGroup> }` in `Config.registration` (defaults 8 and empty; validate 1..=16, duplicates dropped).
  - `ControlAction::{Registration(u8), NextBank, PreviousBank, StoreMode}`; `request()` returns `None` for all four.
  - Default shortcuts: `"1"`…`"8"` → `Registration(0..=7)`, `"PageUp"` → `PreviousBank`, `"PageDown"` → `NextBank`, `"M"` → `StoreMode`.
  - `format::bindable_actions()` adds `Registration(0..16)`, `PreviousBank`, `NextBank`, `StoreMode`; `action_name` keys `action-registration` (`$n`, 1-based), `action-next-bank`, `action-previous-bank`, `action-store-mode`.

- [ ] **Step 1: Write the failing tests** — `registration::defaults_and_round_trip` (a default `Registration` serialises and reads back equal; `{}` reads as the default), `registration::sanitize_clamps` (tempo 1 → `TEMPO_MIN`, transpose 40 → 12, octave −9 → −2, volume 200 → 127, EQ NaN → 0), `config::registration_settings_are_validated` (`slots_per_bank` 0 → 1 with a warning, 40 → 16 *(as built: clamped like every range)*, duplicate freeze groups dropped), `control::registration_actions_make_no_request`.
- [ ] **Step 2: Run them, watch them fail** — `cargo test -p fk-model --test it registration` → compile errors.
- [ ] **Step 3: Implement**, add the action names to `format.rs` and the strings to every locale.
- [ ] **Step 4: Run** `cargo test -p fk-model --test it` and `cargo test -p fk-app --test it` → PASS.
- [ ] **Step 5: Commit** `feat(model): registrations, banks and their actions`.

### Task 2: Bank files (`fk-store`)

**Files:**
- Create: `crates/fk-store/src/banks_io.rs`
- Modify: `crates/fk-store/src/lib.rs`, `crates/fk-store/src/paths.rs`
- Test: `crates/fk-store/tests/it/banks.rs`

**Interfaces:**
- Consumes: `Bank`, `Registration` (Task 1).
- Produces: `AppPaths::registrations_dir() -> PathBuf` (`<data>/registrations`); `pub fn bank_file_name(name: &str) -> String` (letters, digits, space, `-`, `_` kept, others `_`, trimmed, empty → `bank`, plus `.json`); `pub fn load_banks(dir: &Path, backups: usize) -> (Vec<Bank>, Vec<String>)` (every `*.json`, sorted by bank name; a slot that does not parse is `None` with a warning; a file that does not parse is set aside like the favourites file); `pub fn save_bank(dir: &Path, bank: &Bank, backups: usize) -> io::Result<()>` (atomic, `{"schema_version":1,"name":…,"slots":[…]}`).

- [ ] **Step 1: Write the failing tests** — `banks::save_and_load_round_trip`, `banks::a_damaged_slot_is_empty` (slot 1 is `"tempo": "fast"` text → `None`, slot 0 loads, one warning), `banks::a_damaged_file_is_set_aside`, `banks::file_names_are_safe` (`"Gig: 12/24"` → `"Gig_ 12_24.json"`, `""` → `"bank.json"`), `banks::missing_dir_is_no_banks`.
- [ ] **Step 2: Run, watch them fail.**
- [ ] **Step 3: Implement**, reusing `atomic.rs` (`write_atomic`, `backup_path`, `unused_sibling`).
- [ ] **Step 4: Run** `cargo test -p fk-store --test it` → PASS.
- [ ] **Step 5: Commit** `feat(store): read and write registration banks`.

### Task 3: Capture, recall and banks in the conductor (`fk-engine`)

**Files:**
- Modify: `crates/fk-engine/src/conductor.rs`, `crates/fk-engine/src/snapshot.rs`
- Test: `crates/fk-engine/tests/it/registrations.rs`

**Interfaces:**
- Consumes: Task 1 types and actions.
- Produces:
  - `Command::SetBanks(Vec<Bank>)` (start-up; an empty list becomes one empty bank named `Bank 1`), `Command::StoreRegistration { slot: usize, name: String }` (stores the current state in the selected bank and ends store mode), `Command::AddBank` (adds `Bank N`, the first unused N, and selects it).
  - `AppSnapshot.{octaves: [i8; 4], banks: Arc<Vec<Bank>>, bank: usize, memory: bool, banks_revision: u64}`; `banks_revision` grows on every store or added bank, never on `SetBanks`.
  - `Command::SetOctave` now remembers the octave.
  - Actions: `NextBank`/`PreviousBank` wrap around; `StoreMode` toggles store mode; `Registration(slot)` recalls, or in store mode stores with the loaded style's file stem as name (`Registration N` without a style). A slot at or beyond `slots_per_bank` does nothing (logged).
  - Recall (the freeze set from `config.registration.freeze`): **Style** group — the style (if `Some` and different from the loaded one, loaded with tempo and variation set once loaded, through `on_load`; if it is the loaded one, set at once), tempo, variation, part mutes. **Sounds** — each part's sound, volume, octave and on/off. **Split** — split point, left-hand chords, chord mode. **Transpose**. **Effects** — reverb, chorus, EQ. Sync start/stop and accompaniment are always recalled. A preview in progress ends without restoring. A style that fails to load leaves the current style and the rest applied.

- [ ] **Step 1: Write the failing tests** — in `registrations.rs`, with the `Rig`:
  - `store_then_recall_restores_state` (open style, tempo 140, variation B, transpose +2, octave Right 1 +1, volume Right 2 50, split 60, reverb Plate; store slot 0; change all; recall slot 0; snapshot and telemetry show the stored values; `banks_revision` grew by 1).
  - `recall_loads_the_stored_style_at_its_tempo` (store with R, open A, recall → R loaded, tempo and variation as stored).
  - `frozen_groups_are_not_recalled` (freeze `Style` and `Transpose` → style, tempo and transpose stay; sounds change).
  - `recall_while_running_keeps_running` (start, recall a slot with another style → still running after the load).
  - `recall_of_a_missing_style_applies_the_rest`.
  - `memory_then_action_stores_with_the_style_name`, `banks_wrap_and_add` (`NextBank` from the last goes to 0; `AddBank` names `Bank 2`), `empty_set_banks_gives_one_bank`, `slot_beyond_slots_per_bank_is_ignored`.
- [ ] **Step 2: Run, watch them fail** — `cargo test -p fk-engine --test it registrations` → compile errors.
- [ ] **Step 3: Implement** `capture(&self, name: String) -> Registration` and `recall(&mut self, reg: Registration)`; chord mode and effects through `set_config` on a modified copy; keyboard sounds by setting `config.sound.keyboard[i]` and `install_keyboard`.
- [ ] **Step 4: Run** `cargo test -p fk-engine --test it` → PASS.
- [ ] **Step 5: Commit** `feat(engine): store and recall registrations`.

### Task 4: Banks at start-up, saving, and the registration bar (`fk-app`)

**Files:**
- Create: `crates/fk-app/src/ui/registrations.rs`, `docs/user/registrations.md`
- Modify: `crates/fk-app/src/session.rs`, `crates/fk-app/src/services.rs`, `crates/fk-app/src/ui/app.rs`, `crates/fk-app/src/ui/settings/arranger.rs`, locales, docs (`docs/user/README.md`, `docs/user/settings.md`, `docs/user/getting-started.md`, `docs/technical/architecture.md`, `README.md`, specs)
- Test: `crates/fk-app/tests/it/session.rs`, `crates/fk-app/tests/it/ui_registrations.rs`

**Interfaces:**
- Consumes: Tasks 1–3.
- Produces: the session loads the banks from `registrations_dir()` and sends `SetBanks`; the services thread saves every bank with `save_bank` when `banks_revision` changes (logging a failure once per revision); `RegistrationBar` with `show(&mut self, ui, f)`: ◀ bank name ▶, `+` (AddBank), one button per slot (`slots_per_bank`: the stored name, or the slot number dimmed when empty), **Store** (store mode, lit while on), a **Freeze** menu with the five groups as checkboxes (a `SetConfig` with the new freeze set). In store mode a slot click opens a name window (prefilled with the loaded style's name) whose OK sends `StoreRegistration` and whose Cancel sends `SetStoreMode(false)`. Settings › Arranger gains "Registration slots per bank".

- [ ] **Step 1: Write the failing tests** — `session::banks_are_loaded_and_saved` (a bank file in the scratch home reaches the snapshot; a `StoreRegistration` writes the file); `ui_registrations::slot_click_recalls`, `ui_registrations::memory_then_slot_asks_a_name_and_stores` (name prefilled with the style name; OK sends `StoreRegistration { slot: 2, .. }`), `ui_registrations::freeze_menu_sets_config`, `ui_registrations::bank_arrows_send_actions`.
- [ ] **Step 2: Run, watch them fail.**
- [ ] **Step 3: Implement**; add strings to en-US and es-ES; write the user guide page and update the docs.
- [ ] **Step 4: Run the gate** (fmt, clippy, whole suite) → PASS.
- [ ] **Step 5: Commit** `feat(app): the registration bar`.
