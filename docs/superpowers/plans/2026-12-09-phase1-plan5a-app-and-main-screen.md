# Phase 1 Plan 5a — The App and the Main Screen Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A `fauste-keys` binary that starts the whole engine (render, audio device, conductor, loader, MIDI input), shows the Phase 1 main screen, and lets a player open a style, choose keyboard sounds and play with pedals and the computer keyboard.

**Architecture:** A new crate `fk-app` on the pattern of the sibling project's app crate: a session that wires `Render` + `AudioOut` + `Conductor` + `Loader` + `InputHub` + `Ports` and a services thread (port rescans, config saving, file dialogs); an egui UI that only reads `AppSnapshot` and `Telemetry` through a `Controller` trait and sends `Command`s, drawn inside a panic boundary. The engine gains the few values the screen shows that it does not publish yet. Settings (spec §6.3) are plan 5b.

**Tech Stack:** Rust 2024; eframe/egui 0.37.0, egui_extras 0.37.0, egui-phosphor 0.14.0 (vendored, egui raised to 0.37), rfd 0.18.0, fluent-bundle 0.16.0, unic-langid 0.9.6, sys-locale 0.3.2, tracing-subscriber 0.3.23 (`fmt`, `env-filter`), tracing-appender 0.2.5; dev: egui_kittest 0.37.0, tempfile.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§2.2, §5.3, §6.1, §6.2, §6.4, §7, §8 UI, rules 1, 8, 10, 11).

## Global Constraints

- Every UI string is a Fluent message in `crates/fk-app/locales/en-US/main.ftl` and `es-ES/main.ftl`, same keys and variables (rule 1).
- No keyboard, synthesizer or music-software brand or product names anywhere (rule 2).
- Every user-changeable value is a `Config` field with a default, a range in `validate` and a row in `docs/technical/persistence.md` (rule 4).
- The UI thread never blocks: no file I/O, dialogs, device enumeration or waits (rule 8). Dialogs run on the services thread.
- Nothing plays by itself after a start (rule 10): the session never sends Start, never sets accompaniment or sync start beyond the saved config.
- The About window shows "Fauste Keys by Marc Sánchez Fauste" with its link (rule 11, `NOTICE`).
- `unwrap`, `expect`, `panic` denied outside tests; `unsafe` forbidden.
- Panics unwind (workspace profile): a UI panic is caught per frame (spec §6.4).

## Review Focus

1. A UI panic in any panel: audio and pedals keep working; the recovery banner shows and "Restart interface" brings the screen back. (T6 test `a_panicking_frame_shows_the_recovery_banner`.)
2. The app starts with no audio device and no MIDI port: the window opens, the status shows both as missing, and plugging them in later works with no restart. (T5 test `starts_with_no_device_and_no_port`.)
3. A corrupt or missing `config.json` or `soundmap.json`: defaults are used, a backup is kept, one notice is shown. (T5 test `a_corrupt_config_starts_with_defaults`.)
4. Quitting while a big library loads: the window closes at once, the config is saved. (T5 test `quitting_saves_and_does_not_wait_for_loads`.)
5. A style file the parser refuses, a SoundFont over the memory limit: the notice names the file and the reason in the interface language. (T1 test `load_errors_are_typed`, T9 test `notices_are_localised`.)

---

### Task 1: What the screen needs from the engine

**Files:**
- Modify: `crates/fk-engine/src/telemetry.rs`, `render.rs`, `snapshot.rs`, `conductor.rs`, `loader.rs`
- Modify: `crates/fk-model/src/config.rs` (log limits)
- Test: `crates/fk-engine/tests/it/conductor.rs`, `loader.rs`, `render.rs`; `crates/fk-model/tests/it/config.rs`

**Interfaces:**
- Produces:
  - `Telemetry::pending() -> u32` (the pending section's `Section::index`, `u32::MAX` for none) and `Telemetry::keys() -> [u64; 2]` (the keys held on the input, bit k of `keys[k / 64]`).
  - `pub enum LoadError { TooLarge { limit: u64 }, NotASoundFile, Unreadable(String), Invalid(String) }` in `fk_engine::loader`; `Loaded::{Style,Source}::result` use it.
  - `pub struct Notice { pub file: String, pub error: LoadError }`; `AppSnapshot::messages: Vec<Notice>`.
  - `AppSnapshot::zones: ZoneSettings`, `AppSnapshot::part_volumes: [u8; 4]` (CC7 per keyboard part, default 100), `AppSnapshot::group_volumes: [f32; 3]` (keyboard, style, song; default 1.0).
  - `Config::limits.log_file_mb: u32` (10; 1..=100), `limits.log_files: u32` (5; 1..=50), `limits.max_crash_reports: u32` (20; 1..=200).

- [x] **Step 1: Write the failing tests**
  - `render::telemetry_publishes_pending_and_held_keys`: load a style, start, request `Variation(B)`; after one block `pending() == Section::Main(B).index()`; a note-on key 60 on the input sets bit 60 of `keys()`, its note-off clears it.
  - `loader::load_errors_are_typed`: a `.txt` source → `LoadError::NotASoundFile`; a style over `max_bytes` → `TooLarge { limit }`; a missing file → `Unreadable(_)`; a broken SF2 → `Invalid(_)`.
  - `conductor::the_snapshot_shows_zones_and_volumes`: `SetZones` with split 60 and Right 2 on, `SetPartVolume{Right2, 80}`, `SetGroupVolume{1, 0.5}` → the snapshot holds them.
  - `config::log_limits_have_defaults_and_ranges`: defaults 10, 5, 20; 0 and 1000 clamp with a warning each.
- [x] **Step 2: Run them, expect compile errors or failures.** `cargo test -p fk-engine --test it` and `cargo test -p fk-model --test it config::`.
- [x] **Step 3: Implement.** The render publishes `transport.pending()` and keeps a `[u64; 2]` of held input keys updated as input events are applied (no allocation). `load_style_file`/`load_source_file` return `LoadError`; parser errors become `Invalid(e.to_string())`. The conductor stores `zones`, part and group volumes as it sends them. Add the three limits with rows in `persistence.md`.
- [x] **Step 4: Run the tests, expect PASS; run the gate.**
- [x] **Step 5: Commit** `feat(engine): publish what the main screen shows`.

### Task 2: The `fk-app` crate

**Files:**
- Create: `crates/fk-app/Cargo.toml`, `src/lib.rs`, `src/main.rs`, `src/cli.rs`, `crates/fk-app/assets/fonts/{Inter-400,Inter-500,Inter-600}.ttf`, `assets/fonts/OFL.txt`, `assets/licenses/Phosphor-MIT.txt`, `vendor/egui-phosphor/` (with `VENDORED.md`), `crates/fk-app/tests/it/{main.rs,cli.rs}`
- Modify: workspace `Cargo.toml` (members, dependencies, `[patch.crates-io] egui-phosphor`, `exclude = ["fuzz", "vendor"]`), `release-please-config.json` (extra-files), `deny.toml` if a licence needs allowing

**Interfaces:**
- Produces: `fk_app::cli::{parse(args) -> Result<Invocation, String>, usage() -> String}`, `Invocation::{Run, Version, Help}`; `fk_app::APP_ID = "fauste-keys"`.

- [x] **Step 1: Failing tests** `cli::version_and_help_flags` (`--version`, `-V`, `--help`, `-h`), `cli::unknown_flag_is_an_error`.
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Create the crate.** Binary `fauste-keys` (`[[bin]] path = "src/main.rs"`), `license.workspace = true`; dependencies: fk-model, fk-midi, fk-store, fk-engine, fk-backends, fk-control, fk-synth, fk-style, arc-swap, crossbeam-channel, tracing, tracing-subscriber, tracing-appender, eframe (`default-features = false`, features `accesskit`, `default_fonts`, `glow`, `wayland`, `x11`, `persistence`), egui, egui_extras, egui-phosphor (`regular`, `fill`), rfd, fluent-bundle, unic-langid, sys-locale; Linux-only `winit` with `wayland-csd-adwaita`. Copy the fonts, their OFL and the vendored egui-phosphor (MIT OR Apache-2.0, egui raised to 0.37, `VENDORED.md` saying why) from the sibling project. `main.rs` handles `--version`/`--help` only in this task.
- [x] **Step 4: Tests PASS; gate; `cargo deny check`.**
- [x] **Step 5: Commit** `feat(app): the fauste-keys binary`.

### Task 3: Interface strings

**Files:**
- Create: `crates/fk-app/src/i18n.rs`, `locales/en-US/main.ftl`, `locales/es-ES/main.ftl`, `tests/it/i18n.rs`

**Interfaces:**
- Produces: `I18n::new(language: Option<&str>) -> I18n` (`None` follows `sys-locale`, unknown falls back to en-US), `tr(&self, key) -> String`, `tr_args(&self, key, &[(&str, FluentValue)]) -> String`, `LOCALES: &[Locale{tag, name, source}]` (en-US first); `notice_text(&I18n, &Notice) -> String`.

- [x] **Step 1: Failing tests:** `every_locale_has_the_english_keys_and_variables` (parse each file; same message ids, same `$variables` per message); `unknown_language_falls_back_to_english`; `a_missing_key_shows_the_key`; `notices_are_localised` (`TooLarge{limit}` in es-ES contains the limit in MiB and no English).
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Implement** on the sibling project's `i18n.rs` pattern (bundles built once, Unicode isolation marks off). Strings for every later task are added in the task that uses them; this task adds the notice messages (`notice-too-large`, `notice-not-sound-file`, `notice-unreadable`, `notice-invalid`) and the app name.
- [x] **Step 4: PASS; gate.**
- [x] **Step 5: Commit** `feat(app): interface strings in English and Spanish`.

### Task 4: Logging and crash reports

**Files:**
- Create: `crates/fk-app/src/logging.rs`, `src/crash.rs`, `tests/it/crash.rs`, `tests/it/logging.rs`

**Interfaces:**
- Produces: `logging::init(dir: &Path, file_mb: u32, files: u32) -> Option<LogGuard>` (rotating file, `RUST_LOG` filter, default `info`; `None` when the folder cannot be written, logging then goes to stderr); `crash::install_panic_hook(dir: PathBuf, max_reports: u32)`; `crash::write_report(dir, &PanicInfo-like fields) -> Option<PathBuf>` testable without panicking the process.

- [x] **Step 1: Failing tests:** `a_report_names_version_thread_and_message`; `reports_stop_at_the_cap` (cap 2, three reports → two files); `logs_rotate_at_the_size_limit` (write past 1 MB with limit 1, at most `files` files remain).
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Implement** after the sibling's `crash.rs` and `logging.rs`, reading the limits from `Config::limits` (Task 1). Crash files are `logs/crash-<unix-seconds>.txt`.
- [x] **Step 4: PASS; gate.**
- [x] **Step 5: Commit** `feat(app): rotating log and crash reports`.

### Task 5: The session and the services thread

**Files:**
- Create: `crates/fk-app/src/session.rs`, `src/services.rs`, `tests/it/session.rs`, `tests/it/support.rs`

**Interfaces:**
- Consumes: `Conductor::new/spawn`, `AudioOut::new`, `CpalDevice`, `Loader::spawn`, `InputHub::new`, `Ports::new`, `MidirSystem`, `fk_store::{AppPaths, load_config, save_config, load_sound_map}`.
- Produces:
  - `pub trait Dialogs: Send { fn open_style(&mut self) -> Option<PathBuf>; fn add_sources(&mut self) -> Vec<PathBuf>; }` (`RfdDialogs` in the app, a fake in tests).
  - `pub enum ServiceRequest { OpenStyle, AddSources, Quit }`.
  - `pub struct Session { pub handle: ConductorHandle, pub requests: Sender<ServiceRequest>, pub hub: Arc<InputHub>, .. }`; `Session::start(paths: AppPaths, device: Box<dyn Device>, midi: Box<dyn MidiSystem>, dialogs: Box<dyn Dialogs>, mode: ClockMode) -> Session`; `Session::shutdown(self)` (sends `Quit`, joins the services and conductor threads, saves the config).
- Wiring: the hub's sink pushes `InputEvent { message, arrival_us }` into the render's input producer (behind the hub's lock); the render is shared as `SharedRender` with `AudioOut` on the configured rate and buffer; the conductor is spawned with `tuning.conductor_tick_ms`; the services thread every `tuning.conductor_tick_ms` rescans ports (sending `Command::SetPorts(ports.status())` when it changed), applies `hub.set_switch` from the snapshot's config, saves the config when `config_revision` grew (atomic, `limits.backup_count` backups), and runs dialogs it is asked for, sending `OpenStyle`/`AddSource`.

- [x] **Step 1: Failing tests** (fake device that opens or refuses, fake MIDI system, fake dialogs, `FAUSTE_KEYS_HOME`-style temp dir through `AppPaths::from_home`):
  - `starts_with_no_device_and_no_port`: device refuses, no ports → snapshot audio `Lost`, ports empty; the device appears and the port appears → `Running`, the port listed, within a bounded wait on the snapshot (no sleeps: poll with a deadline).
  - `nothing_plays_after_start`: a config with a source and `sync_start = true`; after start the render position is `None` and no note-on was rendered.
  - `a_corrupt_config_starts_with_defaults`: `config.json` = `{` → defaults, a `.bak` kept.
  - `a_learned_binding_is_saved`: `Learn(Fill)`, a pedal press through the hub → `config.json` on disk holds the binding.
  - `open_style_runs_the_dialog_off_the_ui_thread`: `ServiceRequest::OpenStyle` with a fake dialog returning a style file → the snapshot's style is it.
  - `quitting_saves_and_does_not_wait_for_loads`: a fifo source (Unix) blocks the loader; `shutdown` returns within 5 s and the config is on disk.
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Implement** after the sibling's `session.rs`/`services.rs`. MIDI input goes through `InputHub::receive`; the computer keyboard goes through `ConductorHandle::send(Command::Control)` from the UI.
- [x] **Step 4: PASS; gate.**
- [x] **Step 5: Commit** `feat(app): the session and the services thread`.

### Task 6: UI foundation: controller, theme, panic isolation, About

**Files:**
- Create: `crates/fk-app/src/ui.rs`, `src/ui/{controller.rs,theme.rs,shell.rs,about.rs,fonts.rs}`, `tests/it/ui_shell.rs`, `tests/it/fake.rs`

**Interfaces:**
- Produces:
  - `pub trait Controller: Send + Sync { fn snapshot(&self) -> Arc<AppSnapshot>; fn telemetry(&self) -> &Telemetry; fn send(&self, cmd: Command) -> bool; fn request(&self, r: ServiceRequest) -> bool; }`, implemented for the session; `FakeController` in tests records commands and requests and serves a settable snapshot and telemetry.
  - `Shell::new(app: AppUi)`, `Shell::ui(&mut self, ui)`, `Shell::degraded() -> bool`; `AppUi::new(controller: Arc<dyn Controller>, i18n: I18n)`.
  - `theme` constants (dark background, accent, lit/pending/unavailable section colours); `fonts::install(ctx)` (Inter + Phosphor).
- [x] **Step 1: Failing kittest tests:** `a_panicking_frame_shows_the_recovery_banner` (an `AppUi` test hook that panics once → banner with `ui-crashed` text; clicking `ui-restart` draws the main screen again; no command lost); `about_shows_the_attribution` (the About window contains "Fauste Keys by Marc Sánchez Fauste" and the link).
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Implement** after the sibling's `shell.rs`, `theme.rs` and `about.rs`; the crash banner writes nothing to the audio side.
- [x] **Step 4: PASS; gate.**
- [x] **Step 5: Commit** `feat(app): the interface shell, theme and About`.

### Task 7: Header, sections and transport

**Files:**
- Create: `crates/fk-app/src/ui/{app.rs,header.rs,sections.rs,format.rs}`, `tests/it/ui_main.rs`

**Interfaces:**
- Consumes: `AppSnapshot::{style, transport, audio, ports}`, `Telemetry::{tempo, bar, beat, section, pending, chord}`, `TransportView::transpose`.
- Produces: the top two rows of spec §6.2: style button (sends `ServiceRequest::OpenStyle`), tempo `−`/`+`/Tap (`Control(TempoDown/TempoUp/TapTempo)`), "Bar n · b/N", chord name, transpose `−`/`+`, MIDI and Audio dots; INTRO 1–3, MAIN A–D, FILL, BREAK, ENDING 1–3 (`Transport(Request::…)`), ACMP, SYNC START, SYNC STOP, START/STOP.
- [x] **Step 1: Failing kittest tests:** `sections_the_style_lacks_are_disabled`; `the_current_section_is_lit_and_the_pending_one_marked` (accessible state or label suffix the test can read); `clicks_send_transport_requests` (Main B → `Request::Variation(B)`, START/STOP → `Request::StartStop`, Tap → `Control(TapTempo)`); `the_header_shows_tempo_bar_and_chord` (telemetry 12 000, bar 12, beat 3, a G minor seventh → "♩=120", "Bar 12 · 3", "Gm7"); `the_style_button_asks_the_services_thread`.
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Implement.** Chord names use the spec §1.3 symbols; `format.rs` holds the pure formatting functions (tested directly).
- [x] **Step 4: PASS; gate.**
- [x] **Step 5: Commit** `feat(app): the header, sections and transport`.

### Task 8: Parts, volumes and the on-screen keyboard

**Files:**
- Create: `crates/fk-app/src/ui/{parts.rs,keyboard.rs}`; Modify: `tests/it/ui_main.rs`

**Interfaces:**
- Consumes: `AppSnapshot::{keyboard, zones, part_volumes, group_volumes, style_sounds, transport.mutes}`, `Telemetry::keys`.
- Produces: RIGHT 1 / RIGHT 2 / LEFT rows (sound name opens the picker of Task 9, on/off sends `SetZones` with the part bit, a volume slider sends `SetPartVolume`); STYLE PARTS mutes (`Transport(Request::ToggleMute(p))`); Keyboard/Style/Master volumes (`SetGroupVolume` for groups 0 and 1; Master sends `SetConfig` with `sound.master_volume`); an 88-key keyboard (A0–C8) with held keys lit, the chord zone tinted, the split point draggable (drag end sends `SetZones` with the new split).
- [x] **Step 1: Failing kittest tests:** `part_switches_send_zones`; `style_part_mutes_toggle`; `held_keys_are_lit` (telemetry keys bit 60 → key C4 drawn lit: the keyboard widget exposes `lit_keys()` for tests); `dragging_the_split_point_sends_zones_once` (one command on release, not per frame).
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Implement.**
- [x] **Step 4: PASS; gate.**
- [x] **Step 5: Commit** `feat(app): keyboard parts, volumes and the on-screen keyboard`.

### Task 9: Status bar, sound picker and computer-keyboard shortcuts

**Files:**
- Create: `crates/fk-app/src/ui/{status.rs,picker.rs,shortcuts.rs}`; Modify: `tests/it/ui_main.rs`

**Interfaces:**
- Consumes: `AppSnapshot::{audio, substitutions, messages, sources, counters, config.controls.shortcuts}`, `Telemetry::{voices, load_permille}`.
- Produces: the status bar of spec §6.2 (voices of `sound.max_voices`, CPU %, latency = buffer / rate in ms, xruns, "n sounds substituted ▸" with a list, the latest notice with a list, PANIC → `Control(Panic)`); a sound picker window listing every source's presets grouped by General MIDI family (program / 8; banks ≥ 128·120 as drum kits) with a search field, choosing sends `SetKeyboardSound`; `shortcuts::action_for(&[Shortcut], egui::Key, modifiers) -> Option<ControlAction>` mapping the config's key names (`Space`, `F1`…`F12`, `ArrowUp`…, `Escape`, letters) to actions, ignored while a text field has focus.
- [x] **Step 1: Failing tests:** `status_shows_counters_and_substitutions`; `notices_are_localised` (an es-ES UI shows the Spanish notice text); `picker_groups_by_family_and_filters` (pure function over a preset list, then a kittest click sends `SetKeyboardSound`); `shortcuts_map_the_defaults` (Space → StartStop, F5 → Fill, Escape → Panic) and `shortcuts_wait_while_typing`.
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Implement.**
- [x] **Step 4: PASS; gate.**
- [x] **Step 5: Commit** `feat(app): status bar, sound picker and shortcuts`.

### Task 10: The window, and documentation

**Files:**
- Modify: `crates/fk-app/src/main.rs`; Create: `docs/user/getting-started.md`; Modify: `README.md`, `docs/user/README.md`, `docs/technical/architecture.md` (an "The app" section, the crate table row), `docs/technical/testing.md` (UI tests), `CLAUDE.md` (commands: `cargo run -p fk-app`), the spec if anything changed.

- [x] **Step 1: Failing test** `cli::run_starts_and_stops_headless` is not possible without a display; instead `session::the_binary_wiring_starts_on_the_null_paths` drives the same `start_app(paths, …)` function `main` calls, with fakes, and checks it returns a session and shuts down.
- [x] **Step 2: Run, expect FAIL.**
- [x] **Step 3: Implement `main`:** parse the CLI, resolve `AppPaths` (exit with a message when there is no home), read the log limits, start logging and the panic hook, start the session with `CpalDevice`, `MidirSystem`, `RfdDialogs`, then `eframe::run_native` with the window size kept between runs; closing the window calls `Session::shutdown`. Write the user guide (install, first start, add a SoundFont, open a style, play, pedals, shortcuts) in English, and the technical section.
- [x] **Step 4: Gate; run the app once by hand with `FAUSTE_KEYS_HOME` set to a scratch folder and record in the ledger what was seen (no sound is played by the agent).**
- [x] **Step 5: Commit** `feat(app): the main window` and `docs: the app and the getting-started guide`.

## Execution notes

Executed inline. Where the code differs from the steps above, the code
and these notes are the record:

- **Session.** `Session::start(paths, Devices)` and
  `Session::start_loaded(paths, LoadedConfig, Devices)`, with
  `fk_app::start_app(paths, loaded, make_devices)` for the binary.
  `ServiceRequest` is `{ OpenStyle, AddSources }`; quitting is a private
  `Request::Quit`. `shutdown` calls `ConductorHandle::shutdown` (a stop
  flag plus `Command::Shutdown`), joins the conductor, then sends Quit to
  the services thread, which saves. The loader no longer joins its
  threads on drop, so a load in progress is not waited for. File dialogs
  run on a detached thread, one at a time, so quitting never waits for an
  open dialog.
- **Crash reports.** `Reports::new(dir, max)`, `Reports::write(thread,
  message, location)` and `install_panic_hook(Arc<Reports>)`; files are
  `logs/crash-<unix-nanoseconds>.txt`.
- **Dependencies and features.** fk-app does not depend on fk-style. It
  has a `test-hooks` feature (`AppUi::fail_next_frame`), and fk-engine a
  `testing` feature (`telemetry_set`). The test
  `telemetry_publishes_pending_and_held_keys` is in fk-engine's
  `sequencer.rs`.
- **Header.** The tempo reads "120 BPM" (the interface font has no note
  glyph); chord names use ASCII accidentals. Spec §6.2 says the same.
- **Picker.** It also adds sound libraries ("Add sound libraries…").
  SoundFont kits (bank 128) are grouped as drums.
- **Final review fixes.** The screen redraws every `ui.refresh_ms`
  (default 33, 10..=1000) so held keys, bar and chord follow the playing;
  load errors are typed further (`OverMemory`, `NotFound`,
  `PermissionDenied`, `Damaged`) and worded per variant; a damaged
  configuration or sound map is shown as a notice (`Command::Notice`);
  Escape closes About without sending Panic.
- **First start.** On Linux the first start adds a General MIDI SoundFont
  from `/usr/share/sounds/sf2` or `/usr/share/soundfonts`
  (`fk_app::first_start`), the item plan 3b deferred to this plan.
