# Phase 4 — Better sound (design)

This is the design of roadmap Phase 4 of
[`2026-12-08-fauste-keys-design.md`](2026-12-08-fauste-keys-design.md)
(§4.4, §4.1 step 7, §9). It is binding for the Phase 4 plans. As in
the earlier phases, *(call)* marks a decision taken here, and each plan
adds its "As built" notes.

## Intent

Make the instruments the player already has sound as good as they can,
then let in sounds from outside.

The maintainer chose the order on 2026-12-10. The sound of the libraries
comes first: articulations, large libraries streamed from disk, and
insert effects on the keyboard parts. Plugin instruments come last. The
"guided download" is a guide the player reads: the app never downloads
anything.

**Goals**
- More of the SFZ format's expressive opcodes, so that well-made
  libraries play as their authors meant: legato and first-note triggers,
  controller-gated regions (pedal-down samples), key and velocity
  crossfades, damper-aware release samples, polyphony limits, and amp
  key tracking.
- A grand piano of several GB plays without loading fully. Only the
  start of each sample stays in memory; the rest streams from disk on a
  reader thread.
- One insert effect per keyboard part: rotary speaker, amp simulation,
  delay, distortion or phaser. The rotary speed is switchable from a
  pedal, and registrations keep the effect.
- A guide that tells the player what kinds of free libraries to look
  for, their licences, and how to add them.
- CLAP instruments on the keyboard parts, hosted outside the app's
  process, so that a crashing plugin never stops the audio.

**Non-goals**
- Downloading from the app.
- Insert effects on the accompaniment or song parts. *(call: they are
  keyboard-part effects in this phase; the effect code is per channel,
  so extending them later costs little)*
- VST3 (Phase 7).
- Plugin effects.
- Editing SFZ.

**Anti-goals**
- Any extra latency on the keyboard path, from streaming or from
  effects.
- Any blocking or allocation on the audio thread (rule 5).
- Naming any product: the guide describes kinds of libraries and
  licences, never names (rule 2).

## Plans

| Plan | Content |
|---|---|
| 4.1 SFZ articulations | New opcodes in the loader and the voice start rules |
| 4.2 Disk streaming | Preload plus a reader thread for large PCM samples |
| 4.3 Insert effects | Rotary, amp, delay, distortion, phaser on the keyboard parts |
| 4.4 Sound guide | A user page and an in-app pointer |
| 4.5 CLAP instruments | An out-of-process plugin host for the keyboard parts |
| 4.6 Plugin window | The plugin's own window, opened from the part's strip |

## 4.1 SFZ articulations (`fk-synth`)

New opcodes. Each value is clamped to the range given here, and an
unknown value is reported once per file, as today.

- **Triggers:**
  - `trigger=first`: plays only when no other note sounds on the
    channel.
  - `trigger=legato`: plays only when another note sounds on the
    channel.
  - `trigger=release` already exists. It now waits for the damper: a key
    released while CC64 ≥ 64 starts its release regions when the pedal
    lifts, with the note-on velocity, and `rt_decay` counts from the
    key's release. *(call: this is how pianos sound)*
  - A note released under the damper and struck again before the pedal
    lifts starts no release region for the earlier strike.
- **Controller conditions:**
  - `loccN`/`hiccN` (N 0–127): a region plays only while the channel's
    controller N is inside the range when the note starts.
  - The channel keeps the last value of every controller for this.
    *(call: the conditions are checked at note-on only; `on_loccN` and
    `on_hiccN` triggers are not supported)*
- **Crossfades:**
  - `xfin_lokey`/`xfin_hikey`, `xfout_lokey`/`xfout_hikey`,
    `xfin_lovel`/`xfin_hivel`, `xfout_lovel`/`xfout_hivel`: gain ramps
    over keys and velocities.
  - `xf_keycurve` and `xf_velcurve` take `power` (default, equal power)
    or `gain` (linear).
- **Gain:** `amp_keytrack` (dB per key, ±96) and `amp_keycenter`
  (default 60).
- **Polyphony:**
  - `polyphony=N`: at most N voices of the region's `group` at once.
  - `note_polyphony=N`: at most N voices per key within the group.
  - The oldest voice over the limit is released fast, through the fade
    used for stolen voices.
- **Note-off modes:**
  - `off_mode=fast|normal` (default fast) and `off_time` (seconds,
    0–100), for voices cut by `off_by`.
  - `normal` releases with the region's own release time.
  - `off_time` overrides the release time.
- **Pitch:** `pitch_veltrack` (cents at velocity 127, ±9600).
- **Fuzzing:** the `sfz` fuzz target covers the new opcodes. A corpus
  run (`FK_TEST_SFZ`) prints the opcodes the libraries leave unsupported,
  so the next gaps are visible.

### As built (plan 4.1)

- `First` and `Legato` look at the channel's keys down; a note held only
  by a pedal does not count.
- `polyphony` and `note_polyphony` count released voices too (not only
  held ones), so re-struck keys with long releases do not pile up.
- `off_time` applies whatever `off_mode` says.
- Waiting release regions are also dropped when the channel's instrument
  changes, like held keys.
- `loccN`/`hiccN` are checked when a region starts: at note-on, and for
  release regions when they fire. Release regions gated on CC64 do not
  wait for the damper: they fire at key-up (the library handles the
  pedal itself); only ungated release regions wait.
- `rt_decay` counts the time the key was held (note-on to note-off), not
  to the pedal lift.
- `off_time` 0, or a choke of a voice already releasing, fades over at
  least the steal fade: never a hard cut.
- The `sfz` fuzz target now also loads the text (with one sample) and
  plays notes under the pedals through the synth. The corpus run prints
  the unknown opcodes summed over all files.

## 4.2 Disk streaming (`fk-synth`, `fk-engine`)

- **When:** a sample is streamed when its decoded size is above
  `sound.stream_threshold_bytes`. That field defaults to 2 MiB and takes
  0 (never) or 64 KiB–1 GiB. It is a new Config field with a range and
  lenient loading.
- **Which files:** only PCM WAV is streamed. FLAC, Ogg and SF2/SF3
  samples load fully as today. *(call: they cannot be read from an
  arbitrary frame without a decoder per voice; most large libraries ship
  WAV)*
- **Preload:** the first `sound.stream_preload_frames` frames of a
  streamed sample stay in memory. The default is 65 536, about 1.4 s at
  48 kHz; the range is 4 096–1 048 576. The preload counts against
  `limits.max_sample_memory_bytes`, so libraries far larger than memory
  load.
- **Reader thread** (`fk-engine`):
  - Owns the open files: one handle per streamed sample file, opened
    lazily and kept open while the instrument lives.
  - Fills per-voice ring buffers allocated when the synth is built:
    `max_voices` rings of `sound.stream_buffer_frames` frames each,
    default 16 384 (as built), range 4 096–262 144.
  - Talks to the render through atomics on each ring: a request (sample,
    start frame, end) published with a generation number, and fill and
    read counters (as built; no queue).
- **On the audio thread:**
  - A streamed voice plays from the preload, then from its ring.
  - It never waits. If the ring is empty, the voice outputs silence for
    that block and an underrun counter in the telemetry grows.
  - The generation number makes a stolen or restarted voice ignore
    frames meant for its earlier note.
- **Loops:** a loop inside the preload plays from memory. A loop past
  the preload is streamed, with the reader following the loop points.
- **Errors:** a file that disappears or fails to read mid-play makes the
  voice silent and logs once from the reader thread.
- **Testing:** an Offline-backend test streams a sample larger than the
  threshold and compares it frame-exact with the fully loaded result.
  `assert_no_alloc` covers the render. A slow-reader test checks that an
  underrun gives silence, not a stall.

### As built (plan 4.2)

- A streamed sample that a region loops past its preload loads fully
  instead (a loop never waits on the disk).
- One ring per voice slot (`max_voices` rings), and
  `sound.stream_buffer_frames` defaults to 16 384, not 32 768: the rings
  take `max_voices · frames · 8` bytes (32 MiB at 256 voices). A voice
  that finds no free ring plays its preload, then silence.
- The reader opens the file per chunk (`FileSource::read_range`) rather
  than keeping handles open; its pass (`stream::serve`) lives in
  `fk-synth`, the thread (`StreamReader`) in `fk-engine`.
- The configuration schema stays 3: the new fields load leniently and
  need no migration.

## 4.3 Insert effects (`fk-synth`, `fk-model`, `fk-engine`, `fk-app`)

- **Where in the render:** one insert slot per keyboard part (Right 1–3,
  Left). It sits after the part's voices and before its reverb and
  chorus sends and the group mix (§4.1 step 7).
- **Effect types (`InsertType`):**
  - `None`
  - `Rotary`: a two-rotor simulation (horn and drum) with amplitude and
    Doppler modulation, slow/fast speeds with acceleration, and drive.
  - `Amp`: a pre-gain soft clip, a 3-band tone stack and a cabinet
    low-pass, with drive, tone and level.
  - `Delay`: stereo or ping-pong, with time in ms or synced to the
    tempo, feedback and mix.
  - `Distortion`: hard or soft clip, with drive, tone and level.
  - `Phaser`: a 4- or 8-stage all-pass chain, with rate, depth, feedback
    and mix.
- **Settings:**
  - Each part has `InsertSettings { kind, params: [f32; 4], mix }`.
  - Four normalised parameters (0–1) are named per type in the UI.
  - The settings live in `config.sound.inserts` (four entries) and are
    kept by registrations in the Sounds group.
- **Rotary speed:**
  - The `RotarySpeed` action toggles slow and fast.
  - By default it is bound to CC 1 above 64 on the part's channel, and
    to the key `R`.
  - The UI shows the speed.
- **Real-time safety:**
  - Every effect is preallocated for the longest delay it can use, and
    a type change swaps prebuilt state without allocating.
  - Changes reach the render as `RenderCommand::SetInsert(part,
    settings)`.
- **UI:** each part's strip gets an "FX" button. It opens a small panel
  with the type, the four named parameters, mix, and (for Rotary) the
  speed.

### As built (plan 4.3)

- The type is `InsertKind`. `RenderCommand::SetInsert { part, settings }`
  and `RenderCommand::SetRotaryFast(bool)` carry the changes.
- The delay time is linear over 10–2000 ms (0.15 ≈ 310 ms); syncing it
  to the tempo is deferred (the synth does not know the tempo).
- The rotary is fast while the part's channel has CC 1 at 64 or above,
  or while the shared `RotarySpeed` toggle (key `R`) is on; it is not a
  per-part binding.
- On a part with an insert, the reverb and chorus sends come after the
  effect at the channel's CC 91/CC 93 levels; a region's own send
  amounts do not apply there.
- The delay's and the phaser's feedback loops pass a soft clipper, and
  the amp's tone stack sits before its gain stage: every type stays
  bounded at its maximum settings.
- Ping-pong, hard clip and 8 stages are on/off switches (on at 0.5).
- The config schema moves to 4 (the `R` key is added to older files).

## 4.4 Sound guide (docs, `fk-app`)

- **`docs/user/sounds.md`** covers:
  - what a General MIDI SoundFont gives (every style part has a sound)
    and what SFZ instruments add (one deep instrument per part);
  - what to look for: sampled velocity layers, release samples, a
    permissive licence;
  - licences explained (permissive, share-alike, non-commercial);
  - where such libraries are usually published, described by kind of
    site with no names;
  - how to add a library and map it in the sound map.

  It names no product (rule 2).
- **In the app:** a "Where to find sounds" link in Settings › Sounds
  opens the guide's page in the system browser. The page is the one in
  the repository at the app's version. The app does not fetch it.

### As built (plan 4.4)

- The link opens
  `https://github.com/sanchezfauste/fauste-keys/blob/v<version>/docs/user/sounds.md`
  (`about::sounds_guide_url`), the release tag of the running build.
  A build made before its version is tagged points at a page that does
  not exist yet.

## 4.5 CLAP instruments (`fk-plugins`, `fk-engine`, `fk-app`)

- **Hosting** *(call: out of process, as the roadmap asks for crash
  safety)*:
  - A helper binary, `fauste-keys-plugin-host`, loads one CLAP plugin
    per process.
  - The host and the app share memory: per-block audio buffers and an
    event ring, with two semaphores to signal "block ready" and "block
    done".
  - On each block, the render writes the part's events and signals. It
    then renders the rest of the mix and waits for "done" only at the
    end of the block, with a deadline of a fraction
    (`tuning.plugin_deadline_ratio`, default 0.5) of the block's
    duration.
  - A block the plugin misses is silent for that part. The counter of
    misses grows, and after `tuning.plugin_misses_to_drop` (default 50)
    misses in a row the part falls back to its sampler sound and a
    notice shows.
  - A host process that exits is noticed by the conductor. The part
    falls back to the sampler and the audio never stops.
- **Latency:** the plugin renders the same block as the rest of the mix,
  so it adds none. *(call: no extra buffering; a plugin that cannot keep
  up is cut, not delayed)*
- **`fk-plugins`:**
  - It is the one crate allowed `unsafe` (rule 6). Each `unsafe` block
    has a `// SAFETY:` note.
  - It wraps the CLAP C API for the host binary: scanning, loading,
    activation, the process call, parameters by id, and state
    save/restore.
  - `fk-engine` depends on its safe IPC side.
- **Scanning:**
  - The host binary scans the standard CLAP folders for each OS, plus
    `plugins.folders`, out of process.
  - It lists each plugin's id, name and vendor, and whether it is an
    instrument.
  - The list is cached in `plugins.json`.
- **Use:**
  - A keyboard part's sound can be a plugin instrument as well as a
    sampler sound (`SoundChoice` gains a `Plugin { id, state }` variant).
  - Registrations keep it, with the plugin's saved state.
  - The plugin's own window opens from the part's strip (host-side
    window). Embedding it in the app's window is not attempted *(call)*.
- **Testing:**
  - A test plugin built in the repository (a sine instrument, in C or in
    Rust through a CLAP binding) exercises load, process, deadline miss
    (it sleeps on a key), and crash (it aborts on a key).
  - CI builds and runs it on all three OSes.

### As built (plan 4.5)

- **Signalling** uses atomics in the shared memory: the render spins on
  the `done` word until its deadline. "Block ready" also wakes the
  helper through the kernel (plan 4.6: a futex on Linux, a named
  semaphore on Windows, a named pipe on macOS; one non-blocking call per
  request, the one system call the render makes), as a helper
  polling with short sleeps woke milliseconds late on a busy system.
- **The choice** is stored beside the sampler sound
  (`sound.keyboard_plugins`, `PartSettings::plugin` with `id`, `path`,
  `name` and a base64 `state`), not as a `SoundChoice` variant: the
  sampler sound stays as the fallback and stored files keep their shape.
- **A plugin part** has no insert effect (the plugin renders the whole
  block; the synth renders inserts between events). Its volume, pan and
  sends are the channel's CC 7/11, 10, 91 and 93, kept by the host; bank
  and program changes are not sent to the plugin.
- **A block** the plugin is still busy with when the next one comes is
  missed too, so a hung plugin falls back as a slow one does. A plugin
  that fails, ends or falls back has its choice cleared.
- **Scanning** looks only at `.clap` files and bundles, one helper
  process per file. The list is kept by the app in `plugins.json`.
- **Not in this plan:** the plugin's own window and parameters by id
  (plan 4.6). Until then a plugin plays its default or stored state.
- The test plugin is Rust (`crates/fk-plugins/test-sine`, through
  `clap-sys`); the tests build it and the helper with a nested
  `cargo build` into `target/fk-plugins-test`.

## 4.6 Plugin window (`fk-plugins`, `fk-engine`, `fk-app`)

Plan 4.5 left the plugin's own window for later; this is it. The player
opens a plugin part's window from the part's strip, changes the sound in
it, and closes it; the change stays with the part.

- **Threads in the helper** *(call: CLAP's thread rules, which plugin
  windows rely on)*: the helper's main thread runs the plugin's
  main-thread calls (state, window, timers, callbacks) and its own
  commands; a second thread, the audio thread, serves the link and
  calls `process`. A state request no longer waits for a block.
- **Host services** the plugin can ask for: thread check, timers, file
  descriptors to watch (Linux and macOS), main-thread callbacks, and the
  window requests (resize, show, hide, closed).
- **The window** *(call: host-side, as the spec asked)*: the helper
  opens a top-level window titled with the plugin's name and puts the
  plugin's view inside it (X11 on Linux, through XWayland on a Wayland
  desktop; Win32; Cocoa). A plugin that only has a window of its own
  (floating) opens that instead. A plugin with no window, or a system
  with no display, gives a notice.
- **Use:** a plugin part's strip has a window toggle; the window closes
  from the toggle or from its own close button. When it closes, the
  part's plugin state is read back and stored in the part's choice
  (`sound.keyboard_plugins`), so the change survives a restart; a
  registration stored later keeps it too.
- **Parameters by id** *(call: not in this plan)*: nothing in the app
  sets a plugin parameter yet; the window and the saved state carry
  every change. Mapping controls to parameters comes with the phase that
  needs it.
- **Testing:** the test plugin gains a floating window that, after a few
  timer ticks, changes its state and closes itself, and it aborts when
  `process` runs on the main thread. End-to-end tests drive the window
  through the helper and the conductor; an embedded window needs a
  display and is not tested in CI.

### As built (plan 4.6)

- The window toggle is **View**, in the place of the FX button (a plugin
  part has no insert effect); it is enabled once the plugin plays.
- The helper's main loop runs every 5 ms or sooner; on Unix it waits on
  the plugin's file descriptors with `poll`.
- The wrapper splits window opening into `create_window` (the view and
  its size) and `attach_window` (the helper's window as parent), the
  order CLAP gives.
- A third test variant, `fauste-keys.test-sine-plain`, has no window.
- The embedded path (a view in the helper's window) has no automated
  test: it needs a display and a plugin with an embeddable view.

## Configuration

New fields, each with its default and range in `Config::validate`:

| Field | Default | Range |
|---|---|---|
| `sound.stream_threshold_bytes` | 2 MiB | 0, or 64 KiB–1 GiB |
| `sound.stream_preload_frames` | 65 536 | 4 096–1 048 576 |
| `sound.stream_buffer_frames` | 16 384 | 4 096–262 144 |
| `sound.inserts` | four `None` inserts | — |
| `sound.keyboard_plugins` | four `null`s | — |
| `plugins.folders` | none | at most 64 |
| `tuning.plugin_deadline_ratio` | 0.5 | 0.1–0.9 |
| `tuning.plugin_misses_to_drop` | 50 | 1–10 000 |
| `tuning.plugin_events_per_block` | 1024 | 64–65 536 |
| `tuning.plugin_scan_timeout_ms` | 10 000 | 1000–120 000 |
| `limits.plugin_scan_files` | 10 000 | 100–100 000 |

The configuration schema is 4 (plan 4.3 added the rotary-speed key);
the new fields need no migration.

## Testing

Each plan names its tests:
- the SFZ opcode tests use `MemFiles` and render through the synth with
  the Offline backend;
- streaming is compared frame-exact with full loading;
- each effect has golden-free property tests (silence in, silence out;
  bounded output; a bypassed effect at mix 0 gives the dry signal; a
  type change does not allocate);
- the plugin host has end-to-end tests with the test plugin.

## What is left to the builder

These are left to the builder:
- the DSP details of each effect;
- the ring and IPC layouts;
- the widget layout.

Each plan pins its own values.
