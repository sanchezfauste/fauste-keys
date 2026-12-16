# Part mixer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A mixing-desk fader on every style part and song channel. Each fader shows the file's own volume, can override it, is remembered per file and stored in registrations, can be reset, and can be driven by MIDI controls.

**Architecture:** `fk-model` gains `mixer.rs`. It holds the pure override rule (`ChannelMix`, used by the render) and the per-file memory (`MixMemory`, used by the conductor). The render applies overrides at its single output point (`Output::emit`), for the accompaniment and song groups, and publishes the shown volumes through telemetry. The conductor keeps the overrides, applies the remembered ones whenever a style or song loads, and saves the memory through the services thread, as it does for the banks. The UI gets one fader widget, used in the parts band and in the song strip.

**Tech Stack:** Rust, egui, serde_json, rtrb (render queues).

**Spec:** `docs/superpowers/specs/2026-12-16-part-mixer-design.md` (read it first).

## Global Constraints

- Volumes are 0–127 (CC7). Before a file sends CC7, the shown volume is 100.
- Style part `p` (0–7) is channel `8 + p` of the accompaniment group (`fk_engine::ACCOMPANIMENT`). Song channel `c` (0–15) is channel `c` of `fk_engine::SONG`.
- Overrides replace CC7 only; CC11 passes unchanged.
- Mute and the fader are independent.
- `mixer.remembered_files`: default 1000, range 0..=100_000, 0 turns the memory off. `tuning.mix_save_delay_ms`: default 1000, range 100..=10_000.
- Real-time rule 5: nothing the render runs allocates, locks or logs. `assert_no_alloc` covers the new render paths.
- CLAUDE.md rules 1–11 (English, no brand names, config fields, lenient loading, `get` over indexing, every locale file).
- New rules are numbered R69–R71; their tests are named `r69_…`, `r70_…`, `r71_…`.

## Review Focus

- A style that sends CC7 on a part in every section's set-up while that part is overridden: the volume stays at the override and the fader does not jump. (Task 2 test `r69_file_volume_after_override_is_replaced`; Task 4 test `an_override_holds_across_sections`.)
- Recalling a registration saved before this feature, which has no mix fields: the file's remembered mix must stay. (Task 5 test `an_old_registration_keeps_the_remembered_mix`.)
- A style preview from the library, then going back: the previous style's overrides come back. (Task 4 test `ending_a_preview_restores_the_overrides`.)
- `mixes.json` holding wrong types, volumes over 127, the wrong count or duplicate paths: bad entries are dropped or clamped, and the file never crashes the load. (Task 3 tests.)
- A MIDI fader moved continuously: the file is written once after it rests, not once per message. (Task 4 test `a_controller_gesture_saves_once`.)

---

### Task 1: Rules R69–R71 in the spec

**Files:**
- Modify: `docs/superpowers/specs/2026-12-16-part-mixer-design.md` (add a "Rules" section)
- Modify: `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` §3.6 (registrations capture the style's and song's part volumes), §4.2 (the last line: every accompaniment and song channel has a volume override), §4.6 (the new continuous actions), §5.3 (`mixes.json`), §6.2 (the sketch: faders under the style parts, Reset)

- [ ] **Step 1:** Add the rules:
  - **R69** While a channel of the accompaniment or song group has an override, every CC7 the file sends on it is replaced by the override. The file's value is still recorded as the channel's file volume. Clearing the override sends the recorded file volume.
  - **R70** The mix memory keeps, per file path, the overrides that are set. A file whose overrides are all cleared is forgotten. Reading or writing an entry makes it the most recent. Past `mixer.remembered_files` entries, the least recent is dropped; at 0 nothing is kept.
  - **R71** A registration stores the overrides of the style and, when the song is in front, of the song. Recalling it under the Style group makes them the remembered mix of those files, and applies them if the file is already loaded. A registration without mix fields leaves the memory alone.
- [ ] **Step 2: Commit** `docs(docs): part mixer rules and spec sections`

### Task 2: `fk-model::mixer` — the override rule, the memory, the config fields

**Files:**
- Create: `crates/fk-model/src/mixer.rs`, `crates/fk-model/tests/it/mixer.rs` (+ `mod mixer;` in `tests/it/main.rs`, `pub mod mixer;` in `src/lib.rs`)
- Modify: `crates/fk-model/src/config.rs` (`MixerConfig`, `Config::mixer`, `Tuning::mix_save_delay_ms`, `validate`), `crates/fk-model/tests/it/config.rs`

**Interfaces (produces):**
```rust
pub const FILE_DEFAULT_VOLUME: u8 = 100;
pub const STYLE_PARTS: usize = 8;
pub const SONG_CHANNELS: usize = 16;

/// The volumes of one channel group's 16 channels: what the file set and the user's overrides. Allocation-free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelMix { /* file: [u8; 16], over: [Option<u8>; 16] */ }
impl Default for ChannelMix // file volumes 100, no overrides
impl ChannelMix {
    /// R69: the file sent CC7 `value` on `ch`; returns the value to play.
    pub fn file_volume(&mut self, ch: u8, value: u8) -> u8;
    /// Sets or clears the override (clamped to 127); returns the value to play now.
    pub fn set_override(&mut self, ch: u8, value: Option<u8>) -> u8;
    /// The volume the fader shows: the override, else the file's.
    pub fn shown(&self, ch: u8) -> u8;
    /// A new file: every file volume back to FILE_DEFAULT_VOLUME (overrides untouched).
    pub fn new_file(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MixTarget { Style(u8), Song(u8) }

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MixMemory { /* entries, least recent first */ }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MixEntry { pub path: String, pub volumes: Vec<Option<u8>> }
impl MixMemory {
    pub fn from_entries(entries: Vec<MixEntry>, limit: usize) -> MixMemory; // keeps the last `limit`, drops duplicates keeping the later one
    pub fn entries(&self) -> &[MixEntry];
    /// The remembered overrides of `path`, made the most recent.
    pub fn recall(&mut self, path: &str) -> Option<Vec<Option<u8>>>;
    /// R70.
    pub fn remember(&mut self, path: &str, volumes: &[Option<u8>], limit: usize);
}
```
`MixerConfig { remembered_files: u32 }` (default 1000). `Tuning::mix_save_delay_ms: u32` (default 1000).

- [ ] **Step 1: Write the failing tests** in `tests/it/mixer.rs`:
  - `r69_file_volume_passes_without_override`: `m.file_volume(8, 90) == 90`, `m.shown(8) == 90`.
  - `r69_file_volume_after_override_is_replaced`: `set_override(8, Some(40)) == 40`; then `file_volume(8, 110) == 40`; `shown(8) == 40`; `set_override(8, None) == 110`.
  - `r69_shown_starts_at_the_general_midi_default`: `ChannelMix::default().shown(3) == 100`; after `file_volume(3, 70)` then `new_file()`, `shown(3) == 100`.
  - `r69_out_of_range_is_harmless`: `set_override(16, Some(5))` returns 100 and changes nothing; `set_override(2, Some(200))` returns 127.
  - `r70_a_file_with_no_override_is_forgotten`: `remember("a", &[None; 8], 10)` leaves `entries()` empty; `remember("a", &[Some(1)], 10)` then `remember("a", &[None], 10)` leaves it empty.
  - `r70_the_least_recent_goes_first`: remember a, b, c with limit 2 → paths `["b", "c"]`; `recall("b")` → order `["c", "b"]`.
  - `r70_limit_zero_keeps_nothing`.
  - `from_entries_keeps_the_later_duplicate_and_the_limit`.
  - In `tests/it/config.rs`: `mixer_limits_are_validated`: `remembered_files = 200_000` becomes 100_000 with a warning on `mixer.remembered_files`; `mix_save_delay_ms = 5` becomes 100.
- [ ] **Step 2: Run** `cargo test -p fk-model --test it mixer` — fails to compile.
- [ ] **Step 3: Implement** the types above. `ChannelMix` holds fixed arrays and uses `get`/`get_mut`. Add the config fields with doc comments in the file's style (`Default X; a..=b.`) and their clamps in `validate`.
- [ ] **Step 4: Run** `cargo test -p fk-model --test it` — PASS.
- [ ] **Step 5: Commit** `feat(model): part mixer rules and memory (R69, R70)`

### Task 3: `fk-store` — `mixes.json`

**Files:**
- Create: `crates/fk-store/src/mixes_io.rs`, `crates/fk-store/tests/it/mixes.rs` (+ mod line)
- Modify: `crates/fk-store/src/lib.rs` (re-export), `crates/fk-store/src/paths.rs` (`pub fn mixes_file(&self) -> PathBuf` → `<data>/mixes.json`), `docs/technical/persistence.md`

**Interfaces (produces):**
- `pub fn load_mixes(path: &Path, backups: usize, limit: usize) -> (MixMemory, Vec<String>)`: never fails. Same shape as `load_favourites`: damaged primary set aside, backups tried.
- `pub fn save_mixes(path: &Path, mixes: &MixMemory, backups: usize) -> io::Result<()>`: atomic, rotating backups like `save_favourites`.
- Layout: `{"schema_version": 1, "files": [{"path": "...", "volumes": [null, 90, ...]}, ...]}`, least recent first.

- [ ] **Step 1: Failing tests:** `mixes_round_trip` (two entries, order kept); `a_missing_file_is_an_empty_memory`; `bad_entries_are_dropped_with_a_warning` (a non-string path, volumes not an array, a volume `"x"` → that entry dropped; volume 300 → clamped to 127 with a warning; an entry with 0 or more than 16 volumes dropped); `a_damaged_file_falls_back_to_its_backup`; `a_newer_schema_is_read_but_not_overwritten`, if `favourites_io` does that (mirror whatever it does, and state that in the test name).
- [ ] **Step 2: Run** `cargo test -p fk-store --test it mixes` — fails.
- [ ] **Step 3: Implement**, reusing `atomic::{write_atomic, backup_path, unused_sibling}` the way `favourites_io.rs` does.
- [ ] **Step 4: Run**: PASS. Document the file in `docs/technical/persistence.md`.
- [ ] **Step 5: Commit** `feat(store): mixes.json, the part mixer's memory per file`

### Task 4: The engine — render overrides, telemetry, conductor, saving

**Files:**
- Modify: `crates/fk-engine/src/command.rs` (`RenderCommand::SetMixVolume { group: u8, channel: u8, value: Option<u8> }`)
- Modify: `crates/fk-engine/src/output.rs` (`mixes: [ChannelMix; GROUPS]`; in `emit`, before `adjust`, for `group != KEYBOARD`, a CC7 goes through `ChannelMix::file_volume`, and MIDI out still gets the message as played; a new `pub fn set_mix(&mut self, frame: usize, group: usize, ch: u8, value: Option<u8>)` sends the returned CC7 straight to the synth, not through the file path; `pub fn shown_volume(&self, group, ch) -> u8`; on `LoadStyle` / `LoadSong` the render calls `new_file()` on that group)
- Modify: `crates/fk-engine/src/render.rs` (apply the command; publish telemetry once per block)
- Modify: `crates/fk-engine/src/telemetry.rs` (`style_volumes: AtomicU64` (byte p = part p), `song_volumes_low` / `song_volumes_high: AtomicU64` (byte c of channels 0–7 / 8–15); getters `pub fn style_volume(&self, p: u8) -> u8`, `pub fn song_volume(&self, c: u8) -> u8`)
- Modify: `crates/fk-engine/src/conductor.rs`, `crates/fk-engine/src/snapshot.rs`
- Test: `crates/fk-engine/tests/it/mixer.rs` (+ mod line)

**Interfaces:**
- Consumes: Task 2's `ChannelMix`, `MixMemory`, `MixTarget`.
- Produces:
  - `Command::SetMixVolume { target: MixTarget, value: Option<u8> }` (`None` clears it)
  - `Command::ResetMix { song: bool }`
  - `Command::SetMixes(MixMemory)` (start-up, like `SetBanks`)
  - `AppSnapshot.style_overrides: [Option<u8>; 8]`, `AppSnapshot.song_overrides: [Option<u8>; 16]`, `AppSnapshot.mixes: Arc<MixMemory>`, `AppSnapshot.mixes_revision: u64`

Conductor behaviour:
- It keeps `style_overrides`, `song_overrides`, `mixes`, and `mix_dirty_at: Option<Instant>`.
- `SetMixVolume`: store the value, send the render command, `remember` the current overrides for the loaded file's path (when a style or song is loaded), and set `mix_dirty_at = now`.
- In `step(now)`: once `mix_dirty_at` is at least `tuning.mix_save_delay_ms` old, `mixes_revision += 1` and publish a new `Arc`.
- Style loaded (in `loaded`, `Ok(style)`, after `LoadStyle` is sent): `recall` its path and send all 8 overrides (`None` where there are none). Song loaded (in `song_loaded`): the same with 16.
- `ResetMix`: all `None`, send, `remember` (which forgets the file), and mark dirty.
- `ControlEvent::Value(StyleVolume(p), v)` → `SetMixVolume(Style(p), Some(v))`; `SongVolume(c)` likewise; `PartVolume(i)` → `set_part_volume(part i, v)` (Task 5 adds the actions; this task matches on them once they exist, so order Task 5 before this step or add the match there).

- [ ] **Step 1: Failing tests** (Offline rig, as `tests/it/conductor.rs` does):
  - `an_override_reaches_the_synth_and_the_fader`: load a fixture style with set-up CC7 = 90 on part 2 → `telemetry.style_volume(2) == 90`; `SetMixVolume(Style(2), Some(40))` → `style_volume(2) == 40`, and the snapshot's `style_overrides[2] == Some(40)`.
  - `an_override_holds_across_sections`: a fixture whose Main B set-up sends CC7 110 on part 2; after the switch to B, `style_volume(2)` is still 40.
  - `clearing_gives_back_the_files_volume`: `SetMixVolume(Style(2), None)` → 110 (or 90, whichever the file sent last).
  - `a_style_brings_back_its_mix`: override on style A, load B (no overrides; 90 shown), load A again → 40.
  - `ending_a_preview_restores_the_overrides`.
  - `a_song_channel_override`: the same for a song fixture's channel 3.
  - `reset_forgets_the_file`: after `ResetMix { song: false }`, `snapshot.mixes.entries()` has no entry for the style.
  - `a_controller_gesture_saves_once`: 20 `Value(StyleVolume(1), v)` events within 200 ms, then `step` past the delay → `mixes_revision` rose by exactly 1.
  - The existing `assert_no_alloc` render tests cover `emit`; add one with an override set and a style playing.
- [ ] **Step 2: Run** `cargo test -p fk-engine --test it mixer` — fails.
- [ ] **Step 3: Implement** as described. While the style editor owns the style (`self.editor.is_some()`), overrides are kept but not re-applied on editor reloads (leave a comment).
- [ ] **Step 4: Run** `cargo test -p fk-engine --test it` — PASS. Dispatch the `rt-safety-reviewer` agent on the `output.rs` and `render.rs` diff; fix what it finds.
- [ ] **Step 5: Commit** `feat(engine): per-part volume overrides on the style and song groups (R69)`

### Task 5: Registrations and MIDI-controlled faders

**Files:**
- Modify: `crates/fk-model/src/registration.rs` (`style_volumes: Option<[Option<u8>; 8]>`, `song_volumes: Option<[Option<u8>; 16]>`, both `None` by default; `sanitize` clamps to 127)
- Modify: `crates/fk-model/src/control.rs` (`PartVolume(u8)` (keyboard part index 0–3), `StyleVolume(u8)`, `SongVolume(u8)`; `is_continuous` true for them; `request` → `None`)
- Modify: `crates/fk-engine/src/conductor.rs` (`capture`: `style_volumes: Some(self.style_overrides)`, `song_volumes: song_front.then_some(self.song_overrides)`; `recall` under `style`: for each `Some(v)`, `mixes.remember(path, &v, limit)` for the registration's style and song paths (or the loaded ones when the registration keeps them), then apply directly if that file is already loaded; mark dirty)
- Modify: `crates/fk-app/src/ui/format.rs` (`action_name` and `bindable_actions`: after the drawbars, `PartVolume` for Right 1, Right 2, Left; `StyleVolume(0..8)`; `SongVolume(0..16)`)
- Modify: locales (`action-part-volume = { $part } volume`, `action-style-volume = Style { $part } volume`, `action-song-volume = Song channel { $ch } volume`, in en-US and es-ES)
- Test: `crates/fk-model/tests/it/registration.rs`, `crates/fk-model/tests/it/control.rs`, `crates/fk-engine/tests/it/registrations.rs`, `crates/fk-app/tests/it/i18n.rs`

- [ ] **Step 1: Failing tests:**
  - `r71_a_registration_restores_the_mix` (engine): override part 2 = 40, store slot 0, reset the mix, recall slot 0 → `style_volume(2) == 40` and the memory has the style.
  - `an_old_registration_keeps_the_remembered_mix` (engine): a registration with `style_volumes: None`; override part 2, recall it → still 40.
  - `r71_a_frozen_style_group_leaves_the_mix` (engine).
  - `old_registrations_load_without_a_mix` (model): JSON without the fields deserialises to `None`; a volume of 200 sanitises to 127.
  - `volume_actions_are_continuous` (model).
  - `every_bindable_action_has_a_name` already exists in `i18n.rs`; make sure it covers the new actions, and add `action_name(&en, A::StyleVolume(2)) == "Style Bass volume"`.
- [ ] **Step 2: Run** them; they fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` — PASS.
- [ ] **Step 5: Commit** `feat(engine): registrations keep the part mix, and MIDI controls move the faders (R71)`

### Task 6: Start-up and saving in the app

**Files:**
- Modify: `crates/fk-app/src/session.rs` (`load_mixes(&paths.mixes_file(), backups, config.mixer.remembered_files)`; warnings logged as the favourites' are; `Command::SetMixes`)
- Modify: `crates/fk-app/src/services.rs` (`save_mixes` when `snap.mixes_revision` changed, the way `save_banks` tracks its revision; a failure is logged once per revision)
- Test: `crates/fk-app/tests/it/session.rs`

- [ ] **Step 1: Failing test** `the_mix_memory_survives_a_restart`: a session in a temp home; `SetMixVolume`; step past the save delay and let the services thread run (as the banks test does); start a new session on the same home; its snapshot's `mixes` holds the entry.
- [ ] **Step 2–4:** run (fails), implement, run (passes).
- [ ] **Step 5: Commit** `feat(app): load and save the part mixer's memory`

### Task 7: The fader widget

**Files:**
- Create: `crates/fk-app/src/ui/fader.rs` (`pub mod fader;` in `ui.rs`)
- Test: `crates/fk-app/tests/it/ui_main.rs`

**Interfaces (produces):**
```rust
pub enum Axis { Vertical, Horizontal }
/// A mixing-desk fader over 0.0..=1.0. `marked`: the cap's centre line in the accent colour.
pub fn fader(ui: &mut egui::Ui, value: &mut f32, axis: Axis, length: f32, marked: bool, name: &str) -> egui::Response;
/// A fader over 0..=127.
pub fn fader_u8(ui: &mut egui::Ui, value: &mut u8, axis: Axis, length: f32, marked: bool, name: &str) -> egui::Response;
```
Drawing: a dark recessed slot (4 points wide, inner shadow), ticks every 1/8 of the travel (longer at 0, 1/2 and 1), and a cap 22×12 points (vertical) with a light top face gradient, a dark centre line (accent when `marked`) and a drop shadow. Dragging anywhere on the widget moves it. Arrow keys step 1/127 while focused, and Page Up/Down step 1/8. The value (0–127) shows under or beside the cap while it is hovered or held. `WidgetInfo::slider(enabled, value, name)` for accessibility. `Response::changed()` is set when the value changes.

- [ ] **Step 1: Failing tests** (kittest, like the existing slider tests): `a_fader_follows_a_drag` (drag the cap of a vertical fader up by half its length → value ≈ +0.5); `a_fader_steps_with_the_arrow_keys`; `a_fader_is_named_for_screen_readers` (`get_by_label("Bass volume")`).
- [ ] **Step 2–4:** run, implement, run.
- [ ] **Step 5: Commit** `feat(app): a mixing-desk fader widget`

### Task 8: The faders on screen, Reset, docs

**Files:**
- Modify: `crates/fk-app/src/ui/parts.rs` (style band: under each part button, `fader_u8` vertical, length 64, value `telemetry.style_volume(p)`, marked when `snap.style_overrides[p].is_some()`. On change, send `SetMixVolume(Style(p), Some(v))`; on `double_clicked()`, send `None`. A **Reset** button at the end of the row, enabled when any override is set, sends `ResetMix { song: false }`. Keyboard rows: the old `slider` becomes `fader_u8` horizontal (length 140). Below the rows, a **Reset** button, enabled when any part volume ≠ `DEFAULT_PART_VOLUME`, sends `SetPartVolume` 100 for Right 1, Right 2 and Left. Group and master volumes: `fader` horizontal.)
- Modify: `crates/fk-app/src/ui/song.rs` (`channel`: a vertical fader under the sound name, same rules with `Song(ch)`; a **Reset** beside the strip's title)
- Modify: locales en-US and es-ES: `mix-reset = Reset`, `mix-reset-style = Reset the style part volumes`, `mix-reset-song = Reset the song channel volumes`, `mix-reset-keyboard = Reset the keyboard part volumes`, `song-volume = Channel { $ch } volume`
- Modify: `crates/fk-app/tests/it/screenshots.rs` only if the scene needs an override to show the accent cap (set one style override)
- Docs: `docs/user/getting-started.md` (style parts and their faders, Reset, double-click), `docs/user/songs.md` (the channel faders), `docs/user/settings.md` (the new bindable actions in the controls list, and `mixer.remembered_files` if the page lists config fields), `README.md` (feature list, if it names the mixer), `docs/technical/architecture.md` (the override point in `Output::emit`, the telemetry bytes), the design spec §6.2 sketch, and screenshots retaken with `scripts/site/screenshots.sh`
- Test: `crates/fk-app/tests/it/ui_main.rs`, `crates/fk-app/tests/it/ui_song.rs`

- [ ] **Step 1: Failing tests:**
  - `a_style_fader_sends_an_override` (drag the "Bass volume" fader → a `Command::SetMixVolume { target: MixTarget::Style(2), value: Some(_) }` sent).
  - `double_click_clears_an_override`.
  - `the_style_reset_is_enabled_only_with_an_override` (with `style_overrides` all `None`, the Reset button is disabled; with one set, a click sends `ResetMix { song: false }`).
  - `the_keyboard_reset_restores_the_default_volumes`.
  - `a_song_channel_fader_sends_an_override` and `the_song_reset_sends_reset_mix`.
  - The fader shows the telemetry value: `set::style_volumes(&tel, 72 << 40)` → the "Pad volume" widget's value is 72.
- [ ] **Step 2–4:** run, implement, run.
- [ ] **Step 5:** Run `scripts/site/screenshots.sh` and look at `docs/images/main-screen.png` and `docs/images/guide/song.png`: the faders line up under the buttons, nothing overlaps at 1280×800.
- [ ] **Step 6: Verify and commit**

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace \
 && git add -A crates docs README.md && git commit -m "feat(app): faders on every style part and song channel, with reset"
```

### Task 9: End of plan

- [ ] `docs-sync-checker` agent on the branch; fix what it finds.
- [ ] Code review (superpowers:requesting-code-review) on the most capable model; fix Critical and Important findings test-first.
- [ ] PR, CI on the three OSes, merge.
