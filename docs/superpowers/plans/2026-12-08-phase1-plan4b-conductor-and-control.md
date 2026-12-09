# Phase 1 · Plan 4b — Conductor, Loader, Device Loss and Control Input Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Everything between the render (plan 4a) and the UI (plan 5):
- the conductor that owns the application state;
- a loader thread for styles and sound sources;
- sound-map resolution off the audio thread, with substitutions reported;
- the audio device with a virtual clock when it is lost;
- `fk-control`: MIDI input ports, the input hub every port callback feeds, bindings with learn, pedals as switches, and the default computer-keyboard shortcuts.

**Architecture:**
- `fk-model` gains the control vocabulary: `ControlAction`, bindings, the switch with hysteresis, default shortcuts, and the mapping of an action to a transport request. It stays pure.
- `fk-engine` gains four modules:
  - `audio`: the device and the virtual clock;
  - `loader`: files into assets;
  - `sounds`: the loaded sources as a `SoundCatalog`, and the resolution of a request into an instrument and its adjustments;
  - `conductor`: state, commands, events, garbage and snapshots.

  The conductor is driven by `step(now)`, so tests drive time and never sleep. `spawn` runs it on its own thread.
- `fk-control` is new. It owns the MIDI input hub (parse, bindings, learn, forward to the render) and the port service (open, rescan, reconnect). The port service runs behind a `MidiSystem` trait, so tests use a fake and the app uses `midir`.

**Tech Stack:**
- Rust 2024.
- New dependencies: `crossbeam-channel` 0.5.17, `arc-swap` 1.9.5, `midir` 0.11.2, `thread-priority` 3.1.1.
- `cpal` 0.18.2 gains its `realtime` feature.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§2.2, §2.3, §4.3, §4.6, §4.7, §7).

## Global Constraints

- **Lints:**
  - `unsafe_code = "forbid"`.
  - `unwrap_used`, `expect_used` and `panic` are denied outside tests.
  - `fk-engine`, `fk-backends` and the new `fk-control` deny `clippy::indexing_slicing`.
- **The render stays real-time safe:** new render code never allocates, frees, locks, logs or does I/O.
- **The audio callback** takes the shared render with `try_lock` only. On contention it writes silence and counts it.
- **Capacities and timings come from `Config`:** each has a default, a range in `validate`, and a row in `docs/technical/persistence.md`.
- **Nothing plays by itself (rule 10):**
  - a new conductor sends no `StartStop`;
  - a reconnected device or port starts silent.
- **Untrusted files** (styles, SoundFonts, SFZ) degrade to a message in the snapshot and one log line. They never panic.
- **Branch and commits:** branch `feat/phase1-conductor`. Commit scopes are `model`, `synth`, `engine`, `backends`, `control` and `deps`.

## Facts this plan pins

- **Controls (`fk_model::control`).**
  - `ControlAction` has these variants:
    - transport: `StartStop`, `SyncStart`, `SyncStop`, `Variation(Variation)`, `NextVariation`, `Fill`, `Break`, `Intro(Variation)`, `Ending(Variation)`;
    - tempo: `TapTempo`, `TempoUp`, `TempoDown`;
    - transpose: `TransposeUp`, `TransposeDown`;
    - parts: `Accompaniment`, `ToggleMute(u8)`;
    - `Panic`.

    Registration actions arrive in Phase 2.
  - `ControlSource` is `Cc { channel: Option<u8>, controller: u8 }`, `Note { channel: Option<u8>, key: u8 }` or `Program { channel: Option<u8>, program: u8 }`. `None` means any channel.
  - `Binding { source, action }`.
  - `ControlAction::request(&self, s: &ActionState) -> Option<Request>`, where `ActionState { tempo: u32, accompaniment: bool, sync_start: bool, sync_stop: bool }`.
    - Tempo steps are 1 BPM (±100 in BPM × 100).
    - Transpose steps are ±1.
    - The toggles flip the state they are given.
    - `TapTempo` returns `None`: the conductor's `TapTempo` handles it.
- **Switches.** A CC bound as a switch triggers when its value rises to `controls.switch_threshold` or above, starting from "off". It turns off only below `threshold − controls.switch_hysteresis`. Notes and program changes trigger on the note-on or program change.
- **Default bindings (spec §4.6):**
  - CC67 on any channel → `NextVariation`;
  - CC66 on any channel → `StartStop`.

  A bound message is consumed: it does not reach the render.
- **Default shortcuts (key names as egui spells them):**
  - `Space` → `StartStop`;
  - `F1`–`F4` → `Variation(A..D)`;
  - `F5` → `Fill`;
  - `F6` → `Break`;
  - `F7` → `Intro(A)`;
  - `F8` → `Ending(A)`;
  - `F9` → `TapTempo`;
  - `ArrowUp` / `ArrowDown` → `TempoUp` / `TempoDown`;
  - `ArrowRight` / `ArrowLeft` → `TransposeUp` / `TransposeDown`;
  - `Escape` → `Panic`.

  In Phase 1 these live in `controls.shortcuts`, editable in the file only.
- **Sound adjustments.** `RenderCommand::SetInstrument` gains `adjust: SoundAdjust { transpose: i8, gain: f32, velocity: [u8; 128] }`. `SoundAdjust::NEUTRAL` is transpose 0, gain 1, and the identity velocity map. `velocity[v] == 0` drops the note-on.
  - The render applies the adjustment in `Output::emit` to every note-on of that channel.
  - It records the played key per (group, channel, key), so the note-off ends the same key even after the adjustment changes.
  - Gain goes to a new `Synth::set_channel_gain`.
  - The conductor builds the velocity map from the resolved zones with `apply_zones`.
- **Resolution.**
  - A `RenderEvent::ProgramChange` from a style part is resolved with `SoundMap::resolve` against the loaded sources.
  - The request's `drum` flag is set for the song group's channel 10 only.
  - `Fallback::Exact` and `SameMsbProgram` are not substitutions. Every other level is recorded once per (style, bank, program) as a `Substitution { bank, program, level }` in the snapshot.
- **Keyboard sounds.** `Command::SetKeyboardSound { part, sound: SoundChoice { source: String, bank: u16, program: u8 } }` installs a preset with `SoundAdjust::NEUTRAL`.
  - At start, each keyboard part takes the source's GM program in `KeyboardSounds` defaults: Right 1 = 0 (piano), Right 2 = 48 (strings), Left = 89 (pad), Right 3 = 0. These go through the same `resolve`.
  - The choice is kept in `config.sound.keyboard` (new) as `Option<SoundChoice>` per part.
- **Device and virtual clock.**
  - `SharedRender = Arc<Mutex<Render>>`. `DeviceCallback` locks it with `try_lock` and bumps a heartbeat counter each block.
  - `AudioOut::step(now)` declares the stream lost in either case:
    - the stream reports a lost device;
    - the heartbeat has not moved for `tuning.watchdog_ms` (default 500, 50..=10 000).
  - While lost, a virtual clock renders the same render at real-time pace, into a scratch buffer, block by block. The device is retried every `tuning.reconnect_interval_ms` (default 2000, 250..=60 000).
  - A reopened device must accept the render's rate; otherwise it stays lost and the snapshot says why.
  - `ClockMode::Manual` (tests) replaces the virtual-clock thread with `AudioOut::advance(frames)`.
- **Real-time priority.**
  - cpal's `realtime` feature promotes the callback thread. A refusal arrives as an error of kind `RealtimeDenied`; `CpalStream::realtime_denied()` reports it, and so does the snapshot.
  - The virtual-clock thread asks `thread-priority` for the maximum priority. A refusal is logged once and shown.
- **Loader.**
  - `Loader::spawn(threads)` uses `tuning.loader_threads` (default 1, 1..=8). `Loader::inline()` runs jobs on `poll()` (tests).
  - **Styles:** the file is read only up to `limits.max_style_file_bytes`, then parsed with `parse_style`.
  - **Sound sources:**
    - `.sf2` and `.sf3` load with `load_sf2`;
    - `.sfz` loads with `load_sfz` through `DiskFiles`;
    - the memory budget is `limits.max_sample_memory_bytes` minus the bytes already loaded.
  - A failure becomes `Err(String)`, shown in the snapshot's messages.
- **Conductor queues.**
  - `Command`s arrive on a bounded crossbeam channel of `tuning.conductor_queue_capacity` (default 256, 16..=8192). A full channel makes `try_send` fail at the sender, which counts it in `commands_dropped`.
  - A render command the render queue refuses waits in a retry list of the same capacity. Past that it is dropped and counted in `render_commands_dropped`, apart from garbage-bearing commands, whose assets are dropped on the conductor (allowed there).
- **Snapshot.** `AppSnapshot` is published through `ArcSwap` after every `step` that changed something. It holds:
  - `config: Arc<Config>` and `config_revision: u64`;
  - the style's name, path and available sections;
  - the sources (path, name, preset names, memory bytes, warnings count);
  - the keyboard sounds' names;
  - the substitutions;
  - what is still loading;
  - messages (one per failure, newest last, at most `ui.max_messages`, default 20, 1..=200);
  - audio status: `Running { host, device, rate, block }`, `Lost { reason }` or `Off`, plus `realtime: Option<bool>`;
  - the MIDI ports with their connected state;
  - the learn target;
  - the drop counters.
- **Input hub (`fk_control::InputHub`).**
  - Shared by every port callback as `Arc<InputHub>`. It holds the sink in a `Mutex`: MIDI threads only, never the audio thread.
  - It also holds bindings through `ArcSwap<Vec<Binding>>`, a learn flag, and a sender of `fk_model::control::ControlEvent` to the conductor.
  - The render side is a sink closure (`Box<dyn FnMut(MidiMessage, u64) -> bool + Send>`, `false` = refused) that the app wires to the render's input producer, so `fk-control` depends only on `fk-model` and `fk-midi` (spec §2.1).
  - Each port keeps a `HeldNotes` table (16 × 128 bits). When the port is lost, the hub sends a note-off for every held key.
  - `input_dropped` counts refused pushes; `control_dropped` counts refused control events.
- **Port service.** `Ports::rescan(now)`:
  - runs at most every `midi.rescan_ms`;
  - opens the ports in `midi.inputs` (every port when `None`), skipping ports whose name holds "Through" or "Midi Through";
  - closes vanished ports with `PortLost`;
  - reopens returning ports with `PortFound`.

## Review Focus

1. **A device unplugged while the style plays:** the bar and beat keep moving; on replug the sound comes back with no burst of queued notes.
2. **A pedal bound as a switch on a cheap piano that sends a burst of values 0–127 when pressed:** it must trigger once per press, not several times.
3. **A huge or broken SoundFont:** the loader must not hold up a style load queued behind it, past the configured thread count, and the snapshot must say what failed.
4. **A sound change while keys are held:** no stuck notes, even if the new sound has a different transpose.
5. **Unplugging the piano with keys and the sustain pedal down:** every note ends.

Tests that pin them:
- 1: `audio::lost_device_keeps_the_bar_moving_and_reopens` (Task 3);
- 2: `input::a_switch_burst_triggers_once` (Task 6);
- 3: `loader::a_failed_source_is_reported_and_the_next_job_runs` (Task 4);
- 4: `render::adjust_change_with_held_keys_leaves_no_stuck_note` (Task 2);
- 5: `input::a_lost_port_releases_held_keys_and_pedal` (Task 6).

---

### Task 1: Control vocabulary and configuration (fk-model)

**Files:**
- Create: `crates/fk-model/src/control.rs`.
- Modify: `crates/fk-model/src/lib.rs`, `crates/fk-model/src/config.rs`, `docs/technical/persistence.md`.
- Test: `crates/fk-model/tests/it/control.rs`.

**Interfaces:**
- Produces:
  - `ControlAction`, `ControlSource`, `Binding`, `ActionState`;
  - `ControlAction::request`;
  - `Switch::new()` and `Switch::update(&mut self, value: u8, threshold: u8, hysteresis: u8) -> bool`, which returns `true` on the press edge;
  - `ControlInput::{Cc { channel, controller, value }, Note { channel, key, on: bool }, Program { channel, program }}` and `ControlSource::matches(&self, input: &ControlInput) -> bool` (fk-model stays free of fk-midi);
  - `ControlEvent::{Action(ControlAction), Learned(ControlSource), PortLost(String), PortFound(String)}`;
  - `default_bindings()` and `default_shortcuts() -> Vec<Shortcut { key: String, action: ControlAction }>`.
- Config:
  - `ControlsConfig { bindings, shortcuts, switch_threshold: u8 (64, 1..=127), switch_hysteresis: u8 (8, 0..=32) }` as `Config::controls`;
  - `SoundConfig::keyboard: [Option<SoundChoice>; 4]`;
  - `tuning.watchdog_ms`, `tuning.reconnect_interval_ms`, `tuning.loader_threads` and `tuning.conductor_queue_capacity` with the defaults and ranges pinned above;
  - `ui.max_messages`.

- [ ] Write tests:
  - `next_variation_and_toggles_map_to_requests`;
  - `tempo_steps_clamp_through_the_transport` (the request carries tempo ± 100);
  - `switch_triggers_once_per_press_with_hysteresis` (values 0, 70, 60, 70, 50, 70 → presses at 70 and the last 70 only);
  - `cc_binding_matches_any_channel_when_none`;
  - `default_bindings_are_the_soft_and_sostenuto_pedals`;
  - `controls_config_defaults_and_clamps`.
- [ ] Run `cargo test -p fk-model --test it control::`. Expected: compile failure.
- [ ] Implement, add the persistence rows, run again. Expected: PASS.
- [ ] Commit `feat(model): control actions, bindings and switches`.

### Task 2: Sound adjustments in the render (fk-synth, fk-engine)

**Files:**
- Modify: `crates/fk-synth/src/synth.rs` and `channel.rs` (`set_channel_gain`);
- Modify: `crates/fk-engine/src/command.rs`, `output.rs`, `render.rs`;
- Tests: `crates/fk-synth/tests/it/synth.rs`, `crates/fk-engine/tests/it/render.rs`.

**Interfaces:**
- Produces:
  - `SoundAdjust` (re-exported from `fk_engine`);
  - `SoundAdjust::from_resolved(transpose: i8, volume_offset_db: f32, zones: &[VelocityZone]) -> SoundAdjust`;
  - `SetInstrument { group, channel, instrument, adjust }`.

- [ ] Write tests:
  - `channel_gain_scales_the_output` (synth);
  - `adjust_transposes_and_maps_velocity`: transpose +12, and zone 101..=127 `Drop`; a note at velocity 110 makes no note-on;
  - `adjust_change_with_held_keys_leaves_no_stuck_note`.
- [ ] Run. Expected: fail.
- [ ] Implement.
  - The played-key table is `[[[u8; 128]; 16]; GROUPS]`, where 0 means none and k+1 means key k, allocated in `Output::new`.
  - Every existing `SetInstrument` call site gains `adjust: SoundAdjust::NEUTRAL`.
- [ ] Run `cargo test -p fk-engine --test it` and `-p fk-synth`. Expected: PASS.
- [ ] Commit `feat(engine): sound-map adjustments per channel`.

### Task 3: Device, virtual clock and real-time priority (fk-backends, fk-engine)

**Files:**
- Modify: `crates/fk-backends/src/cpal_backend.rs` and `Cargo.toml` (`realtime` feature);
- Create: `crates/fk-engine/src/audio.rs`;
- Test: `crates/fk-engine/tests/it/audio.rs`.

**Interfaces:**
- Produces:
  - `fk_backends::ErrorClass { Lost, RealtimeDenied, Other }` and `classify(kind: cpal::ErrorKind) -> ErrorClass`;
  - `CpalStream::lost()` and `CpalStream::realtime_denied()`;
  - `fk_engine::audio::{SharedRender, DeviceCallback, Device, OpenedStream, AudioOut, ClockMode, AudioStatus}`;
  - the `trait Device: Send { fn open(&mut self, cb: Box<dyn AudioCallback>) -> Result<OpenedStream, String> }`;
  - `OpenedStream { rate: u32, block: usize, stream: Box<dyn LiveStream> }`;
  - the `trait LiveStream: Send { fn lost(&self) -> bool; fn realtime_denied(&self) -> bool; }` (dropping it stops the stream);
  - `AudioOut::new(render: SharedRender, device: Box<dyn Device>, rate, block, timing, mode, now)`;
  - `step(now)`, `advance(frames)` (manual mode) and `status()`;
  - `CpalDevice` (implements `Device` over `CpalBackend`).

- [ ] Write tests:
  - `classify_maps_device_and_realtime_errors` (backends);
  - `device_callback_writes_silence_on_contention`;
  - `lost_device_keeps_the_bar_moving_and_reopens`:
    - a fake device reports lost;
    - `step` switches to the virtual clock;
    - `advance` moves the position;
    - after `reconnect_interval` a successful `open` makes the status `Running`;
  - `silent_device_trips_the_watchdog`;
  - `reopen_at_another_rate_stays_lost`.
- [ ] Run. Expected: fail.
- [ ] Implement.
  - The virtual-clock thread paces by `block / rate` with `std::thread::sleep`. That is the clock itself, not a test wait.
- [ ] Run `cargo test -p fk-engine --test it audio::` and `-p fk-backends`. Expected: PASS.
- [ ] Commit `feat(engine): audio device with a virtual clock on loss`.

### Task 4: Loader and sound sources (fk-engine)

**Files:**
- Create: `crates/fk-engine/src/loader.rs`, `crates/fk-engine/src/sounds.rs`;
- Test: `crates/fk-engine/tests/it/loader.rs`, `crates/fk-engine/tests/it/sounds.rs`.

**Interfaces:**
- Produces:
  - `Loader::{spawn(threads: usize), inline()}`;
  - `submit(Job)`;
  - `poll() -> Vec<Loaded>`, non-blocking;
  - `Job::{Style { path }, Source { path, options: LoadOptions }}`;
  - `Loaded::{Style { path, result: Result<(Arc<Style>, usize /*warnings*/), String> }, Source { path, result: Result<SoundBank, String> }}`;
  - `Sources` with `add(path, bank)`, `remove(index)`, `memory()`, `list()`, `impl SoundCatalog`, and `instrument(SoundRef) -> Option<Arc<Instrument>>`;
  - `resolve_sound(map, req, drum_msbs, sources) -> Resolution { instrument, adjust, level }`.
- Source names: the file name, matched case-insensitively by `Target::Bank { source }` and `Target::File { source }`.

- [ ] Write tests:
  - `style_over_the_size_limit_is_refused` (the fixture comes from the fk-style test writer, copied as a small helper: a minimal SMF with a `Main A` marker);
  - `sf2_source_loads_with_the_memory_budget` (the tiny SF2 writer from fk-synth's tests is copied into `support.rs`);
  - `a_failed_source_is_reported_and_the_next_job_runs`;
  - `catalog_finds_by_source_name_bank_and_program`;
  - `resolution_reports_its_fallback_level`.
- [ ] Run. Expected: fail.
- [ ] Implement.
- [ ] Run. Expected: PASS.
- [ ] Commit `feat(engine): loader thread and sound sources`.

### Task 5: The conductor (fk-engine)

**Files:**
- Create: `crates/fk-engine/src/conductor.rs`, `crates/fk-engine/src/snapshot.rs`;
- Test: `crates/fk-engine/tests/it/conductor.rs`.

**Interfaces:**
- Consumes: Tasks 1–4.
- Produces:
  - `Command`:
    - `Control(ControlAction)` and `Transport(Request)`;
    - `OpenStyle(PathBuf)`, `AddSource(PathBuf)` and `RemoveSource(usize)`;
    - `SetKeyboardSound { part, sound: SoundChoice }`;
    - `SetZones(ZoneSettings)` and `SetOctave { part, octave }`;
    - `SetPartVolume { part, value: u8 }` and `SetGroupVolume { group: u8, gain: f32 }`;
    - `SetConfig(Box<Config>)`;
    - `Learn(Option<ControlAction>)` and `ControlEvent(ControlEvent)`;
  - `Conductor::new(config: Config, sound_map: SoundMap, handle: RenderHandle, loader: Loader, now: Instant) -> (Conductor, ConductorHandle)`.
  - `ConductorHandle { commands: Sender<Command>, snapshot: Arc<ArcSwap<AppSnapshot>>, bindings: Arc<ArcSwap<Vec<Binding>>>, commands_dropped: Arc<AtomicU64> }`.
  - `Conductor::step(now) -> bool`, which reports whether anything changed.
  - `Conductor::spawn(self, tick: Duration) -> JoinHandle<()>`, which ends when every sender is gone.
  - `set_audio_status(AudioStatus)` and `set_ports(Vec<(String, bool)>)`.

- [ ] Write tests (all with `Loader::inline()` and a render built from the test settings, processed between steps):
  - `a_new_conductor_plays_nothing`;
  - `open_style_hands_it_to_the_render`;
  - `program_change_is_resolved_and_substitutions_reported`;
  - `keyboard_sound_choice_installs_and_persists_in_config`;
  - `garbage_is_dropped_on_the_conductor`;
  - `next_variation_action_becomes_a_request`;
  - `tap_tempo_sets_the_tempo_after_the_configured_taps`;
  - `learn_records_a_binding_and_publishes_it`;
  - `a_full_render_queue_retries_then_counts`;
  - `a_failed_load_becomes_a_message`.
- [ ] Run. Expected: fail.
- [ ] Implement.
- [ ] Run `cargo test -p fk-engine --test it conductor::`. Expected: PASS.
- [ ] Commit `feat(engine): the conductor and snapshots`.

### Task 6: Input hub (fk-control)

**Files:**
- Create: the `crates/fk-control` crate (`Cargo.toml` with `license.workspace = true`, `lib.rs`, `input.rs`);
- Modify: the workspace `Cargo.toml` and `release-please-config.json` (`extra-files`);
- Test: `crates/fk-control/tests/it/{main.rs,input.rs}`.

**Interfaces:**
- Produces:
  - `InputHub::new(sink: Sink, control: Sender<ControlEvent>, bindings: Arc<ArcSwap<Vec<Binding>>>, threshold, hysteresis)`;
  - `hub.receive(port: usize, bytes: &[u8], now_us: u64)`;
  - `hub.port_lost(port: usize)`;
  - `hub.set_learning(bool)`;
  - `hub.input_dropped()` and `hub.control_dropped()`.

- [ ] Write tests:
  - `unbound_messages_reach_the_render`;
  - `a_bound_pedal_becomes_an_action_and_is_consumed`;
  - `a_switch_burst_triggers_once`;
  - `learning_reports_the_next_control_and_consumes_it`;
  - `a_full_queue_counts_drops`;
  - `a_lost_port_releases_held_keys_and_pedal`: three held keys and CC64 127 give three note-offs and CC64 0.
- [ ] Run. Expected: fail.
- [ ] Implement.
- [ ] Run `cargo test -p fk-control --test it`. Expected: PASS.
- [ ] Commit `feat(control): MIDI input hub with bindings and learn`.

### Task 7: Port service (fk-control)

**Files:**
- Create: `crates/fk-control/src/ports.rs`, `crates/fk-control/src/midir_system.rs`;
- Test: `crates/fk-control/tests/it/ports.rs`.

**Interfaces:**
- Produces:
  - the `trait MidiSystem: Send { fn ports(&mut self) -> Vec<String>; fn open(&mut self, name: &str, port: usize, hub: Arc<InputHub>) -> Result<Box<dyn PortConnection>, String>; }`;
  - `PortConnection: Send`, which closes on drop;
  - `Ports::new(system, hub, inputs: Option<Vec<String>>, rescan: Duration)`;
  - `rescan(now) -> bool` and `status() -> Vec<(String, bool)>`;
  - `MidirSystem`.

- [ ] Write tests with a fake system:
  - `opens_every_port_but_through_ports`;
  - `honours_the_configured_list`;
  - `a_vanished_port_is_lost_and_reopens_on_return`;
  - `rescan_waits_for_its_interval`.
- [ ] Run. Expected: fail.
- [ ] Implement.
- [ ] Run. Expected: PASS.
- [ ] Commit `feat(control): MIDI port service with hot-plug`.

### Task 8: Documentation

- [ ] Update these files with sections for the conductor, the loader, sound sources and resolution, device loss and the virtual clock, and control input:
  - `docs/technical/architecture.md` (also the crate table and the dependency graph);
  - `docs/technical/testing.md`;
  - `docs/technical/persistence.md` (already updated in Task 1);
  - `CLAUDE.md` (fk-control row);
  - `README.md` if it lists the crates.
- [ ] Add these plan execution notes.
- [ ] Run the commit gate. Expected: green.
- [ ] Commit `docs: the conductor, loader and control input`.

## Execution notes

- The conductor owns the `AudioOut` and steps it; MIDI port states reach it as `Command::SetPorts` and control events on their own channel, since it cannot depend on `fk-control`.
- The virtual clock is a thread of its own (spec §4.7 amended): the conductor tick is too coarse to pace blocks.
- `Loaded::Style` carries the `Arc<Style>` alone; the style keeps its warnings.
- A note-off with no recorded key (the same key sounded twice) goes out at the current transpose; one whose note-on a velocity zone dropped is swallowed.
- There is no input thread of its own: every port's callback feeds the shared `InputHub` (spec §2.2 updated).
- Learning reports only a press; a pass-through port is any whose name holds "through", any case.
- Test fixtures reuse the `fk-midi` and `fk-synth` testing writers through dev-dependency features.
- After the final review: the conductor reads the transport from the render's telemetry instead of a mirror; `SetConfig` keeps the conductor-owned fields and bindings get `SetBindings`; sources load one at a time; styles have their own loader thread and a dropped loader skips its queue; switches debounce (`controls.switch_debounce_ms`); the virtual clock plays while the device opens and a device at another rate is refused before it plays and not retried; ports are known by the system's id too.
