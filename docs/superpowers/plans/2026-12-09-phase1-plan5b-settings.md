# Phase 1 Plan 5b — Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The settings screen of spec §6.3 (Audio, MIDI, Arranger, Sound, Interface), so a player can set up audio, inputs, pedals, arranger behaviour, sound libraries and the sound map without editing `config.json`.

**Architecture:** The engine gains three things the screen needs and does not have: an audio restart (`Command::RestartAudio`, a `Device::configure` hook), the list of audio devices in the snapshot (`Command::SetAudioDevices`, filled by the services thread, which enumerates off the UI thread), and sound-map editing (`Command::SetMapEntry`, the map and its revision in the snapshot, saved by the services thread). The interface gets a `ui/settings/` module: one file per tab, each a function of `(ui, &Frame, &mut SettingsState)` that reads the snapshot and sends commands, never blocking. A gear button in the top bar switches the central view between the main screen and the settings.

**Tech Stack:** as plan 5a (egui/eframe 0.37, egui_kittest 0.37, Fluent); no new dependency.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§4.6, §4.7, §6.1, §6.3, rules 1, 4, 8).

## Global Constraints

- Every UI string is a Fluent message in `crates/fk-app/locales/en-US/main.ftl` and `es-ES/main.ftl`, same keys and variables (rule 1).
- No keyboard, synthesizer or music-software brand or product names (rule 2).
- The UI thread never blocks: device enumeration, dialogs and file writes run on the services thread (rule 8).
- A setting is a `Config` field with its existing default and `validate` range (rule 4); widgets clamp to the same range.
- A change is sent once per gesture: a slider sends on release (or a click / keyboard change), as the master volume does in plan 5a.
- Every widget has an accessible name (tests find them by label).
- `unwrap`, `expect`, `panic` denied outside tests; `unsafe` forbidden.

## Decisions this plan takes

- **What applies live and what at the next start.** Live: everything except the sample rate, the buffer size and `sound.max_voices`, which size the render; their rows say "Applies at the next start" (`settings-next-start`). The host and device apply with **Apply and restart audio**, which also clears a refused-rate state (spec §4.7 "until audio is restarted").
- **Local echo** (spec §6.3) needs MIDI output, which does not exist before Phase 6 (spec §4.6 "Phase 6 expands MIDI output"). It moves to Phase 6; the spec is edited in Task 8.
- **Full-keyboard chord mode** is Phase 5; the chord-mode choice offers single-finger and fingered only.
- **Shortcut remapping** is Phase 2 (spec §4.6); the settings do not list shortcuts.

## Review Focus

1. Choosing an audio device that cannot open: the style keeps its place on the virtual clock, the status says the device is lost, the app keeps retrying, and choosing a working device brings the sound back. (Task 1 test `restart_to_a_failing_device_keeps_the_clock`.)
2. Leaving the settings while a Learn is waiting: the learn is cancelled, so the next pedal press acts normally. (Task 5 test `leaving_settings_cancels_learn`.)
3. Removing the sound library a keyboard part plays: the part falls back through the sound map and the screen shows the new sound; nothing panics. (Task 6 test `removing_a_source_in_use_falls_back`.)
4. Switching the language: every string on screen changes at once, with no restart. (Task 3 test `language_switches_live`.)
5. A sound-map edit survives a restart, and a damaged `soundmap.json` is not overwritten by an older copy. (Task 2 test `a_map_edit_is_saved_and_reloaded`.)

---

### Task 1: Audio restart and the device list (engine)

**Files:**
- Modify: `crates/fk-engine/src/audio.rs` (`Device::configure`, `CpalDevice`, `AudioOut::restart`)
- Modify: `crates/fk-engine/src/conductor.rs` (`Command::RestartAudio`, `Command::SetAudioDevices`)
- Modify: `crates/fk-engine/src/snapshot.rs` (`AudioHost`, `AppSnapshot::audio_devices`)
- Test: `crates/fk-engine/tests/it/audio.rs`, `crates/fk-engine/tests/it/conductor.rs`

**Interfaces:**
- Produces: `trait Device { fn configure(&mut self, config: &AudioConfig) {} … }` (default does nothing; `CpalDevice` stores the config).
- Produces: `AudioOut::restart(&mut self, config: &AudioConfig, now: Instant)`: drops the stream (the virtual clock takes over as on a loss), calls `configure`, forgets a refused rate, and tries to open at the next `step`.
- Produces: `Command::RestartAudio` (uses the conductor's current `config.audio`), `Command::SetAudioDevices(Vec<AudioHost>)`.
- Produces: `pub struct AudioHost { pub name: String, pub devices: Vec<String> }` in `fk_engine::snapshot`; `AppSnapshot::audio_devices: Vec<AudioHost>` (empty until listed).

- [x] **Step 1: Write the failing tests**
  - `audio::restart_reconfigures_and_reopens`: a fake device counting `configure` and `open` calls; after `restart`, one `configure` with the new config and an open at the next `step`.
  - `audio::restart_clears_a_refused_rate`: a device that refused with `OpenError::Rate(48_000)` is tried again after `restart` (the status is no longer `Refused`).
  - `conductor::restart_to_a_failing_device_keeps_the_clock`: a running style, then `RestartAudio` with a device whose `open` fails: telemetry's bar keeps advancing under `ClockMode::Manual` and the snapshot's audio status is the lost state.
  - `conductor::audio_devices_reach_the_snapshot`: `SetAudioDevices(vec![AudioHost { name: "ALSA".into(), devices: vec!["default".into()] }])` appears in the next snapshot.
- [x] **Step 2: Run them**: `cargo test -p fk-engine --test it -- restart audio_devices` → FAIL (no such items).
- [x] **Step 3: Implement** the items above. `Command::RestartAudio` logs one info line.
- [x] **Step 4: Run them** → PASS. Ask `rt-safety-reviewer` to check `audio.rs`.
- [x] **Step 5: Commit** `feat(engine): restart the audio device and publish the device list`.

### Task 2: Sound-map editing (engine and services)

**Files:**
- Modify: `crates/fk-engine/src/conductor.rs`, `crates/fk-engine/src/snapshot.rs`
- Modify: `crates/fk-app/src/services.rs`, `crates/fk-app/src/session.rs`
- Test: `crates/fk-engine/tests/it/conductor.rs`, `crates/fk-app/tests/it/session.rs`

**Interfaces:**
- Produces: `Command::SetMapEntry(MapEntry)`: replaces the entry with the same `(msb, lsb, program)`, or adds it; then every part is resolved again (as after a source change).
- Produces: `AppSnapshot::sound_map: Arc<SoundMap>`, `AppSnapshot::sound_map_revision: u64` (grows with every edit).
- Produces: the services thread saves `soundmap.json` with `save_sound_map(path, map, limits.backup_count)` when `sound_map_revision` changes, as it saves `config.json`.

- [x] **Step 1: Write the failing tests**
  - `conductor::a_map_entry_changes_the_resolution`: a style part asking bank 0 / program 33 substituted by GM; `SetMapEntry` mapping it to `Target::Gm { program: 0 }`; the part's `PartSound` now names program 0 and `sound_map_revision` grew by 1.
  - `conductor::a_map_entry_replaces_the_same_key`: two `SetMapEntry` with the same key leave one entry.
  - `session::a_map_edit_is_saved_and_reloaded`: send `SetMapEntry`, shut down, the file holds the entry; a new session's snapshot holds it.
- [x] **Step 2: Run them** → FAIL.
- [x] **Step 3: Implement.** The conductor validates the edited map (`SoundMap::validate`) and logs its warnings.
- [x] **Step 4: Run them** → PASS.
- [x] **Step 5: Commit** `feat(engine): edit the sound map from the interface`.

### Task 3: The settings view and the Interface tab

**Files:**
- Create: `crates/fk-app/src/ui/settings/mod.rs` (`SettingsState`, `Tab`, `show`), `crates/fk-app/src/ui/settings/interface.rs`
- Modify: `crates/fk-app/src/ui/app.rs` (view switch, gear button, live language and scale), `crates/fk-app/src/ui/widgets.rs` (`edit_config`)
- Modify: both locale files
- Test: `crates/fk-app/tests/it/ui_settings.rs` (new, `mod ui_settings;` in `main.rs`)

**Interfaces:**
- Produces: `pub(crate) enum View { Main, Settings }` in `AppUi`; the top bar gets a gear button named "Settings" next to About; the settings view has a "Back" button; Escape goes back; shortcuts are off in the settings (as with About).
- Produces: `pub(crate) enum Tab { Audio, Midi, Arranger, Sound, Interface }`, tabs as buttons named by their titles; `pub(crate) struct SettingsState { pub tab: Tab, … }` (each later task adds its own fields).
- Produces: `pub(crate) fn edit_config(f: &Frame<'_>, change: impl FnOnce(&mut Config))`: clones the snapshot's config, applies `change`, sends `Command::SetConfig` only if it changed.
- Produces: `AppUi` rebuilds its `I18n` when `config.ui.language` differs from `i18n.lang()` (and for `None`, from the system language), and sets `ctx.set_zoom_factor(config.ui.scale)` when it changed.
- Interface tab: language (a combo of "System" + every entry of `LOCALES` by its own name), scale (slider 0.5–3.0, step 0.1, once per gesture).

- [x] **Step 1: Write the failing tests**
  - `ui_settings::the_gear_opens_the_settings_and_back_returns`: click "Settings" → a "Back" button and the five tab buttons ("Audio", "MIDI", "Arranger", "Sound", "Interface") exist and the section buttons do not; Escape → the main screen.
  - `ui_settings::shortcuts_are_off_in_the_settings`: Space in the settings sends no `Control(StartStop)`.
  - `ui_settings::language_switches_live`: choose "Español" → a `SetConfig` with `ui.language == Some("es-ES")`; after the fake applies it, the tab reads "Interfaz".
  - `ui_settings::scale_sends_once_per_gesture`: a drag on the scale slider sends one `SetConfig`.
- [x] **Step 2: Run them**: `cargo test -p fk-app --test it ui_settings` → FAIL.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run them** → PASS.
- [x] **Step 5: Commit** `feat(app): the settings view and the interface settings`.

### Task 4: The Audio tab

**Files:**
- Create: `crates/fk-app/src/ui/settings/audio.rs`
- Modify: `crates/fk-app/src/session.rs` (`Devices::audio_list`), `crates/fk-app/src/services.rs` (`ServiceRequest::ListAudioDevices`), `crates/fk-app/src/main.rs` (`CpalAudioList`), `crates/fk-app/tests/it/support.rs` (fake list)
- Test: `crates/fk-app/tests/it/ui_settings.rs`, `crates/fk-app/tests/it/session.rs`

**Interfaces:**
- Consumes: Task 1's `AudioHost`, `Command::RestartAudio`, `Command::SetAudioDevices`.
- Produces: `pub trait AudioList: Send { fn list(&self) -> Vec<AudioHost>; }` in `session.rs`, a field `audio_list: Box<dyn AudioList>` of `Devices`; `CpalAudioList` lists `CpalBackend::hosts()` and each host's `output_devices`.
- Produces: `ServiceRequest::ListAudioDevices`; the services thread answers with `Command::SetAudioDevices`. The Audio tab asks once when it opens and on a "Refresh" button.
- Audio tab rows: host (combo, "Default" = `None`), device (combo of the host's devices, "Default" = `None`), sample rate (44 100 / 48 000 / 96 000), buffer frames (64 / 128 / 256 / 512 / 1024), each of the last two with "Applies at the next start"; **Apply and restart audio** (enabled when the draft host or device differs from the config) sends `SetConfig` then `RestartAudio`; read-only: status, measured output latency (`status::latency`), real-time priority (granted / refused / unknown from `AudioReport::realtime`), xruns.

- [x] **Step 1: Write the failing tests**
  - `session::the_device_list_is_served_off_the_ui_thread`: `request(ListAudioDevices)` → the snapshot's `audio_devices` equals the fake's list.
  - `ui_settings::audio_apply_restarts`: open Audio, choose host "ALSA" and device "USB", click "Apply and restart audio" → commands end with `SetConfig` (audio.host `Some("ALSA")`, audio.device `Some("USB")`) then `RestartAudio`.
  - `ui_settings::opening_audio_lists_the_devices`: opening the tab sends one `ListAudioDevices` request, not one per frame.
  - `ui_settings::audio_shows_priority_and_latency`: with `AudioReport { status: Running { rate: 48_000, block: 128 }, realtime: Some(false), .. }` the tab shows "2.7 ms" and "Refused".
- [x] **Step 2: Run them** → FAIL.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run them** → PASS.
- [x] **Step 5: Commit** `feat(app): the audio settings`.

### Task 5: The MIDI tab

**Files:**
- Create: `crates/fk-app/src/ui/settings/midi.rs`
- Modify: `crates/fk-app/src/ui/format.rs` (`action_name`, `source_name`), locale files
- Test: `crates/fk-app/tests/it/ui_settings.rs`

**Interfaces:**
- Produces: `pub fn action_name(t: &I18n, a: ControlAction) -> String` (one Fluent message per action, e.g. `action-next-variation` = "Next variation", `action-variation` with `$v` = "Main { $v }", `action-toggle-mute` with `$part`), `pub fn source_name(t: &I18n, s: &ControlSource) -> String` ("CC 67, any channel", "Note C4, channel 2", "Program 5, any channel"; note names as plan 5a's keyboard).
- MIDI tab rows:
  - Inputs: "All ports" checkbox (`midi.inputs = None`) and, when off, a checkbox per port of `snapshot.ports` (connected or not); a change sends `SetConfig`.
  - Touch response: Soft / Normal / Hard / Fixed (with a 1–127 value); a painted preview of `VelocityCurve::apply` over 0–127 (accessible name "Touch curve"). `Table` curves are shown as "Custom" and kept unless another is chosen.
  - Bindings: one row per binding, `source_name → action_name` with a Remove button; an action combo plus **Learn** (sends `Learn(Some(action))`); while `snapshot.learn` is set, "Press a pedal, key or controller…" and **Cancel** (`Learn(None)`); **Restore defaults** sends `SetBindings(default_bindings())`.
- Leaving the settings (Back, Escape, or another tab) while `snapshot.learn` is set sends `Learn(None)`.

- [x] **Step 1: Write the failing tests**
  - `ui_settings::bindings_list_names_source_and_action`: with the default bindings the tab shows "CC 67, any channel" and "Next variation", and "CC 66, any channel" and "Start / stop".
  - `ui_settings::learn_and_cancel`: choose "Fill", click Learn → `Learn(Some(Fill))`; with `snapshot.learn = Some(Fill)`, Cancel → `Learn(None)`.
  - `ui_settings::leaving_settings_cancels_learn`: with `snapshot.learn` set, Back → `Learn(None)` is sent.
  - `ui_settings::removing_a_binding`: Remove on the first row → `SetBindings` without it.
  - `ui_settings::choosing_ports`: untick "All ports", tick port "Piano" → `SetConfig` with `midi.inputs == Some(vec!["Piano"])`.
  - `ui_settings::touch_curve_choice`: choose "Hard" → `SetConfig` with `midi.touch == VelocityCurve::Hard`; the "Touch curve" widget exists.
  - `i18n::every_action_has_a_name`: `action_name` for every `ControlAction` variant (all variations and parts) in en-US and es-ES is non-empty and has no Fluent error marker.
- [x] **Step 2: Run them** → FAIL.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run them** → PASS.
- [x] **Step 5: Commit** `feat(app): the MIDI settings with learn`.

### Task 6: The Arranger and Sound tabs

**Files:**
- Create: `crates/fk-app/src/ui/settings/arranger.rs`, `crates/fk-app/src/ui/settings/sound.rs`
- Modify: `crates/fk-app/src/ui/picker.rs` (a picker mode that returns the choice for a map entry), locale files
- Test: `crates/fk-app/tests/it/ui_settings.rs`, `crates/fk-engine/tests/it/conductor.rs`

**Interfaces:**
- Consumes: Task 2's `Command::SetMapEntry`, `AppSnapshot::sound_map`.
- Arranger tab: chord mode (Single finger / Fingered), split point (a note-name drag value 0–127 sending `SetZones` on release), and checkboxes or sliders for `sync_stop`, `fill_on_change`, `late_fill_threshold` (its validate range, shown as a percentage of the bar), `tempo_hold`, `left_hold`, `bass_inversion`, `tap_taps` (2–8), `tap_starts`, `stop_with_ending`; each sends `SetConfig`.
- Sound tab:
  - Sources: one row per `snapshot.sources` entry (name, presets, memory in MiB, warnings) with Remove (`RemoveSource(index)`), the files still loading, **Add sound libraries…** (`ServiceRequest::AddSources`), and "Memory: used / limit".
  - Sound map: the substitutions (`snapshot.substitutions`) as "Bank B · Program P → fallback", each with **Choose sound…**, which opens the picker; the choice sends `SetMapEntry(MapEntry { msb: bank >> 7, lsb: Some(bank & 127), program: Some(program), target: Some(Target::Bank { source, bank, program }), ..default })`.
  - Max voices (16–2048, "Applies at the next start"), reverb type, chorus type (combos, live).

- [x] **Step 1: Write the failing tests**
  - `ui_settings::arranger_toggles_send_config`: tick "Bass inversion" → `SetConfig` with `arranger.bass_inversion` flipped; the split drag value ends in one `SetZones`.
  - `ui_settings::sources_list_and_remove`: two sources → two rows with their MiB; Remove on the second → `RemoveSource(1)`; "Add sound libraries…" → `ServiceRequest::AddSources`.
  - `ui_settings::a_substitution_is_fixed_from_the_picker`: one substitution (bank 0, program 33); Choose sound… then pick "Fingered Bass" of source "GM" → `SetMapEntry` with that key and `Target::Bank { source: "GM", .. }`.
  - `ui_settings::reverb_choice_is_live`: choose "Plate" → `SetConfig` with `sound.reverb_type == ReverbType::Plate`.
  - `conductor::removing_a_source_in_use_falls_back`: a keyboard part on a preset of source 1 of 2; `RemoveSource(1)` → the part's name in `snapshot.keyboard` is the fallback's, and no panic.
- [x] **Step 2: Run them** → FAIL.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run them** → PASS.
- [x] **Step 5: Commit** `feat(app): the arranger and sound settings`.

### Task 7: Picker removes the library adder

Since the Sound tab now adds libraries, spec §6.2's interim note ("until the settings screen exists, the picker also adds sound libraries") ends: the picker keeps its button only when no source is loaded (the first-start path), and points to the settings otherwise.

**Files:** `crates/fk-app/src/ui/picker.rs`; test `crates/fk-app/tests/it/ui_main.rs`.

- [x] **Step 1: Test** `ui_main::the_picker_adds_libraries_only_when_there_are_none`: with no source the picker shows "Add sound libraries…"; with one source it shows "Sound libraries are in Settings › Sound" instead.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [x] **Step 5: Commit** `feat(app): the sound libraries move to the settings`.

### Task 8: Documentation

**Files:** `docs/user/settings.md` (new, linked from `docs/user/README.md` and `getting-started.md`), `docs/technical/architecture.md` (the app section: settings view, restart, device list, sound-map editing), `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§6.3: local echo moves to Phase 6; §6.2: the picker note; roadmap Phase 6 row gains local echo), `CLAUDE.md` if the layout changed.

- [x] **Step 1:** Write the user guide page: one section per tab, what applies at the next start, how Learn works.
- [x] **Step 2:** Update the technical and spec documents listed.
- [x] **Step 3:** `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` → green.
- [x] **Step 4: Commit** `docs: the settings`.

## Execution notes

Executed inline. Where the code differs from the steps above:

- **Task 1.** The conductor test is `restart_to_a_failing_device_and_back`
  (lost after a restart to a failing device, playing after a restart to
  a working one); the bar moving on the virtual clock is covered by the
  existing `audio::lost_device_keeps_the_bar_moving_and_reopens`.
- **Task 4.** `Services::new` takes the dialogs and the audio list as one
  pair (clippy's argument limit). With the host at Default, the device
  list shown is the first listed host's.
- **Task 5.** Unticking "All ports" lists every port seen, so none
  closes. The learnable actions are `format::bindable_actions` (intros and
  endings 1–3). Combo popups are tall enough to show the 34 actions.
- **Task 6.** A sound-map edit keeps the entry's transpose, volume and
  velocity zones. Escape with the map picker open closes the picker only.
  Sync start stays on the main screen.
- **Names.** The mute action's message is `action-mute`; the picker's
  pointer reads "Sound libraries are in Settings, under Sound." (the
  interface font's arrow glyph was not relied on); the memory line reads
  "Sample memory: used of limit".
