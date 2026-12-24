# Plugin instruments

CLAP and VST3 instruments, each in a helper process (`fk-plugins`).

## CLAP instruments

A keyboard part can play a CLAP instrument instead of its sampler
sound (`sound.keyboard_plugins`, `PartSettings::plugin`; the sampler
sound stays as the fallback). Each plugin runs in a
`fauste-keys-plugin-host` process, so a crash or a stall costs only its
part.

- **The link** (`fk_plugins::link`). One mapped file per plugin of
  32-bit words, every one accessed atomically: a header (magic, version,
  `max_block`, `max_events`, the `request` and `done` sequence numbers,
  frames, event count, stop), the block's events (frame; status, data
  and length packed), and two channels of `max_block` `f32` bits. The
  app side (`is_idle`, `begin`, `push_event`, `request`, `wait`,
  `read_audio`, `stop`) never allocates or takes a user-space lock;
  `wait` spins until a deadline, and `request` makes one non-blocking
  system call, the host's wake-up (`wake`): a futex wake on the shared
  `request` word on Linux (no sleeping lock), a named semaphore on
  Windows (the link header carries its process id and number), and on
  macOS a named pipe beside the link file written with `O_NONBLOCK`
  (the kernel briefly serialises it with the helper's read; the
  address-based waits that avoid this are recent or private there). The host spins 50 µs, then
  waits on the wake-up in the kernel (checking for a stop every 20 ms),
  as sleeping in short steps wakes milliseconds late on a busy system;
  without a wake-up it falls back to yielding, then 100 µs sleeps. The
  helper's audio thread asks for real-time priority
  (`audio_thread_priority`, best effort).
- **The helper.** `scan <file>…` prints one JSON line per instrument
  (`clap::scan_file`); `run --link --plugin --id --rate --block` loads
  the plugin (`clap::Instance`: entry, factory, `init`, `activate`),
  prints `ready` or `error <text>`, and runs two threads, as CLAP's
  thread rules ask. The audio thread serves the link through a
  `clap::Processor` (`start_processing` on its first block,
  `stop_processing` when it ends; notes as CLAP note events, other
  channel messages as MIDI events; the first output port's first two
  channels). The main thread answers stdin's `state`, `load <base64>`,
  `show` and `hide`, and runs the host services a plugin asks for
  (`clap/host.rs`: thread check, timers, file descriptors to watch on
  Unix through `poll`, main-thread callbacks, window requests) every
  5 ms or sooner. It ends on `quit` or when the link is stopped, and
  500 ms after stdin closes (the app is gone) even if the plugin hangs;
  a scanning helper watches its stdin the same way. A failed `init` or
  `activate` undoes only the steps that succeeded.
- **The window** (the helper's `window` module). `show` creates the
  plugin's view for the system's window API (X11, Win32, Cocoa) and
  puts it in a winit window of the helper's, titled with the plugin's
  name, sized by the plugin (pixels; logical points on macOS) and
  resizable when it says so; the event loop is made on the first
  embedded window (X11 forced on Linux, so a Wayland desktop uses
  XWayland) and pumped by the main loop. A plugin with only a floating
  window opens that. Resizes go both ways (`adjust_size`, `set_size`;
  the plugin's `request_resize`; a fixed-size view and a minimised
  window's zero size are left alone). On Windows and macOS a floating
  window gets the event loop too, whose pump dispatches its messages.
  The close button, `hide` and the
  plugin's own `closed` all end in `window closed` (view destroyed
  before its window); `window shown` and `window error <text>` answer
  `show`. The client keeps `window …` lines apart from the state and
  load answers (`HostProcess::take_window_news`).
- **The render** (`plugin_out`). `Output::emit` sends a plugin part's
  notes to its `PluginSlot` instead of the synth; CC 0, 7, 10, 11, 32,
  91, 93 and program changes stay with the synth channel, whose state
  gives the mix its level, pan and sends; other controllers, pitch bend
  and pressure go to both. A chunk: `begin` opens each link that is
  idle (events of a block the plugin is still busy with wait in a
  backlog of `tuning.plugin_events_per_block` events, the link's own
  capacity too); after `drain_input`, `signal_plugins` requests the
  chunk; the synth renders the rest; after `finish`, `mix_plugins` waits
  up to `tuning.plugin_deadline_ratio` of the chunk's duration and adds
  the plugin's audio to the dry, reverb and chorus buses at the
  channel's `mods()` and the keyboard group's gain (no insert effect on
  a plugin part). Only the block asked for in this chunk is ever mixed.
  A block not ready in time, or not asked because the plugin was still
  busy at the chunk's start, is silent and counts as a miss;
  `tuning.plugin_misses_to_drop` in a row sends
  `RenderEvent::PluginDropped`. `RenderCommand::SetPlugin` swaps a
  part's link (the old one leaves as `Garbage::PluginLink`) and ends the
  sampler's notes on the channel when a plugin takes over.
- **The conductor** (`plugins::Plugins`). `SetKeyboardPlugin` stores
  the choice and starts a helper (`HostProcess`) on a new link file
  (`create_new`, written whole) in a folder only this user may enter
  (`link::private_dir`, a new name under the temporary directory); a
  saved state is sent right after the start, so the first blocks may
  play before it is restored. Each round polls the processes: a ready
  one is given to the render (`SetPlugin`); one that failed or exited,
  like a `PluginDropped` event for a part that is live, makes the part
  fall back: the link is taken back, the choice cleared and a `Notice`
  (`LoadError::PluginFailed` or `PluginStopped`) shown.
  `SetPluginWindow { part, open }` asks the part's helper for its window
  (only while the plugin plays); `keyboard_plugin_windows` in the
  snapshot follows the helper's news; when the window closes, and for
  every playing plugin at `Shutdown`, the part's state is read back into
  `sound.keyboard_plugins` (a config change, saved; a plugin that does
  not answer in time keeps what was kept before), and a window that cannot open gives `LoadError::PluginWindow`.
  When the helper
  itself cannot start (missing, no link file) the notice shows but the
  choice is kept; a scan without the helper keeps the old list. Processes end on a short-lived thread
  (`HostProcess` drop: `quit`, then kill after 200 ms). Storing a
  registration asks each plugin for its state (up to 500 ms); recalling
  one restarts the part's plugin when it differs. `ScanPlugins` runs
  `client::scan` on a thread (one helper process per `.clap` file,
  `tuning.plugin_scan_timeout_ms` each, at most `limits.plugin_scan_files`
  files) over `plugins.folders`, the system's CLAP folders and
  `CLAP_PATH`; the snapshot carries `plugins`, `plugins_revision`,
  `plugin_scan_running` and `keyboard_plugins_live`. `AddPluginFolder` and
  `RemovePluginFolder` edit `plugins.folders` (kept across `SetConfig`,
  like the library folders). The app keeps the
  list in `plugins.json` and hands it back with `SetPluginList` at
  start. `Conductor::set_plugin_host` chooses the helper (by default the
  one next to the running program).

## VST3 instruments

A keyboard part can play a VST3 instrument the same way (Phase 7): the
helper, the link, the client and the engine do not tell the formats
apart. `plugin::Instrument` (and its `Processor`) forwards to
`clap::Instance` or `vst3::Instance` by the plugin's path: one with a
`.vst3` component is VST3 (`vst3::is_vst3`). A VST3 plugin is kept by its
bundle path, or its single-file module on Windows.

- **The module** (`vst3::module`). The library for this system inside
  the bundle (`Contents/<arch>-linux/<name>.so`,
  `Contents/<arch>-win/<name>.vst3`, `Contents/MacOS/<name>`), loaded
  with its entry (`ModuleEntry` with the library handle, `InitDll`, or
  `bundleEntry` with a `CFBundle`) and its exit called after the factory
  is released.
- **Scan.** Every "Audio Module Class" of the factory; with
  `IPluginFactory2`, an "Instrument" sub-category marks an instrument and
  a class vendor replaces the factory's. The id is the class id as 32
  hex digits.
- **Instance.** The component is created and initialised with the host
  (`IHostApplication`; it makes no objects for the plugin); the
  controller is the component itself or its own class, then connected
  through both connection points, given a component handler and the
  component's state. Buses: the first output stereo (a plugin that
  refuses keeps its own arrangement), the other outputs and all inputs
  inactive with silent buffers, the first event input active; 32-bit
  samples, real-time processing, then active. The controller's MIDI
  mapping is read once into a table per channel (controllers 0–127,
  channel pressure, pitch bend).
- **Processor.** On the audio thread: `setProcessing` when made and when
  dropped; per block, notes into a preallocated `IEventList`, mapped
  controllers and the editor's edits (the handler's `performEdit`,
  taken with `try_lock`) into preallocated `IParameterChanges`, a
  `ProcessContext` that counts samples, then the first output bus's
  first two channels (one channel heard on both sides).
- **State** is `FKV3`, then the component's and the controller's
  streams, each a little-endian length and its bytes.
- **View.** `createView("editor")` for the system's window type, a frame
  (`IPlugFrame`) that reports resizes, and on Linux the frame's
  `IRunLoop`, whose descriptors and timers the main loop's `tick` serves.
