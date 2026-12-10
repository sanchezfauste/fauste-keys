# Disk Streaming Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A sampled instrument of several GB plays without loading fully.
Only the start of each large PCM WAV sample stays in memory; the rest
streams from disk on a reader thread into per-voice rings, and the
audio thread never waits.

**Architecture:**
- **`fk-synth/src/stream.rs`** (new):
  - `WavLayout` reads a WAV header from byte ranges.
  - `decode_pcm` turns a byte range into `f32` frames.
  - `StreamSource` describes one streamed file. Its id is registered in a
    process-wide registry the reader looks up.
  - `Rings` holds one lock-free single-producer ring per voice: the render
    asks, the reader fills.
  - `serve(&Rings, &impl FileSource) -> bool` runs one reader pass.
- **Loader:** decides which samples stream.
- **`Voice`:** reads frames past the preload from its ring.
- **`fk-engine`:** spawns the reader thread next to the render and reports
  underruns in the telemetry.

**Tech Stack:** Rust, `std::sync::atomic`, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-10-phase4-better-sound-design.md` §4.2

## Global Constraints

- **Real-time safety:** `Synth::handle` and `Synth::render` never
  allocate, lock, do I/O or wait. A frame not yet in the ring is
  silence, and `underruns` grows. The tests use `assert_no_alloc` around
  the render, as the existing ones do.
- **Indexing:** `fk-synth` and `fk-engine` deny
  `clippy::indexing_slicing`.
- **New config fields:** each has a default, a range in
  `Config::validate` and lenient loading. The config schema stays 3 (as built: no migration needed).
  - `sound.stream_threshold_bytes`: 2 MiB; 0 means never, else 64 KiB–1 GiB.
  - `sound.stream_preload_frames`: 65 536; range 4 096–1 048 576.
  - `sound.stream_buffer_frames`: 16 384 (ruling below); range
    4 096–262 144.
- **What streams:** only PCM WAV (16-, 24- and 32-bit integer, 32-bit
  float). FLAC, Ogg and SF2/SF3 samples load fully, as today.
- **Bad data:** a WAV header that does not parse, or a file that fails
  mid-play, never crashes. The sample loads fully, or the voice is
  silent; the reader logs once per file.

## Rulings made in the plan

- **Loops:** a streamed sample that a region loops past the preload is
  loaded fully instead, when memory allows. Without memory it is
  dropped, as today.
  - Why: the ring then only serves frames in order, and a loop wrap
    never waits on the disk.
  - Cost if wrong: memory for long looped samples.
- **Rings:** one ring per voice slot (`max_voices` rings), not one per
  voice plus one per fade slot.
  - A voice that starts streaming takes a free ring.
  - With none free, it plays its preload only. The rest is silence, and
    `underruns` counts each block.
  - Stolen voices keep their ring while they fade.
  - The rings take `max_voices · stream_buffer_frames · 2 · 4` bytes:
    about 32 MiB at 256 voices and 16 384 frames.
  - The spec's default of 32 768 frames would double that.
  - Cost if wrong: an audible gap on a very busy, mostly streamed
    texture.
- **No handle cache:** the reader opens each file per chunk
  (`FileSource::read_range`). It does not keep handles open.
  - Why: simpler, and the OS caches what matters.
  - Cost if wrong: extra system calls, on the reader thread only.
- **Where the reader lives:** its logic is in `fk-synth`
  (`stream::serve`), so it can be tested without the engine;
  `fk-engine` only owns the thread.

## Review Focus

1. **The sample file is deleted or truncated while a streamed note
   plays.** The voice goes silent. There is no panic, and the reader
   logs once.
2. **A note retriggered in the same voice slot before the reader caught
   up.** No frames from the earlier note are heard: the generation check
   blocks them.
3. **A region offset (`offset=`) past the preload.** The ring starts at
   the offset; it does not wait for frames before it.
4. **More streaming voices than rings.** Each voice plays its preload,
   then silence; nothing crashes.
5. **Instruments swapped or the library removed while voices stream.**
   The registry entry outlives the voices that use it, because each voice
   holds the sample's `Arc`.

---

### Task 1: Configuration and options

**Files:**
- Modify: `crates/fk-model/src/config.rs`: the three `SoundConfig`
  fields, `validate`, `SCHEMA_VERSION` 4.
- Modify: `crates/fk-synth/src/options.rs`: `LoadOptions` gains
  `stream_threshold_bytes: u64` and `preload_frames: usize`.
- Modify: `crates/fk-synth/src/synth.rs`: `SynthSettings` gains
  `stream_buffer_frames: usize`, with 0 meaning no rings; `from_config`
  fills it.
- Modify: every `LoadOptions { .. }` and `SynthSettings { .. }` literal
  in the tests, benches and fuzz targets. They use `0` or the defaults.
- Test: `crates/fk-model/tests/it/config.rs`.

- [ ] Step 1: Write the failing test
  `stream_fields_have_defaults_and_ranges`.
  - Defaults are 2 MiB, 65 536 and 16 384.
  - A threshold of 1 KiB is clamped to 64 KiB with a warning.
  - A threshold of 0 stays 0.
  - The preload and buffer are clamped to their ranges.
- [ ] Step 2: Run `cargo test -p fk-model --test it config::`.
  Expected: FAIL.
- [ ] Step 3: Implement the fields. Also update
  `docs/technical/persistence.md` (the new rows).
- [ ] Step 4: Run `cargo test --workspace`. Expected: PASS.
- [ ] Step 5: Commit `feat(model): disk streaming settings`.

### Task 2: WAV layout and PCM decoding

**Files:**
- Create: `crates/fk-synth/src/stream.rs`. This task adds `WavLayout`,
  `PcmFormat` and `decode_pcm`.
- Modify: `crates/fk-synth/src/sfz/load.rs`: `FileSource` gains
  `fn read_range(&self, path: &Path, offset: u64, len: usize) -> std::io::Result<Vec<u8>>`.
  - The default reads the whole file and slices it.
  - `DiskFiles` seeks instead.
  - `MemFiles` (in `testing.rs`) slices.
- Test: `crates/fk-synth/tests/it/stream.rs` (new, with a `mod` line).

**Interfaces:**
- `pub enum PcmFormat { I16, I24, I32, F32 }`
- `pub struct WavLayout { pub data_offset: u64, pub frames: u64, pub channels: u8, pub rate: u32, pub format: PcmFormat, pub looped: Option<(u32, u32)> }`
- `pub fn wav_layout(files: &impl FileSource, path: &Path) -> Option<WavLayout>`
  - Walks the RIFF chunks with `read_range`.
  - Accepts `fmt ` tag 1, tag 3, or `0xFFFE` with a PCM or float
    subformat.
  - Accepts 1 or 2 channels.
  - Reads the first loop of the `smpl` chunk, wherever it sits.
- `pub fn decode_pcm(bytes: &[u8], format: PcmFormat, channels: u8, out: &mut [f32]) -> usize`
  - Writes interleaved values and returns the frames written.
  - It must not allocate.

- [ ] Step 1: Write the failing tests.
  - `wav_layout_matches_the_decoder`: for 16-, 24-, 32-bit integer and
    float `WavWriter` files, mono and stereo, with and without a loop,
    the layout's frames, channels, rate and loop equal `decode_audio`'s.
  - `decode_pcm_matches_the_decoder`: decoding the whole data range
    gives `decode_audio`'s samples, within 1e-6.
  - `bad_headers_give_none`: truncated, not RIFF, compressed tag 2, and
    3 channels each give `None`.
  - `read_range_slices`: `MemFiles` and `DiskFiles` (a temp file) return
    the same bytes.
- [ ] Step 2: Run `cargo test -p fk-synth --test it stream::`.
  Expected: FAIL.
- [ ] Step 3: Implement.
- [ ] Step 4: Run the same command. Expected: PASS.
- [ ] Step 5: Commit `feat(synth): read PCM WAV layouts and ranges`.

### Task 3: Streamed samples in the loader

**Files:**
- Modify: `crates/fk-synth/src/instrument.rs`:
  - `Sample` gains `pub stream: Option<Arc<StreamSource>>`.
  - `frames()` returns the source's total when it is streamed.
  - `value()` reads only what is resident.
- Modify: `crates/fk-synth/src/stream.rs`:
  - `pub struct StreamSource { pub id: u64, pub path: PathBuf, pub layout: WavLayout, pub preload: usize }`.
  - The registry: `register(source) -> Arc<StreamSource>`,
    `lookup(id) -> Option<Arc<StreamSource>>`, and `Drop` removes the
    entry. It is a `Mutex<HashMap>` in a `OnceLock`, never touched by
    the render.
- Modify: `crates/fk-synth/src/sfz/load.rs`:
  - `decode` streams a `.wav` whose decoded size (frames × channels ×
    the storage's bytes) is above `stream_threshold_bytes`, when the
    threshold is non-zero.
  - It reads only the header and the preload, which count against the
    memory limit.
  - After the region is built, a region that loops
    (`Continuous`/`UntilRelease`) past the preload promotes its sample
    to a full load, through `decode_audio`, as today.
- Test: `crates/fk-synth/tests/it/stream.rs`.

- [ ] Step 1: Write the failing tests.
  - `large_wav_streams_with_a_preload`:
    - Threshold 64 KiB, preload 4 096, a 100 000-frame mono WAV.
    - `frames()` is 100 000, the data holds 4 096 frames, the memory
      counted is 4 096 × 4 bytes, and `stream` is `Some`.
  - `small_and_compressed_samples_load_fully`: a small WAV and a FLAC
    over the threshold both have no `stream`.
  - `a_loop_past_the_preload_loads_fully`: a region with
    `loop_mode=loop_continuous loop_start=50000 loop_end=90000` on the
    large WAV loads it fully.
  - `zero_threshold_never_streams`.
  - `registry_forgets_dropped_sources`:
    - `lookup(id)` is `Some` while the bank lives.
    - It is `None` after the bank is dropped.
- [ ] Step 2: Run `cargo test -p fk-synth --test it stream::`.
  Expected: FAIL.
- [ ] Step 3: Implement.
- [ ] Step 4: Run `cargo test -p fk-synth --test it`. Expected: PASS.
- [ ] Step 5: Commit `feat(synth): stream large WAV samples from a preload`.

### Task 4: Rings, the voice and the reader pass

**Files:**
- Modify: `crates/fk-synth/src/stream.rs`:
  - `pub struct Rings`. It is built by `Synth::new` when
    `stream_buffer_frames > 0`, with `max_voices` rings, and shared as
    `Arc<Rings>`.
  - `pub fn serve(rings: &Rings, files: &impl FileSource) -> bool`. It
    reads at most one chunk of 4 096 frames per ring per pass and returns
    whether it did any work.
  - `Rings::underruns() -> u64`.
- Modify: `crates/fk-synth/src/voice.rs`:
  - `Voice` gains `ring: Option<(usize, u32)>` (ring index and
    generation).
  - `at()` reads resident frames from the sample and later frames from
    the ring.
  - `render` takes `rings: Option<&Rings>` and, after each block, stores
    the frame the voice still needs, `floor(pos) − 1`.
- Modify: `crates/fk-synth/src/synth.rs`:
  - `start_region` claims a free ring for a streamed sample and sends
    the request: source id, start = `max(preload, region start − 4)`,
    end, and a new generation.
  - `pub fn rings(&self) -> Option<Arc<Rings>>`.
- Ring protocol, one ring per slot, all fields atomic, with no locks:
  - The render writes `source`, `start`, `end` and `read = 0`, then
    `request = gen` with Release ordering.
  - The reader sees `request != served`. It sets `filled = 0`, then
    `served = gen` (Release), then fills frames `[start + filled, …)`
    up to `read + capacity` and `end`, and raises `filled` (Release).
  - The render uses a frame only when `served == gen` and the frame is
    below `start + filled` (Acquire loads). Otherwise the frame is 0 and
    one underrun is counted per block.
  - A read error stops that ring: `filled` stays, and the reader logs
    once per source.
- Test: `crates/fk-synth/tests/it/stream.rs`.

- [ ] Step 1: Write the failing tests. Each uses a synth with
  `stream_buffer_frames` 8 192 and a sample streamed from `MemFiles`.
  - `streamed_render_matches_full_load`:
    - Note-on and 60 000 frames of render, calling `serve` before every
      block.
    - The output equals the same instrument loaded fully (threshold 0),
      exactly frame for frame.
    - The render runs under `assert_no_alloc`.
  - `no_reader_is_silence_past_the_preload`:
    - Without `serve`, the frames past the preload are 0 and
      `underruns() > 0`.
    - Nothing panics.
  - `a_restarted_voice_ignores_old_frames`:
    - Note-on, serve, render 10 000 frames; note-off with a 0 release;
      note-on of another key in the same slot.
    - Render without serving: the frames past the preload are 0, not the
      old note's.
  - `more_streams_than_rings_play_their_preload`:
    - Two rings and four held notes.
    - No panic. The third and fourth notes are silent past their preload
      and count underruns.
  - `missing_file_mid_play_is_silent`:
    - Remove the file from a `MemFiles` (an `Arc<Mutex<..>>` test
      double), then serve.
    - The output is 0 and the test does not panic.
- [ ] Step 2: Run `cargo test -p fk-synth --test it stream::`.
  Expected: FAIL.
- [ ] Step 3: Implement.
- [ ] Step 4: Run `cargo test -p fk-synth --test it`. Expected: PASS.
- [ ] Step 5: Commit `feat(synth): stream voices through per-voice rings`.

### Task 5: The reader thread in the engine

**Files:**
- Modify: `crates/fk-engine/src/render.rs` (or wherever the render and
  its threads are spawned):
  - Spawn the thread `fk-stream` running
    `loop { if !serve(&rings, &DiskFiles) { sleep(1 ms) } }` until a stop
    flag.
  - It stops and is joined when the engine drops.
- Modify: `crates/fk-engine/src/telemetry.rs`: `stream_underruns` comes
  from `Rings::underruns`.
- Modify: `crates/fk-engine/src/sounds.rs` (or the loader):
  `LoadOptions::from_config` carries the streaming settings.
- Test: `crates/fk-engine/tests/it/` (the most fitting file).

- [ ] Step 1: Write the failing test `a_streamed_library_plays_through_the_engine`.
  - Write a large WAV and an SFZ to a temp dir, and set a 64 KiB
    threshold and a 4 096-frame preload.
  - Load the library and play a note on Right 1.
  - Drive the offline backend while waiting for the reader on a
    condition (poll `filled` through the telemetry or the output level,
    never a fixed sleep).
  - The audio after the preload's length is not silent.
- [ ] Step 2: Run it. Expected: FAIL.
- [ ] Step 3: Implement.
- [ ] Step 4: Run `cargo test --workspace`. Expected: PASS.
- [ ] Step 5: Commit `feat(engine): disk streaming reader thread`.

### Task 6: Documentation

- [ ] Write:
  - `docs/technical/architecture.md`: a new "Disk streaming" section and
    the crate rows.
  - `docs/user/settings.md`: what streaming means for memory.
  - `docs/technical/persistence.md`: the new fields.
  - The main spec's §4.4 "Memory" line.
  - The Phase 4 spec's "As built (plan 4.2)" notes, with this plan's
    rulings.
  - `CLAUDE.md`, if a command changes.
- [ ] Run the gate. Commit `docs: disk streaming`.
