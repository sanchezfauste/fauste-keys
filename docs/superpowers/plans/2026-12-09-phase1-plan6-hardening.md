# Phase 1 Hardening Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix the deferred findings of Phase 1's plans that a player would notice: stuck pedals and keys, state files that lose edits, a device that is declared lost while it starts, and two settings-screen surprises.

**Architecture:** No new crate or module. Each task fixes one crate's findings, test first, in the code that owns the behaviour: the input hub (`fk-control`), the config validation and the sound map (`fk-model`), the loaders (`fk-store`), the audio device watchdog and the render's panic (`fk-engine`), and the settings and picker (`fk-app`).

**Tech Stack:** Rust 2024 workspace as it stands; no dependency changes.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md`

Phase 1 plans: 1–5b done · 2b chord tables (waits for the format guide) · **6 hardening** (this).

## Global Constraints

- Rule 4: a new limit is a `Config` field with a documented default, a range in `Config::validate` and lenient loading.
- Rule 5: render code (`Render::panic`) never allocates, locks, logs or panics.
- Rule 6: no `unwrap`/`expect`/`panic` outside tests; `get` instead of indexing in `fk-model`, `fk-engine`, `fk-control`.
- Rule 9: state files degrade, never crash; a damaged file is quarantined, never overwritten by an older copy without a warning.
- UI strings: en-US and es-ES together.

## Review Focus

1. A port unplugged with the sustain, sostenuto or soft pedal down, or a bent pitch, leaves nothing stuck on its channel.
2. A note-off refused by a full render queue at port loss still reaches the render later.
3. A damaged `soundmap.json` gives the newest backup's map, not the default map, and the damaged file is kept aside.
4. A device that takes longer than the watchdog to deliver its first block is not declared lost.
5. Escape pressed to close an open combo popup in the settings leaves the settings open.

---

### Task 1: Input hub releases everything a lost port held

**Files:**
- Modify: `crates/fk-control/src/input.rs`, `crates/fk-control/src/ports.rs` (retry call in the rescan loop)
- Modify: `crates/fk-model/src/config.rs` (`validate`)
- Test: `crates/fk-control/tests/it/input.rs`, `crates/fk-model/tests/it/config.rs`

**Interfaces:**
- Produces: `InputHub::retry_pending(&self)`; `PortState` tracks per channel damper (64), sostenuto (66), soft (67) and a non-centre pitch bend.

- [ ] **Step 1: Failing tests**
  - `port_loss_releases_every_pedal_and_the_bend`: on port 0 send CC66=127, CC67=127 and a pitch bend away from centre on channel 2; `port_lost(0)`; the sink saw CC66=0, CC67=0 and the pitch bend at centre (8192) on channel 2, and nothing for channels the port did not touch.
  - `a_release_refused_by_a_full_queue_is_sent_later`: a sink that refuses its first call; hold key 60, `port_lost(0)`; `retry_pending()`; the sink has received NoteOff 60.
  - `hysteresis_stays_below_the_threshold` (fk-model): `switch_threshold = 10`, `switch_hysteresis = 30` → after `validate`, hysteresis is 9 and one warning names `controls.switch_hysteresis`.
- [ ] **Step 2: Run** `cargo test -p fk-control --test it input::` and `cargo test -p fk-model --test it config::hysteresis`. Expected: FAIL.
- [ ] **Step 3: Implement.** Releases the sink refuses go to a `pending: Mutex<Vec<MidiMessage>>`, retried (in order, stopping at the first refusal) at the start of `receive`, at `port_lost` and by `retry_pending`, which the port service calls each rescan round. `validate` clamps hysteresis to `threshold - 1` after both are clamped.
- [ ] **Step 4: Run** the same commands. Expected: PASS.
- [ ] **Step 5: Commit** `fix(control): a lost port releases every pedal, the bend and refused note-offs`.

### Task 2: State files fall back to their backups

**Files:**
- Modify: `crates/fk-store/src/config_io.rs`, `crates/fk-store/src/soundmap_io.rs`, `crates/fk-app/src/session.rs`, `crates/fk-app/src/services.rs`
- Test: `crates/fk-store/tests/it/config_io.rs`, `crates/fk-store/tests/it/soundmap_io.rs`

**Interfaces:**
- Produces: `load_sound_map(path: &Path, backups: usize) -> LoadedSoundMap` (with `source: LoadSource`).

- [ ] **Step 1: Failing tests**
  - `a_config_that_is_not_an_object_is_quarantined`: `config.json` holds `[1,2]` and backup 1 holds a valid config with `ui.scale = 1.5` → `source == Backup(1)`, `scale == 1.5`, `quarantined.is_some()`.
  - `a_damaged_sound_map_falls_back_to_its_newest_backup`: `soundmap.json` is `{` and backup 1 holds one entry → the map has that entry, `source == Backup(1)`, the damaged file is quarantined.
- [ ] **Step 2: Run** `cargo test -p fk-store --test it`. Expected: FAIL (compile error for the new signature counts).
- [ ] **Step 3: Implement.** Config `read` treats a non-object as unusable. The sound-map loader walks primary then backups like `load_config`; a newer-schema primary stops the walk as today. The session passes `limits.backup_count`. Services: the duplicate `save_map()` call goes; a failed save is logged once per revision (remember the failing revision, skip the retry until the revision changes).
- [ ] **Step 4: Run** `cargo test -p fk-store --test it` and `cargo test -p fk-app --test it session::`. Expected: PASS.
- [ ] **Step 5: Commit** `fix(store): a damaged sound map or a non-object config falls back to a backup`.

### Task 3: Audio start grace and the render's panic

**Files:**
- Modify: `crates/fk-model/src/config.rs` (`tuning.audio_start_grace_ms`, default 3000, range 100–30000), `crates/fk-engine/src/audio.rs`, `crates/fk-engine/src/render.rs`, `crates/fk-engine/src/conductor.rs` + `snapshot.rs` (`audio_devices: Arc<[AudioHost]>`)
- Test: `crates/fk-engine/tests/it/audio.rs`, `crates/fk-engine/tests/it/render.rs`

- [ ] **Step 1: Failing tests**
  - `a_slow_first_block_is_not_lost`: open a fake device that delivers no block; step at watchdog + 1 ms → still `Running`; step past the grace → `Lost`.
  - `panic_forgets_the_held_keys`: hold key 60 through the input queue, run a block, send `Request::Panic`, run a block → telemetry `keys_low` is 0.
  - The refused-rate test asserts the reason says "restart the app".
- [ ] **Step 2: Run** `cargo test -p fk-engine --test it`. Expected: FAIL.
- [ ] **Step 3: Implement.** Until the first block after `try_open`, the watchdog waits `audio_start_grace` instead of `watchdog`. `Render::panic` resets `held_keys`. Reword the refused-rate reason. `audio_devices` becomes `Arc<[AudioHost]>` (no per-publish clone).
- [ ] **Step 4: Run** `cargo test -p fk-engine --test it`. Expected: PASS.
- [ ] **Step 5: Commit** `fix(engine): a grace period for the first block, panic forgets held keys`.

### Task 4: Settings and picker

**Files:**
- Modify: `crates/fk-model/src/soundmap.rs` (`SoundMap::closest`), `crates/fk-app/src/ui/settings/mod.rs`, `crates/fk-app/src/ui/picker.rs`
- Test: `crates/fk-model/tests/it/soundmap.rs`, `crates/fk-app/tests/it/ui_settings.rs`

**Interfaces:**
- Produces: `SoundMap::closest(&self, msb: u8, lsb: u8, program: u8) -> Option<&MapEntry>`: the most specific entry that matches (program beats LSB), the first of equals.

- [ ] **Step 1: Failing tests**
  - `closest_prefers_program_then_lsb_then_the_first`: entries (msb 8, lsb None, program None, transpose 1), (8, None, Some(5), 2), (8, None, Some(5), 3) → `closest(8, 0, 5)` has transpose 2; `closest(8, 0, 6)` transpose 1.
  - `a_map_edit_keeps_the_adjustments_of_the_rule_in_effect`: the map holds (msb 8, lsb None, program Some(5), transpose -12); choosing a sound for bank 8·128+0, program 5 sends an exact entry with transpose -12.
  - `escape_closes_a_popup_not_the_settings`: open a combo in the settings, press Escape → the settings are still shown.
- [ ] **Step 2: Run** `cargo test -p fk-model --test it soundmap::` and `cargo test -p fk-app --test it ui_settings::`. Expected: FAIL.
- [ ] **Step 3: Implement.** `resolve` uses `closest`. The picker copies the adjustments from `closest`. The settings ignore Escape when a popup was open at the start of the frame.
- [ ] **Step 4: Run** the same commands. Expected: PASS.
- [ ] **Step 5: Commit** `fix(app): Escape closes a popup first; map edits keep the rule's adjustments`.

### Task 5: Docs

- [ ] Update `docs/technical/persistence.md` (sound-map backups, non-object config), `docs/user/settings.md` if the watchdog or Escape behaviour is described, `docs/technical/architecture.md` (`retry_pending`, start grace), the config reference for `tuning.audio_start_grace_ms`; run `docs-sync-checker`; commit `docs: phase 1 hardening`.
