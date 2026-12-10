# Plugin Window Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A plugin part's own window opens from its strip, and what the
player changes in it stays with the part.

**Architecture:** The helper splits into a main thread (plugin
main-thread calls, host services, the window, stdin commands) and an
audio thread (the link and `process`). The window is a winit top-level
window with the plugin's view embedded, or the plugin's floating window.
The helper reports `window shown|closed|error <why>`; the conductor
reads the state back on `closed` and stores it in the part's choice.

**Tech Stack:** Rust, clap-sys 0.6, winit 0.30 and raw-window-handle 0.6
(already in the lockfile through the UI), libc `poll` on Unix.

**Spec:** `docs/superpowers/specs/2026-12-10-phase4-better-sound-design.md`
§4.6 (and §4.5 with its "As built").

> **As built:** `open_window(parent)` became `create_window(scale)` plus
> `attach_window(parent)` (CLAP creates the view before its parent
> exists), and `window_size_changed` became `window_resized`. The
> windowless test uses a new variant, `fauste-keys.test-sine-plain`. The
> helper ticks every 5 ms. The dependencies are winit (features `rwh_06`
> and `x11`, which re-exports raw-window-handle) and, on Unix, `libc`.
> The message ids are `plugin-window-button`, `plugin-window-of` and
> `notice-plugin-window`.

## Global Constraints

- `unsafe` only in `fk-plugins` and `test-sine`, each use with
  `#[allow(unsafe_code)]` and `// SAFETY:` (CLAUDE.md rule 6).
- No `unwrap`/`expect`/`panic` outside tests; `get` instead of indexing.
- The render path is untouched: no allocation, lock, I/O or panic there.
- Every new UI string in en-US and es-ES.
- No brand or product names anywhere.

## Review Focus

- A plugin whose window asks to resize, or that the user resizes: the
  window and the view agree, and nothing loops.
- The window open when the part's plugin changes, falls back or the app
  quits: the window goes with its helper; nothing is left on screen.
- A state request while the plugin is busy rendering: answered without
  missing blocks (main thread, not the audio thread).
- No display (a server, CI): a notice, never a crash of the helper.
- Two clicks on the toggle in a row: one window, never two.

---

### Task 1: Threads and host services in the CLAP wrapper

**Files:**
- Modify: `crates/fk-plugins/src/clap.rs`, `crates/fk-plugins/Cargo.toml`
- Create: `crates/fk-plugins/src/clap/host.rs` (host services) or keep
  in `clap.rs` if it stays small
- Modify: `crates/fk-plugins/test-sine/src/lib.rs`
- Test: `crates/fk-plugins/tests/it/clap.rs`

**Interfaces:**
- Produces:
  - `Instance::load` no longer starts processing; `Instance: Sync`;
    main-thread methods take `&self`: `save_state`, `load_state`,
    `name() -> &str`.
  - `Instance::processor(&self) -> Processor<'_>`;
    `Processor::process(&mut self, frames, events, l, r)` starts
    processing on its first call (on the calling thread, the audio
    thread) and its drop stops it.
  - `Instance::tick(&self, wait: Duration)`: runs a requested
    main-thread callback, due timers and ready file descriptors, waiting
    at most `wait` for them.
  - `Instance::open_window(&self, parent: Option<WindowParent>) ->
    Result<WindowKind, PluginError>` (`WindowParent::{X11(u64),
    Win32(isize), Cocoa(*mut c_void)}`; `None` asks for a floating
    window; `WindowKind::{Embedded{width, height, resizable},
    Floating}`), `close_window(&self)`, `window_size_changed(&self, w, h)
    -> Option<(u32, u32)>` (adjusted size), `take_window_news(&self) ->
    Vec<WindowNews>` (`Resize(w, h)`, `Closed`).

- [ ] **Step 1: Failing tests** in `tests/it/clap.rs`:
  `process_runs_off_the_main_thread` (test-sine aborts when `process`
  runs on the thread that loaded it; render in a scoped thread and get
  sound), `a_floating_window_ticks_and_closes` (open_window(None) →
  `Floating`; tick until `take_window_news` has `Closed`, within 2 s;
  `save_state` is then `[42]`), `a_plugin_without_a_window_is_an_error`
  (strict variant: `open_window(None)` is `Err`). Existing tests move
  `process` calls into a scoped thread.
- [ ] **Step 2: Run, expect FAIL** (`cargo test -p fk-plugins --test it clap::`).
- [ ] **Step 3: Implement.** Host data behind `clap_host::host_data`:
  main and audio thread ids, a callback flag, timers
  (`register_timer`/`unregister_timer`, ids from 1), fds
  (`register_fd`/`modify_fd`/`unregister_fd`, Unix), window news.
  Extensions served: `clap.thread-check`, `clap.timer-support`,
  `clap.posix-fd-support` (Unix), `clap.gui`. Test-sine: thread check in
  `process`; `clap.gui` floating only (create registers a 10 ms timer;
  after 3 ticks while shown it sets its state byte to 42 and calls
  `closed(false)`); the strict variant has no gui.
- [ ] **Step 4: Run, expect PASS**; whole `fk-plugins` suite.
- [ ] **Step 5: Commit** `feat(plugins): run plugins on two threads with host services`.

### Task 2: The helper's window and protocol

**Files:**
- Modify: `crates/fk-plugins/src/bin/fauste-keys-plugin-host.rs`,
  `crates/fk-plugins/src/client.rs`, `crates/fk-plugins/Cargo.toml`
  (winit, raw-window-handle)
- Test: `crates/fk-plugins/tests/it/host.rs`

**Interfaces:**
- Consumes: Task 1.
- Produces: protocol lines `show`, `hide` (app → helper);
  `window shown`, `window closed`, `window error <why>` (helper → app,
  at any time). `HostProcess::show_window(&mut self) -> bool`,
  `hide_window(&mut self) -> bool`, `take_window_news(&mut self) ->
  Vec<WindowNews>` (`client::WindowNews::{Shown, Closed, Failed(String)}`).
  Window lines never break a state or load answer.

- [ ] **Step 1: Failing tests:** `a_window_shows_closes_and_keeps_its_change`
  (show → `Shown`, then `Closed`; `request_state` is `[42]`),
  `hide_closes_the_window` , `a_state_answer_while_blocks_run` (state
  requested while blocks are served on another thread: answered, every
  block completes in time), `no_window_is_a_failure` (strict variant:
  `Failed`).
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement.** Audio thread: the link loop of plan 4.5.
  Main thread: stdin commands, `Instance::tick(10 ms)`, window news, and
  winit `pump_app_events(Duration::ZERO)` once an embedded window was
  asked for (event loop made on first need, X11 forced on Linux; failure
  → `window error`). Embedded: winit window titled with the plugin's
  name, sized from the plugin, resizable when it says so; resize both
  ways; close button and `hide` both close and report `window closed`.
- [ ] **Step 4: Run, expect PASS.**
- [ ] **Step 5: Commit** `feat(plugins): open a plugin's window from the helper`.

### Task 3: The window in the engine and the UI, and docs

**Files:**
- Modify: `crates/fk-engine/src/{plugins,conductor,snapshot,loader}.rs`,
  `crates/fk-app/src/{ui/parts.rs,i18n.rs}`, both locale files, docs
  (`docs/user/sounds.md`, `docs/technical/architecture.md`, the spec's
  "As built (plan 4.6)", README status)
- Test: `crates/fk-engine/tests/it/plugins.rs`, `crates/fk-app/tests/it/ui_main.rs`

**Interfaces:**
- Consumes: Task 2.
- Produces: `Command::SetPluginWindow { part, open: bool }`;
  `Snapshot::keyboard_plugin_windows: [bool; 4]`;
  `LoadError::PluginWindow(String)`; message ids `part-plugin-window`,
  `notice-plugin-window`.

- [ ] **Step 1: Failing tests:** `closing_the_window_keeps_the_change`
  (open → snapshot shows it open → it closes by itself → closed in the
  snapshot and `keyboard_plugins[0].state` is `Some("Kg==")`),
  `a_plugin_without_a_window_gives_a_notice`, and in the UI
  `a_plugin_part_has_a_window_toggle` (sends `SetPluginWindow`).
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement**; the window state goes when the plugin
  stops.
- [ ] **Step 4: Run the whole gate.**
- [ ] **Step 5: Commit** `feat(app): open a plugin part's window from its strip`.
