# Phase 1 · Plan 4a — The Render and the Test Backends Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `fk-engine`'s render turns live MIDI input and a loaded style into audio. It routes the keyboard (R1–R5, R25), recognises chords (R6–R12), sequences the style sections with every transport rule, and renders the synth and the effects. `fk-backends` drives it, from an `Offline` backend in tests, a `Null` backend, and a cpal device.

**Architecture:**
- `fk-backends` defines `AudioCallback` and three backends. It depends on no other internal crate.
- `fk-engine::Render` implements `AudioCallback`. It owns the synth, the effects rack, the transport and the style sequencer. It talks to the rest of the app only through `rtrb` queues: commands and input come in; events and garbage go out. It also publishes a block of telemetry atomics.
- The style sequencer emits events through a sink that renders the synth up to each event's frame, so events are sample-accurate without an event buffer.
- Plan 4b adds the conductor, the loader thread, sound map resolution, snapshots, device loss (§4.7) and `fk-control` (ports, input thread, bindings and learn, shortcuts). Splitting keeps each branch reviewable; the render's queues are the seam.

**Tech Stack:** Rust 2024; `rtrb` 0.4.1; `cpal` 0.18.2; existing `fk-synth`, `fk-style`, `fk-model`, `fk-midi`; dev `assert_no_alloc`, `proptest`.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§2.2, §2.3, §3.1–§3.4, §4.1, §4.2, §4.5, §4.7, §8).

## Global Constraints

- `unsafe_code = "forbid"`; `unwrap_used`, `expect_used`, `panic` denied outside tests; `fk-engine` and `fk-backends` deny `clippy::indexing_slicing`.
- `Render::process` never allocates, frees, locks, logs, does I/O or panics. Tests wrap it in `assert_no_alloc`. Every `Arc` it lets go of leaves through the garbage queue, never by drop.
- Every capacity comes from `Config`, with a default, a range in `Config::validate` and a row in `docs/technical/persistence.md`.
- Nothing plays by itself: a new render is silent, stopped, with no instrument, until commands arrive (rule 10, R28).
- Branch `feat/phase1-render`. Conventional Commits, scopes `engine`, `backends`, `synth`, `model`.

## Facts this plan pins

- **Groups and channels.** Synth groups: `KEYBOARD = 0`, `ACCOMPANIMENT = 1`, `SONG = 2`.
  - Keyboard channels (0-based): Right 1 = 0, Right 2 = 1, Right 3 = 2, Left = 3.
  - Accompaniment: a style event on 0-based channel 8..=15 plays on that channel of group 1. Part p = channel − 8: 0 rhythm sub, 1 rhythm main, 2 bass, 3 chord 1, 4 chord 2, 5 pad, 6 phrase 1, 7 phrase 2. Events on other channels are dropped and counted.
- **Time.**
  - Ticks per frame = `tempo/100 / 60 · ticks_per_quarter / rate` (f64).
  - Bar length in ticks = `ticks_per_quarter · 4 · num / den`.
  - A section plays `max(1, round(length_ticks / bar_ticks))` bars.
  - An event at tick t of the playing section sounds at the block frame where the position crosses t.
  - Positions are f64 ticks within the section.
  - A tempo change keeps the tick position (R24).
- **Bar lines.**
  - At each bar line the sequencer calls `Transport::bar_line(section_ended)`, where `section_ended` means the last bar of the rounded length.
  - `Continue` at a section's end (only possible for sections the transport lets run on) wraps to tick 0 of the same section.
  - `Switch(s)` releases the sounding accompaniment notes and starts s at tick 0 at that frame.
  - `Stop` releases them and stops.
- **Transport actions.** `Action::Start(s)` starts s at tick 0 at block frame 0. `Enter { section, bar_fraction }` starts it at `bar_fraction · bar_ticks`. `Stop` releases at block frame 0.
  - A request's `bar_fraction` is the position within the current bar, 0 when stopped.
- **Transposition stand-in (until plan 2b's `transpose_note`).**
  - Parts 0 and 1 are never transposed.
  - Every other note moves by the chord's root pitch class r (C = 0): by r when r ≤ 6, else by r − 12. The result is clamped to 0..=127.
  - Notes move only while a chord exists. With no chord, the non-rhythm parts stay silent while running (R2b, R15).
  - The note-off of a sounding note uses the key it was started with (the sounding-notes table stores it).
- **Sounding notes.**
  - Each accompaniment part has a fixed table of `tuning.sounding_notes_per_part` (source key, played key) pairs.
  - A note-on that finds its table full first releases the oldest entry.
  - Stop, section switch, part mute and accompaniment off release the affected part's entries with note-offs.
- **Setup (R33).** The style's channel events in `setup` go to the accompaniment group when the style is loaded (command applied) and again at every `Start`. SysEx is counted in telemetry (`sysex_ignored`), not applied.
- **Keyboard.**
  - Velocity first goes through the touch curve (R5).
  - Then the key moves by `midi.input_transpose` (wired from the config at build) plus the transport's transpose (R25), clamped to 0..=127.
  - The chord zone reads keys before the transport's transpose and after the input transpose. The recognised chord is then transposed by the transport's transpose.
  - Pedals CC64/66/67 go to the four keyboard channels (R4; consuming bound pedals is plan 4b's input thread, before the queue). Every other channel message from input (other CCs, pitch bend, aftertouch) goes to Right 1's channel in Phase 1.
- **Chords.**
  - Chord-zone changes call `recognize(keys, mode, bass_inversion)`. A `Chord` sets the render's chord from the next event on (R12) and pushes `RenderEvent::ChordChanged`.
  - With `left_hold` off, releasing every chord-zone key clears the chord. With it on, the chord stays.
  - The first chord-zone key-down calls `Transport::chord_zone_pressed`. Releasing them all calls `chord_zone_released`. Any key-down calls `key_pressed` (R15, R18).
- **Garbage.**
  - `Garbage::{Style(Arc<Style>), Instrument(Arc<Instrument>), Touch(Box<VelocityCurve>)}`.
  - After every batch of input and command handling and after every synth render, the render moves `Synth`'s retired instruments into the garbage queue while it has room. What does not fit stays in the synth's list for the next block. A full synth list is counted (`Synth::retire_overflows`), not dropped silently.
- **Event log (tests only).** `RenderSettings::event_log` (default 0) pre-allocates a `Vec<LoggedEvent { frame: u64, group: u8, msg: MidiMessage }>` that the render appends to while it has room. `frame` counts from the render's first frame.

## Review Focus

1. **A burst of input or commands larger than a queue** (a controller flood, a stuck conductor): the excess is counted and dropped, never blocks and never allocates. Test `full_queues_count_and_drop` (Task 3).
2. **A conductor that stops draining garbage**: replaced instruments wait in the synth and are never freed on the audio thread. Test `full_garbage_keeps_instruments_alive` (Task 3).
3. **Changing split point, parts, transpose or the style while notes sound**: no stuck note. Every note-on gets its note-off, keyboard and accompaniment alike. Test `no_note_on_without_its_note_off` (Task 7, proptest).
4. **A style with odd section lengths, a zero-length section or no events**: it still plays in whole bars, at least one, and never loops faster than a bar. Test `degenerate_sections_play_whole_bars` (Task 5).
5. **A device asking for more frames than the render was built for, or for more than two channels**: the render works in chunks of at most `max_block`, writes left and right, and fills the other channels with zeros. Test `large_and_multichannel_buffers` (Task 3).

---

### Task 1: `fk-backends`: the callback trait, Offline and Null

**Files:** Create `crates/fk-backends/{Cargo.toml,src/lib.rs,src/offline.rs,src/null.rs,tests/it/main.rs,tests/it/offline.rs}`. Modify the workspace `Cargo.toml` (members are `crates/*`; add `fk-backends`, `fk-engine` path deps, `rtrb = "0.4.1"`, `cpal = "0.18.2"`) and `release-please-config.json` (`extra-files`: the new crates).

**Interfaces — Produces:**
- `pub trait AudioCallback: Send { fn process(&mut self, out: &mut [f32], frames: usize, channels: usize); }`, where `out` holds `frames · channels` interleaved values that the callback overwrites.
- `pub struct Offline { pub rate: u32, pub block: usize, pub channels: usize }` with `fn run(&self, cb: &mut dyn AudioCallback, frames: usize) -> Vec<f32>`. It calls `process` in blocks of `block` frames (the last one shorter) and returns everything.
- `pub struct Null` with `fn start(rate: u32, block: usize, cb: Box<dyn AudioCallback>) -> NullHandle`. A thread calls `process` once per `block / rate` seconds of wall time, discarding the output. `NullHandle::stop(self) -> Box<dyn AudioCallback>` joins the thread and hands the callback back.

- [ ] **Step 1:** tests:
  - `offline_calls_in_blocks` (a recording callback sees blocks 128, 128, 44 for 300 frames at block 128; the output length is 300 · channels);
  - `offline_output_is_what_the_callback_wrote`;
  - `null_runs_and_returns_the_callback` (start, wait until the callback has counted ≥ 1 block, polling an `AtomicUsize` with a 2 s deadline, then stop and check the count from the returned box).
- [ ] **Steps 2–5:** implement; commit `feat(backends): audio callback, offline and null backends`.

### Task 2: Synth hand-off contract and two deferred minors

**Files:** Modify `crates/fk-synth/src/{synth.rs,voice.rs,fx/dynamics.rs}`; tests in `tests/it/{synth.rs,fx.rs}`.

**Interfaces — Produces:**
- `Synth::retire_into(&mut self, push: &mut dyn FnMut(Arc<Instrument>) -> Result<(), Arc<Instrument>>)` moves retired instruments out until `push` refuses one, keeping that one and the rest.
- `Synth::retire_overflows(&self) -> u64` counts instruments the full list had to drop.
- The retire list's capacity becomes `max_voices + fades + groups · 16`.

- [ ] **Step 1:** tests:
  - `retire_into_stops_when_refused` (three retired instruments, a push that accepts one: one out, two kept, and the next call gets them);
  - `retire_overflow_is_counted`;
  - `limiter_cost_does_not_grow_with_look_ahead` (process 1 s at 192 kHz and at 48 kHz; the time ratio is under 5·, with the window 4× longer: an O(1) minimum is about 4×);
  - the existing limiter ceiling tests stay green.
- [ ] **Step 2:** make the limiter's window minimum a monotonic deque in fixed-size ring buffers (O(1) amortised), and have `Voice::render` borrow the instrument instead of cloning its `Arc` (deferred minors of plan 3b).
- [ ] **Steps 3–5:** commit `feat(synth): bounded hand-off of retired instruments`.

### Task 3: The render skeleton: queues, commands, synth, effects, garbage, telemetry

**Files:** Create `crates/fk-engine/{Cargo.toml,src/lib.rs,src/render.rs,src/command.rs,src/telemetry.rs,tests/it/{main.rs,support.rs,render.rs}}`. Modify `crates/fk-model/src/config.rs` (`tuning.render_queue_capacity`, default 256, range 16..=8192, used for the command, event and garbage queues), `docs/technical/persistence.md`.

**Interfaces — Consumes:** Task 1 `AudioCallback`; Task 2 `retire_into`; `SynthSettings::from_config`; `EffectSettings`, `Effects`.

**Interfaces — Produces:**
- `pub const KEYBOARD: usize = 0; ACCOMPANIMENT: usize = 1; SONG: usize = 2;`
- `pub struct InputEvent { pub message: MidiMessage, pub arrival_us: u64 }`
- `pub enum RenderCommand`:
  - `Transport(Request)`
  - `LoadStyle(Arc<Style>)`
  - `SetInstrument { group: u8, channel: u8, instrument: Option<Arc<Instrument>> }`
  - `Channel { group: u8, msg: MidiMessage }` (part volume, pan, sends, program, from the conductor)
  - `SetEffects(EffectSettings)`
  - `SetGroupVolume { group: u8, gain: f32 }`
  - `SetArranger(ArrangerConfig)`
  - `SetZones(ZoneSettings)`
  - `SetOctave { part: KeyboardPart, octave: i8 }`
  - `SetTouch(Box<VelocityCurve>)`
- `pub enum RenderEvent`:
  - `SectionChanged(Option<Section>)`
  - `ChordChanged(Option<Chord>)`
  - `ProgramChange { group: u8, channel: u8, bank: u16, program: u8 }` (from `SynthEvent`; plan 4b resolves it through the sound map)
  - `Stopped`
- `pub enum Garbage` as pinned.
- `pub struct RenderSettings { pub sample_rate: u32, pub max_block: usize, pub synth: SynthSettings, pub effects: EffectSettings, pub arranger: ArrangerConfig, pub touch: VelocityCurve, pub input_transpose: i8, pub queue_capacity: usize, pub input_capacity: usize, pub max_commands_per_block: usize, pub sounding_notes_per_part: usize, pub event_log: usize }` with `from_config(cfg: &Config, sample_rate: u32, max_block: usize)`.
- `pub struct RenderHandle { pub commands: rtrb::Producer<RenderCommand>, pub input: rtrb::Producer<InputEvent>, pub events: rtrb::Consumer<RenderEvent>, pub garbage: rtrb::Consumer<Garbage>, pub telemetry: Arc<Telemetry> }`.
- `pub struct Render`, with:
  - `Render::new(s: &RenderSettings) -> (Render, RenderHandle)`;
  - `impl AudioCallback for Render`;
  - `Render::event_log(&self) -> &[LoggedEvent]` and `Render::clear_event_log(&mut self)`.
- `pub struct Telemetry`: `AtomicU32`/`AtomicU64` fields `voices`, `blocks`, `load_permille` (the last block's process time over its duration), `tempo`, `bar`, `beat`, `section` (the section's index, or `u32::MAX` when stopped), `chord` (root · 64 + kind index + 1, or 0), `commands_dropped`, `events_dropped`, `input_dropped`, `garbage_waiting`, `retire_overflows`, `sysex_ignored`, `foreign_channel_events`. Each has a plain getter.

`process` order (§4.1):
1. commands (at most `max_commands_per_block`);
2. input;
3. keyboard routing (Task 4);
4. the style sequencer (Task 5) emitting into the synth;
5. render the synth to the block end;
6. effects into the output;
7. hand off garbage;
8. telemetry.

Frames above `max_block` are processed in chunks. Channels beyond 2 are zeroed.

- [ ] **Step 1:** tests (support: a sine instrument as in fk-synth's tests, `Offline` at 48 kHz, block 128):
  - `new_render_is_silent_and_stopped` (1 s of zeros; `section` telemetry `u32::MAX`);
  - `instrument_and_note_make_sound`;
  - `replaced_instrument_reaches_the_garbage_queue` (set A, set B: A arrives as `Garbage::Instrument`, and `Arc::strong_count` is back to the test's own after the conductor-side drop);
  - `full_garbage_keeps_instruments_alive` (garbage capacity 16, never drained, 40 instrument swaps with notes; a `Weak` to each upgrades until drained, `garbage_waiting` > 0, and after draining every block for a few blocks, each weak is gone);
  - `full_queues_count_and_drop` (more commands than the capacity: the producer's `push` fails and the test counts that; more than `max_commands_per_block` queued: applied over several blocks in order);
  - `large_and_multichannel_buffers` (process 1000 frames at 4 channels with `max_block` 128: channels 3 and 4 are zero and the sound is continuous across chunks, the largest step under 0.1);
  - `process_does_not_allocate` (`assert_no_alloc` over 2 s of input, commands and swaps);
  - `program_changes_are_reported`.
- [ ] **Steps 2–5:** commit `feat(engine): the render with queues, garbage and telemetry`.

### Task 4: The keyboard path

**Files:** Create `crates/fk-engine/src/keyboard.rs`, `tests/it/keyboard.rs`.

**Interfaces — Consumes:** `KeyboardRouter`, `ZoneSettings`, `VelocityCurve::apply`, `recognize`, `Transport::{chord_zone_pressed, chord_zone_released, key_pressed}`.

**Interfaces — Produces:** `Render::chord(&self) -> Option<Chord>` (also published in telemetry).

- [ ] **Step 1:** tests, through `event_log`:
  - `r1_split_routes_right_and_left` (key 60 → channel 0, key 40 with Left on → channel 3);
  - `r2_accompaniment_feeds_chords_without_sound` (Left off, accompaniment on: key 40 logs nothing on the keyboard group and sets a chord);
  - `r3_note_off_follows_its_note_on` (change the split between on and off: the off goes to the on's channel);
  - `r3_octave_shifts_the_part`;
  - `r4_pedals_reach_every_part`;
  - `r5_touch_curve_maps_velocity`;
  - `r6_r7_chord_from_held_keys` (C-E-G below the split → C major event);
  - `r11_left_hold_keeps_or_clears`;
  - `r12_chord_changes_at_the_next_block`;
  - `r15_sync_start_starts_on_first_chord` (style loaded, sync start armed: the first chord-zone note logs the first style note in the same block);
  - `r18_sync_stop_stops_on_release`;
  - `r25_transpose_moves_keys_and_chord`;
  - `input_transpose_applies_before_zones`.
- [ ] **Steps 2–5:** commit `feat(engine): keyboard routing and chord recognition`.

### Task 5: The style sequencer: walking sections and bar lines

**Files:** Create `crates/fk-engine/src/sequencer.rs`, `tests/it/sequencer.rs`, and `tests/it/support.rs` additions (a `Style` built in code: sections with note events at known ticks, through `fk_style` types directly).

**Interfaces — Consumes:** `Style`, `SectionData`, `Transport::{request, bar_line, load_style}`, `Action`, `BarLine`.

**Interfaces — Produces:** `Render::position(&self) -> Option<(Section, u32 /*bar*/, u32 /*beat*/)>`.

- [ ] **Step 1:** tests. Frames are checked exactly against the pinned conversion:
  - `events_sound_at_their_frames` (120 BPM, 480 ppq, 48 kHz: tick 480 = frame 24 000, ±1);
  - `main_loops_on_its_bar_count`;
  - `degenerate_sections_play_whole_bars` (lengths 1 tick, bar − 3, 2 bars + 5, 0, and a section with no events: each plays round(n) ≥ 1 bars);
  - `r14_start_and_stop` (stop releases every sounding note in the same block);
  - `r16_variation_change_waits_for_the_bar` (with a fill per R20);
  - `r17_ending_then_stop`;
  - `r19_intro_then_main`;
  - `r20_early_fill_enters_mid_bar` (request at 0.25 of a bar: the fill's events from 0.25 on play from the request block);
  - `r23_changes_land_on_bar_lines` (proptest: random requests at random frames; every `SectionChanged` lands on a bar-line frame of the previous section or is an `Enter` per R20);
  - `r24_tempo_change_keeps_position`;
  - `r13_loading_while_running_switches_at_the_bar`;
  - `position_reports_bar_and_beat`.
- [ ] **Steps 2–5:** commit `feat(engine): style sequencer and section transitions`.

### Task 6: Accompaniment parts: transposition stand-in, mutes, setup, sounding notes

**Files:** Modify `crates/fk-engine/src/sequencer.rs`; create `crates/fk-engine/src/parts.rs` (the sounding-notes tables and the stand-in transposition, one function `stand_in_transpose(part: u8, key: u8, chord: Chord) -> u8`, documented as replaced by plan 2b), `tests/it/parts.rs`.

- [ ] **Step 1:** tests:
  - `rhythm_parts_are_never_transposed` (R32);
  - `stand_in_moves_by_the_root` (F: +5, G: −5, B: −1);
  - `r2b_without_chord_only_rhythm_plays`;
  - `r2b_accompaniment_off_releases_the_other_parts`;
  - `r26_mute_releases_and_silences_but_keeps_position`;
  - `chord_change_releases_by_the_played_key` (a note started under C ends with the C-transposed key after a change to F);
  - `full_sounding_table_releases_the_oldest` (table of 8, 10 overlapping notes);
  - `r33_setup_applied_on_load_and_start` (program change and CC7 from `setup` logged on the accompaniment group; SysEx counted in `sysex_ignored`);
  - `foreign_channel_events_are_counted`.
- [ ] **Steps 2–5:** commit `feat(engine): accompaniment parts, mutes and style setup`.

### Task 7: Panic, stress and stuck notes

**Files:** `crates/fk-engine/tests/it/stress.rs`.

- [ ] **Step 1:** tests:
  - `r27_panic_silences_everything_and_keeps_settings` (after Panic: zero voices within the steal fade, the transport is stopped, the held-key tracking is clear, and the zones, touch and effects are unchanged);
  - `no_note_on_without_its_note_off` (proptest, 64 cases: random input notes, pedals, split and part changes, transposes, variation and fill requests, tempo, mutes, start/stop and style reloads over 30 s of offline time; then all keys up, Stop, 1 s more. Every note-on in the log has a later note-off for the same group, channel and key, and the synth has 0 voices);
  - `hours_of_random_play_do_not_allocate` (`#[ignore]`, 3 simulated hours under `assert_no_alloc`, telemetry counters sane);
  - `rt_safety_under_assert_no_alloc` (the non-ignored 60 s version).
- [ ] **Steps 2–5:** fix what they find test-first; commit `test(engine): panic, stuck notes and stress`.

### Task 8: The cpal backend

**Files:** Create `crates/fk-backends/src/cpal_backend.rs`; modify `crates/fk-backends/{Cargo.toml,src/lib.rs}`; tests `tests/it/cpal.rs`.

**Interfaces — Produces:**
- `pub struct CpalBackend` with `fn open(cfg: &AudioConfig, cb: Box<dyn AudioCallback>) -> Result<CpalStream, BackendError>`;
- `pub fn hosts() -> Vec<String>`, `pub fn output_devices(host: Option<&str>) -> Result<Vec<String>, BackendError>`;
- `CpalStream { pub sample_rate: u32, pub buffer_frames: Option<u32>, pub channels: usize }` with `fn stop(self)`;
- `BackendError::{NoHost, NoDevice, Unsupported(String), Stream(String)}`.

The stream asks for `audio.sample_rate`, a fixed buffer of `audio.buffer_frames` (falling back to the device default when refused, reported in `buffer_frames: None`) and f32 output. It converts to the device's format when f32 is refused. Stream errors are counted (`CpalStream::errors()`), never logged from the callback.

- [ ] **Step 1:** tests that need no device:
  - `listing_never_panics` (hosts and devices return `Ok` or `Err`, any count);
  - `unknown_host_or_device_is_an_error`;
  - `open_on_a_missing_device_fails_cleanly`;
  - `#[ignore] plays_a_sine_on_the_default_device` (manual, 2 s).
- [ ] **Steps 2–5:** commit `feat(backends): cpal output`.

### Task 9: Documentation

`docs/technical/architecture.md`:
- the crate table gains `fk-engine` and `fk-backends`;
- new sections "The render" (order, groups, garbage, telemetry, event log), "Style sequencer" (time, bar lines, transitions, the transposition stand-in) and "Backends";
- the synth hand-off contract.

Also update:
- `docs/technical/testing.md` (engine tests, the offline backend, the stress test);
- `docs/technical/persistence.md` (`tuning.render_queue_capacity`);
- `CLAUDE.md` (the "Where things are" rows exist; add the stress command `cargo test --release -p fk-engine --test it stress:: -- --ignored`);
- the plan's "Execution notes".

Run `docs-sync-checker`. Commit `docs: the render and the backends`.

## Execution notes

What the code ended up with where it differs from the tasks above (each
recorded as a ruling in the plan's ledger):

- The cpal backend opens in two steps, `CpalBackend::plan(cfg)` and `CpalBackend::start(&plan, cb)`, so the render is built at the rate the device accepts; `hosts` and `output_devices` are associated functions. Real-time thread priority moves to plan 4b.
- Telemetry has `commands_deferred` instead of `commands_dropped`, and no `input_dropped`: a full queue refuses the producer's push, so the conductor and the input thread (plan 4b) count drops.
- A command that would let go of an asset is held back while the garbage queue is full (transport commands, Panic included, pass it); retired instruments are handed off before commands each pass; `Synth::keep` takes an instrument back into the retire list. A style replaced at a bar line waits in a spare slot, and loads wait until it leaves.
- Only a chord-zone key going down re-recognises the chord (spec R6 amended); releasing never changes it.
- The R15 and R18 tests live in the sequencer tests; the sounding-notes tables arrived with the sequencer (Task 5), because stop must release.
- Positions are floored with a 1e-6-tick epsilon and a crossed bar line clamps the position, against float drift.
- Turning accompaniment off and Panic forget the chord.
- The three-hour stress run is meant for `--release`, where `assert_no_alloc` is compiled out: it checks for panics, finite output and no retire overflow; the one-minute debug run is the allocation check.
- The limiter cost test compares the same frame count at 48 and 192 kHz with a 2× bound; the stuck-note property runs 24 cases of up to 80 operations.
