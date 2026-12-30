# Testing

- **One integration binary per crate.** Tests live in
  `crates/<crate>/tests/it/`, one file per topic with a `mod` line in
  `tests/it/main.rs`. Run one with
  `cargo test -p <crate> --test it <file>::<name>`.
- **Allocation checks.** `fk-model`'s, `fk-synth`'s and `fk-engine`'s test binaries install
  `assert_no_alloc::AllocDisabler` as their global allocator; code that will
  run on the audio thread is exercised inside `assert_no_alloc(|| …)` and
  any allocation aborts the test. `fk-synth`'s and `fk-engine`'s install it
  only in debug builds, so their long runs can use `--release`.
- **Audio tests.** `fk-synth` tests render into buffers and measure:
  pitch by counting zero crossings, levels in dB, clicks as the largest
  second difference of the output (`stealing_does_not_click`), and voice
  counts for pedals and stealing.
- **Total parsers.** `fk-midi`, `fk-style` and `fk-synth` (`read_sf2`,
  `parse_sfz`, `decode_audio`) have proptest cases over random bytes and
  mutated valid files; a parser must never panic. The `smf`, `style`,
  `sf2` and `sfz` cargo-fuzz targets run nightly in CI (`style` runs
  `parse_style`, `parse_presets` and `parse_mdb`, writes every style that
  parses and asserts that reading it back gives the same `Style`, R65; `sf2` runs both
  `read_sf2` and `load_sf2`; `sfz` answers every include with the input
  itself, so includes nest to their limit, then loads the input with one
  sample and plays a few notes under the damper through the synth).
- **Library.** `fk-library`'s tests build style folders in temporary
  directories: folding, the index rebuilt when damaged or of another
  layout, the incremental scan (changed, removed, unreadable roots,
  cancel, progress), the search (words, songs, order, literal wildcards,
  filters, limit) and the thread (only the newest search answered, a
  rescan cancelling the running one). `fk-store` round-trips
  `favourites.json` and `mixes.json`, sets a damaged one aside, and drops
  or clamps bad `mixes.json` entries. The part mixer is tested in
  `fk-model` (`mixer.rs`: R69, R70), `fk-engine` (`mixer.rs`, and the
  `registrations::mix` tests for R71) and `fk-app` (`ui_fader.rs`,
  `ui_mixer.rs`, and the session's load and save); the remembered panel
  (R74) in `fk-store` (`panel_io.rs`), `fk-engine` (`panel.rs`) and
  `fk-app` (`session.rs`: a second session has the first one's panel;
  `ui_settings.rs`: its switch). Chord changes in time (R81–R83):
  `chord_timing.rs` in `fk-model` and `fk-engine`, and the setting in `ui_settings.rs`. The chord loop (R75–R80) in `fk-model`
  (`chord_loop.rs`: the rules), `fk-engine` (`chord_loop.rs`: from keys to
  the frame a chord changes on, registrations, panel, preview) and `fk-app`
  (`ui_loop.rs`, `ui_registrations.rs`).
- **Plugins.** `fk-plugins`' tests build Test Sine
  (`crates/fk-plugins/test-sine`, a sine per key; key 1 makes its next
  block sleep 50 ms, key 2 aborts the process, key 3 hangs it, key 4
  makes its next state answer take a second; a one-byte
  state; it aborts when `process` runs on the host's main thread; a
  floating-only window that, twenty timer ticks after it shows, sets the
  state to 42 and reports itself closed; unlisted variants
  `fauste-keys.test-sine-strict`, which refuses to activate and aborts on
  a call out of life-cycle order, and `fauste-keys.test-sine-plain`,
  which has no window) and the
  `fauste-keys-plugin-host` helper with a nested `cargo build` into
  `target/fk-plugins-test` (`testing::build_test_artifacts`, behind the
  `testing` feature; the outer `cargo test` holds the main target's
  lock). `link` runs both sides of the shared memory in two threads;
  `clap` loads the plugin in the test process (pitch on an audio thread,
  state, the floating window and timers, bad files, unknown ids); `host`
  drives the real helper (scan, render, a missed deadline, a crash, stdin
  closing, state while blocks run, the window and its news). Test Sine
  also exports a VST3 factory (one single-component instrument class
  without a view); `testing::vst3_bundle` lays it out as this system's
  `.vst3` bundle, and `vst3` (scan, pitch, state, no view, unknown
  classes) and `host::vst3_*` (scan of a folder, render, a crash, state
  through the helper) cover it. `vst3::com`'s unit tests cover a view
  that resizes from `onSize` and descriptors that hang up. `fk-engine`'s
  `tests/it/plugins.rs` plays Test Sine on a keyboard part end to end
  with 1024-frame blocks paced at their real duration, as a sound card
  would (unpaced, one late answer becomes a burst of skipped blocks and a
  needless fall-back), and a report of the rig's history when a wait
  times out:
  fallback on a crash and on misses, registrations with state, the plugin
  folders and list, the window keeping its change (also at a quit and
  past a slow answer), and the render under
  `assert_no_alloc`.
- **Fixtures are written, not committed.** `fk_midi::testing::SmfWriter`
  (feature `testing`) builds MIDI files, including lying chunk lengths;
  `fk-style`'s `tests/it/support.rs` builds style files (sections,
  `CASM`, `CSEG`, `Sdec`, chord-table records, wrong track lengths);
  `fk_synth::testing::Sf2Writer` builds SoundFonts (samples, instruments
  and presets with any generators, SF3 samples), which tests then corrupt
  byte by byte; `WavWriter` builds WAV files (16/24/32-bit PCM, float, a
  `smpl` loop) and `MemFiles` serves SFZ instruments from memory. The one
  exception is `crates/fk-synth/tests/fixtures/`: three short FLAC and Ogg
  Vorbis sines, committed because no encoder for those formats is part of
  the tests; its README gives the commands that made them.
- **Corpus tests** (ignored by default, never in CI): with a local folder
  in `FK_TEST_MIDI` (default `test-data/midi`),
  `cargo test --release -p fk-midi --test it corpus:: -- --ignored --nocapture`
  parses every `.mid`/`.midi`/`.kar` file and prints a count per outcome,
  the files with warnings, and for each file the song built from it
  (bars, events, tempo changes, channels with notes) and its lyrics
  (lines, credits, title and the first two lines). It passes with a note when the folder is
  empty.
- **Style corpus** (ignored, never in CI): with a style folder in
  `FK_TEST_STYLES` (default `test-data/styles`),
  `cargo test --release -p fk-style --test it corpus:: -- --ignored --nocapture`
  parses every `.sty`/`.prs`/`.bcs`/`.sst`/`.pst`/`.pcs` file and prints
  the outcomes, the warning counts, the chord-table record lengths and
  how many records decode (and how many without a fallback). It fails only
  on a panic. On the reference collection (28,212 files): 27,931 parse,
  101 are not MIDI files, 180 have no section marker; 1,608,021 of
  1,612,543 chord tables decode, 1,606,805 without a fallback; no panic.
  It also counts the song titles of the `FNRc` chunks (62,825).
  The same filter runs `corpus_round_trips_through_the_writer`: every
  style that parses is written with `write_style` and read back, it
  prints "N styles written and read back, M differ", and fails when any
  differ (27,931 written, 0 differ on the reference collection).
- **Library corpus** (ignored, never in CI): with the same `FK_TEST_STYLES`,
  `cargo test --release -p fk-library --test it corpus:: -- --ignored --nocapture`
  indexes the collection into a scratch database, scans it again, and
  times a few searches. Targets: first scan under 60 s, a rescan with
  nothing changed under 5 s, a search under 200 ms. On the reference
  collection: 4.2 s, 0.06 s, and about 20 ms per search (281 files indexed
  as failed).
- **Golden table.** `fk-model`'s `r30_golden_table_cm7` compares note
  transposition with `tests/it/golden/transpose_cm7.txt`. After a deliberate
  change to the transposition tables, rewrite it with
  `FK_BLESS=1 cargo test -p fk-model --test it transpose::r30_golden`, then
  read the diff before committing it.
- **SoundFont corpus** (ignored, never in CI): with SoundFonts in
  `FK_TEST_SF2` (default `/usr/share/sounds/sf2`),
  `cargo test --release -p fk-synth --test it sf2_corpus -- --ignored --nocapture`
  loads every `.sf2` file, prints its preset and warning counts, and for a
  file with a preset at bank 0, program 0 checks it has at least 128
  presets and that a note renders sound. It passes with a note when the
  folder is empty.
- **SFZ corpus** (ignored, never in CI): with instruments under
  `FK_TEST_SFZ` (default `test-data/sfz`, searched recursively),
  `cargo test --release -p fk-synth --test it sfz_corpus -- --ignored --nocapture`
  loads every `.sfz` file from disk and prints its region, sample and
  warning counts (the first 20 warnings each), then the unknown opcodes
  summed over all files (top 40, most used first). It fails only on a panic,
  and passes with a note when the folder is empty.
- **Engine tests** drive the render on the `Offline` backend with time
  advanced explicitly (never sleeps) and read the render's event log:
  frames of style events, section changes on bar lines, routing, chords,
  Panic. A property test (`stress::no_note_on_without_its_note_off`)
  plays random input, zone, transpose, transport and style changes and
  checks every note-on is ended by a note-off of its key (one note-off
  ends every note of its key on the channel, as in the synth: a note
  shifted onto a key that then plays again) and every voice ends; a
  found case is kept in `tests/proptest-regressions/stress.txt`;
  `stress::rt_safety_under_assert_no_alloc` plays a minute of random
  input under `assert_no_alloc` (debug builds). The three-hour version is
  ignored and meant for `--release`, where the allocation check is
  compiled out: it checks for panics, finite output and no retire
  overflow (`cargo test --release -p fk-engine --test it stress:: -- --ignored`).
- **Listening renders** (by hand, never in CI): the `render_style`
  example plays a style through the conductor and the render on the
  `Offline` backend, with no device or keyboard, and writes a WAV
  (`cargo run --release -p fk-engine --example render_style -- STYLE SOUNDFONT OUT.wav`).
  It holds a fixed progression in the chord zone (major, minor,
  sevenths, a diminished chord, two bars each), changes to Main B with
  its fill halfway, and ends with the ending. It prints the peak and tail
  level, the notes still held at the end, and the share of accompaniment
  notes that belong to the chord held (`FK_FIT_DEBUG=1` lists the
  others).
- **Conductor, loader and audio tests** drive time explicitly too: the
  conductor with `step(now)` and an inline loader over files written by
  the `fk-midi` and `fk-synth` test writers, the device with a fake
  `Device` and `ClockMode::Manual`. The loader's thread test waits on
  its result channel with a timeout, never a sleep.
- **Control tests** (`fk-control`) feed bytes to the `InputHub` with a
  recording sink, and run `Ports` over a fake `MidiSystem`: no MIDI port
  is needed.
- **Audio devices** are never needed: `fk-backends`' cpal tests only list
  hosts and devices and check errors; playing a tone on the default
  device is an ignored test
  (`cargo test -p fk-backends --test it cpal:: -- --ignored`).
- **App tests** (`fk-app`) start a real session over fakes (an audio
  device, a MIDI system and dialogs the test controls, in
  `tests/it/support.rs`) and wait on the snapshot with a deadline, never
  a sleep. Interface tests use `egui_kittest` with a recording
  `FakeController` (`tests/it/fake.rs`): they set the snapshot and the
  telemetry (`fk-engine`'s `testing` feature re-exports the telemetry
  setters), click by accessible name and read the commands sent. The
  panic-isolation test makes a frame fail through
  `AppUi::fail_next_frame`, behind `fk-app`'s `test-hooks` feature.
  kittest refuses characters the interface font cannot draw, so a
  missing glyph fails a test instead of showing a box.
- **Screenshots.** `tests/it/screenshots.rs` is built only with `fk-app`'s
  `screenshots` feature, so `cargo test --workspace` neither builds wgpu
  nor writes images. It renders a scripted scene on the same
  `FakeController` with kittest's wgpu renderer and writes the README and
  guide screenshots; run it through `scripts/site/screenshots.sh` (see
  [The user guide and the website](user-guide.md#the-screenshots)).

## Disk space

Cargo never deletes what it built before, and `target/` grows by gigabytes a
day. `scripts/prune_target.py` deletes the executables and incremental caches
that no build has written for an hour, and all that belongs to crates that no
build has used for two days. It touches nothing else, and what is missing is
built again when it is needed. `--minutes` and `--days` change the times.

With the git hooks on, `pre-push` runs it when `target/` is over 10 GB.
