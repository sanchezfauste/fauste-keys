# CLAP Instruments Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A keyboard part can play a CLAP instrument plugin. The plugin
runs in its own process, so a plugin that crashes or stalls never stops
the audio. The part then falls back to its sampler sound.

**Architecture:**
- **New crate `fk-plugins`.** It is the only crate allowed `unsafe`, and
  it holds:
  - the shared-memory block protocol (`link`), with a safe API on both
    sides;
  - the CLAP host wrapper (`clap`, through `clap-sys` and `libloading`);
  - the helper binary `fauste-keys-plugin-host`, with a `scan` mode and
    a `run` mode;
  - a client (`client::HostProcess`) that spawns and talks to the
    helper.
- **`fk-engine`:**
  - The conductor spawns one host process per plugin part and watches
    it.
  - The render routes the part's MIDI into the link. It signals the host
    after reading the input, renders the rest of the mix, then waits for
    the plugin with a deadline and mixes its output into the buses.
  - After too many misses, or when the process exits, the part falls
    back to its sampler sound.
- **`fk-app`:**
  - The sound picker lists the scanned plugin instruments.
  - Settings › Sound has plugin folders and a rescan.

**Tech Stack:**
- Rust, plus `clap-sys` 0.6, `libloading` 0.9, `memmap2` 0.9 and
  `base64` 0.22 (or the version the lock file resolves).

**Spec:** `docs/superpowers/specs/2026-12-10-phase4-better-sound-design.md` §4.5

> **As built:** see the ledger rulings, summarised in the spec's "As
> built (plan 4.5)": there is no heartbeat (the helper ends on `quit`,
> stdin closing or the link stopping); the scan reads only `.clap` files
> and bundles; the app keeps `plugins.json` (`SetPluginList`,
> `plugins_revision`); the conductor also has `AddPluginFolder` and
> `RemovePluginFolder`, and the snapshot `keyboard_plugins_live`; the
> helper is set with `Conductor::set_plugin_host`; there is no "Sampler
> sound" entry: choosing a library sound for the part plays it instead
> of the plugin.

## Global Constraints

- **Unsafe code:**
  - `unsafe` appears only in `fk-plugins` and in its test plugin
    (`crates/fk-plugins/test-sine`).
  - Each use carries `#[allow(unsafe_code)]` and a `// SAFETY:` comment.
  - The workspace lint stays `forbid`. `fk-plugins` sets
    `unsafe_code = "deny"` in its own `[lints]` so `allow` works, and
    copies the workspace's clippy lints.
- **Who depends on `fk-plugins`:** only `fk-engine`.
- **Real-time safety:**
  - The render never allocates, locks, logs or does I/O.
  - Waiting for the plugin is a spin on an atomic until a deadline,
    computed with `Instant`.
- **Config fields:**

  | Field | Default | Range |
  |---|---|---|
  | `plugins.folders` | `[]` | at most 64 |
  | `tuning.plugin_deadline_ratio` | 0.5 | 0.1–0.9 |
  | `tuning.plugin_misses_to_drop` | 50 | 1–10 000 |

  The schema stays 4: new fields take their defaults.
- **Locales:** every new UI string goes in en-US and es-ES.
- **Names:** use no plugin, vendor or product names. The test plugin is
  "Test Sine".

## Rulings made in the plan

1. **The plugin's window is a separate plan (4.6).**
   - Why: a host-side window needs an event loop and a window per
     platform in the helper process, a project of its own.
   - Cost if wrong: until 4.6 a plugin plays with its default or stored
     state, and nothing can edit it.
2. **The plugin is stored beside the sampler sound, not as a new
   `SoundChoice` variant.**
   - What: `sound.keyboard_plugins: [Option<PluginSound>; 4]` and
     `PartSettings.plugin: Option<PluginSound>`.
   - Why: the sampler sound stays as the fallback the spec requires, and
     stored files keep their shape.
   - Cost if wrong: two fields to read where one was planned.
3. **Plugin parts bypass the insert effect.**
   - What: their output goes to the dry bus, and to the reverb and
     chorus at the channel's CC91/CC93 levels.
   - Why: the synth renders inserts in sub-blocks between events, while
     the plugin renders the whole block.
   - Cost if wrong: no FX on a plugin part (plugins carry their own).
4. **Some channel messages stay in the host.**
   - What:
     - CC7 and CC11 become the channel's gain, and CC10 its pan.
     - CC91 and CC93 become the send levels, applied by the host.
     - Bank and program changes are not sent.
     - Everything else goes to the plugin as MIDI 1.0 events: notes,
       pitch bend, controllers, pressure.
   - Why: many instruments ignore CC7, and the part's volume slider
     must work.
   - Cost if wrong: a plugin that wanted CC7 itself does not get it.
5. **Signalling uses atomics in shared memory, not OS semaphores.**
   - What: the host waits with a backoff: spin about 50 µs, then yield,
     then sleep 100 µs.
   - Why: portable, and no further FFI.
   - Cost if wrong: an idle plugin process wakes up to 10 000 times a
     second, so some CPU use while a plugin part exists.
6. **The tests build the test plugin and the helper in a nested
   `cargo build`.**
   - What: they build into a target directory of their own,
     `target/fk-plugins-test`.
   - Why: the outer `cargo test` holds the main target directory's lock.
   - Cost if wrong: the first test run takes longer.
7. **The plugin state for a registration is asked of the host process
   when a registration is stored.**
   - What: the conductor waits up to 500 ms on its own thread, never the
     UI or audio thread. Without an answer the plugin is stored with no
     state.
   - Cost if wrong: a slow plugin's state is lost from that one
     registration.

## Review Focus

1. **The host process is killed** (`SIGKILL`, a crash) while notes
   sound:
   - the audio keeps going;
   - the part falls back to its sampler sound within one conductor step;
   - a notice says so;
   - no note hangs.
2. **A plugin is slower than the deadline on every block:**
   - each missed block is silent for that part, never late or repeated;
   - after the limit the part falls back.
3. **The part's plugin changes** (plugin to plugin, plugin to sampler,
   sampler to plugin) while keys are held: the old plugin gets
   all-notes-off, or its process ends, and nothing sticks.
4. **Bad plugin files:**
   - a file that is not a CLAP library;
   - a library whose entry fails;
   - a plugin id that is not in the file;
   - a folder with thousands of files.

   Each one gives a log line and "not available", never a crash of the
   app. The scan runs in the helper process.
5. **The app quits with plugin parts:** every host process ends, and no
   orphan is left. The host also exits when its parent's link goes
   quiet, or when stdin closes.

---

### Task 1: Model and config

**Files:**
- Modify:
  - `crates/fk-model/src/config.rs`:
    - `PluginsConfig { folders: Vec<String> }`, the field
      `Config.plugins`;
    - the `TuningConfig` fields;
    - `SoundConfig.keyboard_plugins`;
    - `validate`.
  - `crates/fk-model/src/control.rs`:
    - `PluginSound { id: String, path: String, name: String, state: Option<String> }`,
      where `state` is base64.
  - `crates/fk-model/src/registration.rs`: `PartSettings.plugin`.
- Test:
  - `crates/fk-model/tests/it/config.rs`:
    `plugin_fields_have_defaults_and_ranges`.
  - `crates/fk-model/tests/it/registration.rs`:
    `old_registration_has_no_plugin`.

- [ ] Write the tests and watch them fail. Implement. Commit
  `feat(model): plugin instrument settings`.

### Task 2: `fk-plugins` and the link

**Files:**
- Create:
  - `crates/fk-plugins/Cargo.toml`, with its own lints (see Global
    Constraints);
  - `crates/fk-plugins/src/lib.rs`;
  - `crates/fk-plugins/src/link.rs`.
- Test: `crates/fk-plugins/tests/it/link.rs`.

**Interfaces:**
- The mapped file:
  - a header of `AtomicU32`s:
    - `MAGIC`, `VERSION`, `max_block`, `max_events`;
    - `request`, `done`, `frames`, `event_count`;
    - `stop`, and a `heartbeat` the app bumps every block;
  - `max_events` events, each two `AtomicU32`s: the frame, and the
    status and data bytes packed;
  - two `max_block` channels of `AtomicU32` holding f32 bits.
- `Link::create(path, max_block, max_events) -> io::Result<Link>`, on
  the app side.
- `Link::open(path) -> io::Result<Link>`, on the host side. It checks
  the magic, the version and the size.
- The app side, all real-time safe:
  - `push_event(frame: u32, msg: [u8; 3], len: u8) -> bool`, false when
    full;
  - `request(frames: u32) -> u32` returns the sequence number;
  - `wait(seq: u32, deadline: Instant) -> bool` spins;
  - `read_audio(l: &mut [f32], r: &mut [f32])`.
- The host side:
  - `next_request(&self, stop: &AtomicBool) -> Option<(u32 seq, u32 frames)>`
    waits with the backoff from ruling 5;
  - `events(&self, out: &mut Vec<RawEvent>)`;
  - `write_audio(l, r)`;
  - `complete(seq)`.
- `RawEvent { frame: u32, bytes: [u8; 3], len: u8 }`.

- [ ] **Tests:**
  - `a_round_trip_between_two_mappings`: two threads, two `Link`s on one
    file. The host doubles the input events into audio values.
  - `wait_times_out_without_a_host`.
  - `events_past_capacity_are_refused`.
  - `open_rejects_a_foreign_file`.
- [ ] Implement. Commit `feat(plugins): shared-memory link`.

### Task 3: The CLAP wrapper and the test plugin

**Files:**
- Create:
  - `crates/fk-plugins/src/clap.rs`;
  - `crates/fk-plugins/test-sine/`, the cdylib "Test Sine" (id
    `fauste-keys.test-sine`). It is a workspace member listed by path.
- Test: `crates/fk-plugins/tests/it/clap.rs`.

**Interfaces:**
- `PluginInfo { id, name, vendor, instrument: bool }`.
- `scan_file(path) -> Result<Vec<PluginInfo>, PluginError>`.
- `Instance::load(path, id, rate: f64, max_block: u32) -> Result<Instance, PluginError>`.
  It does init, activate and start_processing on the calling thread.
- `Instance::process(&mut self, frames, events: &[RawEvent], l: &mut [f32], r: &mut [f32])`.
- `Instance::save_state() -> Option<Vec<u8>>` and
  `load_state(&[u8]) -> bool`.
- `Drop` stops, deactivates, destroys and deinits.
- The test plugin:
  - a sine voice per note, at gain `vel/127 · 0.5`;
  - note 1 makes `process` sleep 50 ms;
  - note 2 calls `std::process::abort()`;
  - its state is one byte, a gain step.
- `testing::build_test_artifacts() -> Artifacts { plugin: PathBuf, host: PathBuf }`.
  It runs the nested build from ruling 6, once per process.

- [ ] **Tests:**
  - `scan_finds_the_test_sine`;
  - `a_note_renders_its_pitch`: note 69 gives about 440 Hz;
  - `state_round_trips`;
  - `a_file_that_is_not_a_plugin_is_an_error`;
  - `an_unknown_id_is_an_error`.
- [ ] Implement. Commit `feat(plugins): CLAP host wrapper and a test plugin`.

### Task 4: The helper binary and its client

**Files:**
- Create:
  - `crates/fk-plugins/src/bin/fauste-keys-plugin-host.rs`;
  - `crates/fk-plugins/src/client.rs`.
- Test: `crates/fk-plugins/tests/it/host.rs`.

**Interfaces:**
- **Scan mode:** `fauste-keys-plugin-host scan <file-or-folder>...`
  prints one JSON line per instrument `{ id, name, vendor, path }`.
  - Folders are searched recursively for `*.clap`, plus `.so`, `.dll`
    and `.dylib` files that export `clap_entry`.
  - It caps at 10 000 files.
- **Run mode:**
  `fauste-keys-plugin-host run --link <file> --plugin <path> --id <id> --rate <hz> --block <n>`.
  - It prints `ready` or `error <text>`.
  - It then serves requests until `stop`, until stdin closes, or until
    the heartbeat stays still for 2 s.
  - stdin lines: `state` (it replies `state <base64>` or `state -`),
    `load <base64>` (it replies `ok` or `error`), and `quit`.
- **Client:**
  - `HostProcess::spawn(host: &Path, link: &Path, plugin: &PluginSound-like args, rate, block) -> io::Result<HostProcess>`.
    It reads stdout on a thread of its own into a channel.
  - `poll() -> HostStatus { Starting, Ready, Failed(String), Exited }`.
  - `request_state(timeout) -> Option<Vec<u8>>`.
  - `send_load(&[u8])`.
  - `Drop` sends quit, waits 200 ms, then kills.
- `client::scan(host, paths, timeout) -> Vec<PluginEntry>`.

- [ ] **Tests:**
  - `scan_through_the_helper`;
  - `run_renders_through_the_link`;
  - `a_slow_block_misses_its_deadline_and_the_next_one_plays`;
  - `a_crash_is_seen_as_exited`;
  - `the_helper_exits_when_stdin_closes`.
- [ ] Implement. Commit `feat(plugins): plugin host process`.

### Task 5: Engine

**Files:**
- `crates/fk-engine`:
  - `Cargo.toml` (depends on `fk-plugins`);
  - `command.rs`: `RenderCommand::SetPlugin { part, link: Option<Arc<Link>> }`,
    with the old link going through the garbage queue;
  - `output.rs`: group 0's plugin channels send their events to the
    link (ruling 4);
  - `render.rs`:
    - the signal after `drain_input`;
    - the wait and the mix after `out.finish()`;
    - the miss counters;
    - the event `RenderEvent::PluginDropped(part)`;
  - `plugins.rs` (new):
    - `PluginParts`, which owns the conductor side of the host
      processes, polled in `step`;
    - the scan thread;
    - the `plugins.json` cache through `fk-store`;
  - `conductor.rs`:
    - `Command::SetKeyboardPlugin { part, plugin: Option<PluginSound> }`;
    - `Command::ScanPlugins`;
    - capture and recall;
    - the notices;
    - the snapshot's `plugins: Arc<Vec<PluginEntry>>`, `keyboard_plugin_names`
      and `plugin_scan_running`.
- Test: `crates/fk-engine/tests/it/plugins.rs`. It uses
  `fk_plugins::testing::build_test_artifacts`, and passes the host path
  to the conductor through `Conductor::with_plugin_host`.

- [ ] **Tests:**
  - `a_plugin_part_plays_the_plugin`: the output at the right pitch,
    with the sampler silent on that part;
  - `killing_the_host_falls_back_to_the_sampler`;
  - `misses_past_the_limit_fall_back`;
  - `switching_back_to_the_sampler_ends_the_process`;
  - `registrations_keep_the_plugin_and_its_state`;
  - `the_render_does_not_allocate_with_a_plugin`;
  - `scan_lists_the_test_sine`.
- [ ] Implement. Commit `feat(engine): CLAP instruments on the keyboard parts`.

### Task 6: UI

**Files:**
- `crates/fk-app`:
  - `ui/picker.rs`: a "Plugins" group listing `snap.plugins` instruments
    (a part target only). Choosing one sends `SetKeyboardPlugin`.
    "Sampler sound" turns the plugin off.
  - `ui/parts.rs`: the part's button shows the plugin name.
  - `ui/settings/sound.rs`: plugin folders (add or remove) and "Rescan
    plugins".
  - `session.rs` and `services`: the add-folder dialog, and the host
    path next to the executable passed to the conductor.
  - The locales.
- Test: `crates/fk-app/tests/it/ui_main.rs` and `ui_settings.rs`:
  - `choosing_a_plugin_sends_it_for_the_part`;
  - `the_part_shows_its_plugin`;
  - `plugin_folders_and_rescan`.

- [ ] Implement test-first. Commit `feat(app): choose plugin instruments for the keyboard parts`.

### Task 7: Documentation and project files

- [ ] Write the docs:
  - `docs/user/settings.md` and `getting-started.md`: plugins;
  - `docs/user/sounds.md`: CLAP instruments;
  - `docs/technical/architecture.md`: `fk-plugins`, the link protocol,
    the host process and the engine path;
  - `persistence.md`: the fields and `plugins.json`;
  - the spec's "As built (plan 4.5)" notes, including that the schema
    stays 4;
  - CLAUDE.md:
    - the `fk-plugins` row;
    - the `unsafe` exception now in force;
    - the commands to build the helper.
- [ ] Update the project files:
  - `release-please-config.json`: the new crates' `Cargo.lock` entries;
  - run `cargo deny check`.
- [ ] Run the gate. Commit `docs: CLAP instruments`.
