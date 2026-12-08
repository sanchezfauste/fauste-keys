# Phase 1 · Plan 1 — Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Cargo workspace with `fk-model` (config, notes, chords, chord recognition, touch response, keyboard zone routing), `fk-midi` (MIDI messages and a total SMF reader) and `fk-store` (paths, atomic writes, lenient config loading), all tested.

**Architecture:** Three library crates following Fauste Player's patterns. `fk-model` is pure and its runtime functions are allocation-free (fixed-size types) because the render will call them on the audio thread. `fk-midi` parses untrusted bytes without panicking. `fk-store` copies Fauste Player's atomic-write and lenient-loading designs.

**Tech Stack:** Rust 1.98.1, edition 2024; serde, serde_json, thiserror, directories, tracing; dev: proptest, tempfile, assert_no_alloc.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§1.3, §2.1, §2.4, §3.2, §3.3, §5.2, §5.3, §8).

Phase 1 plans: **1 foundation** (this) · 2 styles and arranger rules · 3 synth · 4 engine, backends and MIDI input · 5 app, docs and listening session.

## Global Constraints

- English everywhere; no brand or product names (spec §1.2).
- `unsafe_code = "forbid"`; `unwrap_used`, `expect_used`, `panic` denied outside tests; `fk-model` also denies `clippy::indexing_slicing`.
- Every user-changeable value is a `Config` field with a default and a clamp range in `Config::validate` (CLAUDE.md rule 4).
- Functions the render will call (`recognize`, `VelocityCurve::apply`, `KeyboardRouter::*`, `KeySet::*`) never allocate: tests wrap them in `assert_no_alloc`.
- Parsers never panic on any input (proptest over random bytes).
- Branch `feat/phase1-foundation`; Conventional Commits with scopes `model`, `midi`, `store`, `deps`, `docs`; commit only with fmt, clippy and tests green.

## Review Focus

1. **Overlapping chord shapes** (C6 vs Am7, Cdim7 in any inversion): the lowest key must decide the root when it is a valid root; test `fingered_ambiguous_shapes_prefer_lowest_key_root` in Task 4.
2. **A note-off after the split point or parts changed while the key was held** must reach the parts that got the note-on (no stuck notes): test `r3_note_off_follows_note_on_parts_after_split_change` in Task 5.
3. **Truncated or lying SMF chunk lengths** (length past end of file, a huge length): the reader stops with a typed error, never reads out of bounds or allocates the claimed length: tests `chunk_length_past_end_is_truncated_error` and `claimed_length_is_not_preallocated` in Task 6.
4. **A hand-edited `config.json` with one bad field** keeps every other field: test `one_bad_field_keeps_the_rest` in Task 8.
5. **Velocity 0 note-on** (running-status note-off idiom) is a note-off everywhere: tests `note_on_velocity_zero_is_note_off` (Task 6) and the router never routes it as a new note.

---

### Task 1: Workspace scaffold

**Files:**
- Create: `Cargo.toml`, `deny.toml`, `README.md`, `crates/fk-model/{Cargo.toml,src/lib.rs,tests/it/main.rs}`, `crates/fk-midi/{…same}`, `crates/fk-store/{…same}`, `test-data/README.md`

- [ ] **Step 1:** Write the workspace `Cargo.toml`: `resolver = "3"`, `members = ["crates/*"]`; `[workspace.package]` `version = "0.1.0"`, `edition = "2024"`, `rust-version = "1.98"`, `publish = false`, `license = "GPL-3.0-or-later"`; `[workspace.dependencies]` for the internal crates by path plus `serde = { version = "1.0.229", features = ["derive"] }`, `serde_json = "1.0.151"`, `thiserror = "2.0.21"`, `directories = "6.0.0"`, `tracing = "0.1.44"`, `proptest = "1.11.0"`, `tempfile = "3.27.0"`, `assert_no_alloc = "1.1.2"`; the `[workspace.lints]` and `[profile.*]` sections copied from Fauste Player's `Cargo.toml` (lints: `unsafe_code = "forbid"`, clippy `unwrap_used`/`expect_used`/`panic = "deny"`; profiles: `panic = "unwind"`, dev `debug = "line-tables-only"`, deps `debug = false`).
- [ ] **Step 2:** Each crate: `Cargo.toml` with `*.workspace = true` package fields, `[lints] workspace = true`; `fk-model/src/lib.rs` starts with `#![deny(clippy::indexing_slicing)]`. Each has `tests/it/main.rs` (empty module list) and `[[test]] name = "it" path = "tests/it/main.rs"`.
- [ ] **Step 3:** `deny.toml`: licenses allow list (MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause, BSD-3-Clause, ISC, Unicode-3.0, Zlib, MPL-2.0, GPL-3.0-or-later, CC0-1.0), `yanked = "deny"`, bans `multiple-versions = "warn"`. `README.md`: one paragraph from spec §1, the roadmap table's phase names, build commands, licence. `test-data/README.md`: `FK_TEST_STYLES` and `FK_TEST_MIDI` point at local corpora; the folder is git-ignored except this file.
- [ ] **Step 4:** Run `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`. Expected: all pass (0 tests).
- [ ] **Step 5:** Commit `build: add the workspace and the foundation crates`.

### Task 2: Configuration (`fk-model::config`)

**Files:**
- Create: `crates/fk-model/src/config.rs`; Test: `crates/fk-model/tests/it/config.rs`

**Interfaces:**
- Produces: `pub struct Config { schema_version: u32, audio: AudioConfig, midi: MidiConfig, arranger: ArrangerConfig, sound: SoundConfig, ui: UiConfig, limits: Limits, tuning: Tuning }`, all `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default via impl)]` with `#[serde(default)]`; `pub struct ConfigWarning { pub field: &'static str, pub message: String }`; `impl Config { pub const SCHEMA_VERSION: u32 = 1; pub fn validate(&mut self) -> Vec<ConfigWarning> }`; `pub enum ChordMode { SingleFinger, Fingered, FullKeyboard }`; config stores `midi.touch: VelocityCurve` (the enum is created with Task 2, `apply` comes with Task 5).

Fields, defaults and ranges (clamp outside the range with a warning; non-finite floats reset to default):

| Field | Default | Range |
|---|---|---|
| `audio.host` / `audio.device` | `None` (system default) | — |
| `audio.sample_rate` | 48000 | 22050..=192000 |
| `audio.buffer_frames` | 128 | 16..=4096 |
| `midi.inputs` | `None` (= all ports) | — |
| `midi.touch` | `VelocityCurve::Normal` | `Fixed(v)`: v 1..=127 |
| `midi.input_transpose` | 0 | −24..=24 |
| `midi.rescan_ms` | 2000 | 250..=60000 |
| `arranger.chord_mode` | `Fingered` | — |
| `arranger.split_point` | 54 | 0..=127 |
| `arranger.sync_start` | true | — |
| `arranger.sync_stop` | false | — |
| `arranger.fill_on_change` | true | — |
| `arranger.late_fill_threshold` | 0.75 | 0.0..=1.0 |
| `arranger.tap_taps` | 4 | 2..=8 |
| `arranger.tap_starts` | true | — |
| `arranger.tempo_hold` | false | — |
| `arranger.left_hold` | true | — |
| `arranger.bass_inversion` | false | — |
| `arranger.stop_with_ending` | false | — |
| `sound.sources` | `[]` (paths) | — |
| `sound.max_voices` | 256 | 16..=2048 |
| `sound.master_volume` | 0.8 | 0.0..=1.0 |
| `sound.drum_bank_msbs` | `[120, 126, 127]` | each 0..=127 |
| `sound.sample_storage` | `F32` (`F32 \| I16`) | — |
| `ui.language` | `None` (follow OS) | — |
| `ui.scale` | 1.0 | 0.5..=3.0 |
| `limits.max_style_file_bytes` | 8 MiB | 64 KiB..=64 MiB |
| `limits.max_smf_bytes` | 16 MiB | 64 KiB..=256 MiB |
| `limits.max_sample_memory_bytes` | 4 GiB | 64 MiB..=64 GiB |
| `limits.max_sfz_regions` | 100 000 | 1000..=1 000 000 |
| `limits.backup_count` | 3 | 0..=20 |
| `tuning.max_commands_per_block` | 64 | 1..=1024 |
| `tuning.midi_queue_capacity` | 1024 | 64..=65536 |
| `tuning.voice_steal_fade_ms` | 2.0 | 0.5..=50.0 |
| `tuning.release_tail_limit_ms` | 10000 | 100..=60000 |
| `tuning.conductor_tick_ms` | 10 | 1..=100 |
| `tuning.sounding_notes_per_part` | 64 | 8..=512 |

- [ ] **Step 1:** Tests: `defaults_validate_without_warnings`; `out_of_range_clamps_with_warning` (buffer_frames 8 → 16, warning field `"audio.buffer_frames"`); `nan_float_resets_to_default` (late_fill_threshold NaN → 0.75); `fixed_touch_out_of_range_clamps` (`Fixed(0)` → `Fixed(1)`); `serde_round_trip_preserves_config`; `missing_fields_take_defaults` (`{"audio":{}}` deserializes to defaults).
- [ ] **Step 2:** Run `cargo test -p fk-model --test it config::` — FAIL (module missing).
- [ ] **Step 3:** Implement `config.rs` with a generic `clamp_to` and `clamp_finite` helper like Fauste Player's (`fp-model/src/config.rs`), one doc comment per field with default and range.
- [ ] **Step 4:** Run the tests — PASS.
- [ ] **Step 5:** Commit `feat(model): add the configuration with defaults and ranges`.

### Task 3: Notes, key sets and chords

**Files:**
- Create: `crates/fk-model/src/note.rs`, `crates/fk-model/src/chord.rs`; Test: `crates/fk-model/tests/it/chord.rs`

**Interfaces:**
- Produces:
  - `pub struct KeySet([u64; 2])` (`Copy`, `Default`): `insert(u8)`, `remove(u8)`, `contains(u8) -> bool`, `is_empty()`, `lowest() -> Option<u8>`, `highest() -> Option<u8>`, `len() -> u32`, `pitch_classes() -> u16` (bit *n* = pitch class *n*), `below(split: u8) -> KeySet`, `at_or_above(split: u8) -> KeySet`, `iter() -> impl Iterator<Item = u8>` (no allocation). Keys > 127 are ignored.
  - `pub struct PitchClass(u8)` (0..=11, C = 0).
  - `pub enum ChordType` — exactly these variants in this order with these interval sets (semitones above the root; `(7)` marks a perfect fifth that recognition treats as optional): `Major {0,4,(7)}`, `Sixth {0,4,(7),9}`, `Maj7 {0,4,(7),11}`, `Maj7Sharp11 {0,4,6,(7),11}`, `Add9 {0,2,4,(7)}`, `Maj7Nine {0,2,4,(7),11}`, `SixNine {0,2,4,(7),9}`, `Aug {0,4,8}`, `Minor {0,3,(7)}`, `Minor6 {0,3,(7),9}`, `Minor7 {0,3,(7),10}`, `Minor7Flat5 {0,3,6,10}`, `MinorAdd9 {0,2,3,(7)}`, `Minor7Nine {0,2,3,(7),10}`, `Minor7Eleven {0,3,5,(7),10}`, `MinorMaj7 {0,3,(7),11}`, `MinorMaj7Nine {0,2,3,(7),11}`, `Dim {0,3,6}`, `Dim7 {0,3,6,9}`, `Seventh {0,4,(7),10}`, `SevenSus4 {0,5,(7),10}`, `SevenFlat5 {0,4,6,10}`, `SevenNine {0,2,4,(7),10}`, `SevenSharp11 {0,4,6,(7),10}`, `SevenThirteen {0,4,(7),9,10}`, `SevenFlat9 {0,1,4,(7),10}`, `SevenFlat13 {0,4,(7),8,10}`, `SevenSharp9 {0,3,4,(7),10}`, `Maj7Aug {0,4,8,11}`, `SevenAug {0,4,8,10}`, `OnePlusEight {0}`, `OnePlusFive {0,7}`, `Sus4 {0,5,7}`, `OnePlusTwoFive {0,2,7}`. `ChordType::ALL: [ChordType; 34]`; `fn intervals(self) -> u16` (pitch-class mask relative to root, fifth included); `fn optional_fifth(self) -> bool` (true where marked).
  - `pub struct Chord { pub root: PitchClass, pub kind: ChordType, pub bass: Option<PitchClass> }` with `fn transposed(self, semitones: i8) -> Chord` (root and bass wrap mod 12).

- [ ] **Step 1:** Tests: `keyset_insert_remove_lowest_highest`; `keyset_ignores_keys_above_127`; `keyset_pitch_classes_folds_octaves` (keys 60, 72, 64 → bits 0 and 4); `keyset_split_halves` (`below(54)` / `at_or_above(54)`); `chord_types_have_34_entries_in_spec_order` (assert `ALL[0] == Major`, `ALL[18] == Dim7`, `ALL[33] == OnePlusTwoFive`); `every_chord_type_contains_its_root`; `chord_transposed_wraps` (B major + 2 → C# major; bass E + 10 → D); `keyset_ops_do_not_allocate` (`assert_no_alloc` around insert/iter/pitch_classes).
- [ ] **Step 2:** Run `cargo test -p fk-model --test it chord::` — FAIL.
- [ ] **Step 3:** Implement `note.rs` (`KeySet`, `PitchClass`) and `chord.rs` (`ChordType` with a `const` table of `(mask, optional_fifth)`, `Chord`). The format's mute-mask bit order is **not** assumed here; Plan 2 adds the mapping table.
- [ ] **Step 4:** Run the tests — PASS.
- [ ] **Step 5:** Commit `feat(model): add key sets and the chord dictionary`.

### Task 4: Chord recognition (R6–R8, R10)

**Files:**
- Create: `crates/fk-model/src/recognize.rs`; Test: `crates/fk-model/tests/it/recognize.rs`

**Interfaces:**
- Consumes: `KeySet`, `Chord`, `ChordType`, `ChordMode` (Tasks 2–3).
- Produces: `pub fn recognize(keys: KeySet, mode: ChordMode, bass_inversion: bool) -> Recognition`; `pub enum Recognition { Chord(Chord), NoChange }`. Empty `keys` → `NoChange` (left hold is applied by the caller, Plan 2). `FullKeyboard` behaves as `Fingered` in Phase 1.

Fingered algorithm (deterministic, document it on the function). **Amended at review:** exact matches on any root are tried before fifth-omitted matches (F-A-D is D minor, not F6 without its fifth); the lowest-key preference applies within each kind of match.

```text
pcs = keys.pitch_classes()
if keys.len() == 1                      -> Major on that key
if pcs has one bit and keys.len() >= 2  -> OnePlusEight on it
candidates = for root in 0..12 where pcs has root, for kind in ChordType::ALL:
    rel = pcs rotated so root = bit 0
    match if rel == kind.intervals()
          or (kind.optional_fifth() and rel == kind.intervals() without bit 7)
pick, first among exact matches, then among fifth-omitted matches:
      (1) a candidate whose root is the lowest key's pitch class, earliest in ALL;
      (2) else the candidate earliest in ALL, ties by lowest root pitch class.
none -> NoChange
bass = if bass_inversion { Some(lowest key pc) if it differs from root } else { None }
```

Single finger (R8; root = highest key): 1 key → Major; highest + any white key below → Seventh; + any black key below → Minor; + both a white and a black key below → Minor7; more than 3 keys → Fingered.

- [ ] **Step 1:** Tests:
  - `r7_every_type_in_every_root_root_position` (loop over `ALL` × 12 roots, build keys from the intervals at octave 4, expect that chord; except `OnePlusEight`, built as root + octave).
  - `r7_inversions_recognised_with_root_preferred` (C major E-G-C → C major; C7 Bb-C-E-G → C7 with no bass).
  - `fingered_ambiguous_shapes_prefer_lowest_key_root` (C-E-G-A → C Sixth; A-C-E-G → A Minor7; C-Eb-F#-A → C Dim7; Eb-F#-A-C → Eb Dim7).
  - `r7_fifth_may_be_omitted` (C-E-Bb → C Seventh).
  - `r6_unknown_set_is_no_change` (C-C#-D → NoChange).
  - `r8_single_finger_shapes` (C → C major; C+lower white → C7; C+lower black → Cm; C+both → Cm7).
  - `r10_bass_inversion_reports_lowest_key` (E-G-C with bass inversion → C major, bass E; without → bass None).
  - `recognize_does_not_allocate`.
- [ ] **Step 2:** Run `cargo test -p fk-model --test it recognize::` — FAIL.
- [ ] **Step 3:** Implement `recognize.rs` per the algorithm above, no allocation (iterate fixed arrays).
- [ ] **Step 4:** Run the tests — PASS.
- [ ] **Step 5:** Commit `feat(model): recognise chords in fingered and single-finger modes`.

### Task 5: Touch response and keyboard zone routing (R1–R3, R5)

**Files:**
- Create: `crates/fk-model/src/touch.rs`, `crates/fk-model/src/zones.rs`; Test: `crates/fk-model/tests/it/zones.rs`

**Interfaces:**
- Produces:
  - `pub enum VelocityCurve { Soft, Normal, Hard, Fixed(u8), Table(Vec<u8>) }` (`Serialize`/`Deserialize`; 128 entries checked by `Config::validate`; `Table` is built off-thread and only read on the audio thread); `fn apply(&self, v: u8) -> u8`: 0 → 0 always; `Normal` identity; `Soft` = round(127·(v/127)^0.6); `Hard` = round(127·(v/127)^1.6); `Fixed(f)` = f; `Table(t)` = t[v]; every non-zero input gives at least 1.
  - `pub enum KeyboardPart { Right1, Right2, Right3, Left }`; `pub struct PartsMask(u8)` with `contains`, `insert`, `is_empty`, `iter`.
  - `pub struct ZoneSettings { pub split_point: u8, pub accompaniment: bool, pub enabled: PartsMask }` (Right1 is always treated as enabled).
  - `pub struct KeyboardRouter` (fixed `[PartsMask; 128]` plus `chord_keys: KeySet`): `fn note_on(&mut self, key: u8, zones: &ZoneSettings) -> PartsMask` (R1, R2: the parts that sound), `fn note_off(&mut self, key: u8) -> PartsMask` (R3: the parts recorded at note-on, then cleared), `fn chord_keys(&self) -> KeySet` (keys currently held in the chord zone, recorded at note-on with accompaniment on), `fn clear(&mut self)` (panic).

Routing table (R1, R2): key ≥ split → enabled right parts; key < split and `Left` enabled → `Left`; key < split, `Left` off, accompaniment off → right parts; key < split, `Left` off, accompaniment on → no part sounds (the key only feeds chords). Chord zone: key < split and accompaniment on.

- [ ] **Step 1:** Tests: `r5_curves_map_endpoints` (every curve: 0→0, 127→127 except Fixed; Soft(64) = 84, Hard(64) = 42; Fixed(100)(5) = 100); `r5_nonzero_never_maps_to_zero` (all v 1..=127, all curves); `r1_keys_above_split_play_right_parts`; `r2_left_zone_feeds_chords_when_accompaniment_on`; `r2_without_accompaniment_whole_keyboard_plays_right`; `r3_note_off_follows_note_on_parts_after_split_change`; `router_never_double_counts_a_retriggered_key` (two note-ons of key 60 then one note-off returns the union and clears); `router_does_not_allocate`.
- [ ] **Step 2:** Run `cargo test -p fk-model --test it zones::` — FAIL.
- [ ] **Step 3:** Implement `touch.rs` (curves through `f32::powf`, `round`, clamp to 1..=127) and `zones.rs`.
- [ ] **Step 4:** Run the tests — PASS.
- [ ] **Step 5:** Commit `feat(model): add touch response and keyboard zone routing`.

### Task 6: MIDI messages and the SMF reader (`fk-midi`)

**Files:**
- Create: `crates/fk-midi/src/{lib.rs,message.rs,smf.rs,error.rs}`, `crates/fk-midi/src/testing.rs` (behind `#[cfg(any(test, feature = "testing"))]`, feature `testing` for other crates' tests); Test: `crates/fk-midi/tests/it/{message.rs,smf.rs}`

**Interfaces:**
- Produces:
  - `pub enum MidiMessage { NoteOff{ch,key,vel}, NoteOn{ch,key,vel}, PolyPressure{ch,key,value}, ControlChange{ch,cc,value}, ProgramChange{ch,program}, ChannelPressure{ch,value}, PitchBend{ch,value: i16 /* −8192..=8191 */} }` (all `u8` channels 0..=15) with `fn parse(bytes: &[u8]) -> Option<MidiMessage>` (live input; a NoteOn with velocity 0 becomes NoteOff) and `fn to_bytes(&self) -> ([u8; 3], usize)`.
  - `pub struct Smf { pub format: u16, pub division: Division, pub tracks: Vec<Track> }`, `pub enum Division { TicksPerQuarter(u16), Smpte { fps: i8, ticks_per_frame: u8 } }`, `pub struct Track { pub events: Vec<TrackEvent> }`, `pub struct TrackEvent { pub tick: u64 /* absolute */, pub kind: EventKind }`, `pub enum EventKind { Channel(MidiMessage), SysEx(Vec<u8> /* without F0 */), Meta(MetaEvent) }`, `pub enum MetaEvent { Tempo(u32 /* µs per quarter */), TimeSignature{num,denom_pow2,clocks,thirty_seconds}, KeySignature{sharps: i8, minor: bool}, Marker(Vec<u8>), Text{kind: u8, bytes: Vec<u8>}, Lyric(Vec<u8>), TrackName(Vec<u8>), EndOfTrack, Other{kind: u8, data: Vec<u8>} }`.
  - `pub fn parse_smf(bytes: &[u8], max_bytes: usize) -> Result<Smf, SmfError>`; unknown chunks (`MTrk` is the only track chunk) are skipped; bytes after the last declared track are returned by `pub fn trailing_chunks(bytes: &[u8]) -> TrailingChunks` (an iterator of `(tag: [u8;4], body: &[u8])` over the chunks after the declared tracks; Plan 2 uses it for `CASM`).
  - `pub enum SmfError { TooLarge { len: usize, max: usize }, NotSmf, Format2Unsupported, BadHeader }`. A truncated track is **not** an error: it keeps the events read so far and adds a warning: `Smf` gets `pub warnings: Vec<SmfWarning>` with `SmfWarning::TruncatedTrack { track: usize }`, `SmfWarning::BadEvent { track: usize, offset: usize }`.
  - `testing::SmfWriter` — builds format-0/1 files from `(delta, bytes)` events for tests in every crate.
- [ ] **Step 1:** Tests:
  - message: `note_on_velocity_zero_is_note_off`; `parse_rejects_status_less_bytes`; `pitch_bend_is_centered` (`E0 00 40` → 0; `E0 7F 7F` → 8191; `E0 00 00` → −8192); `round_trip_to_bytes`.
  - smf: `reads_format0_with_tempo_and_notes` (written with `SmfWriter`: tempo 500000 at 0, note on 60 at 0, off at 96 → absolute ticks 0, 0, 96); `running_status_is_followed`; `reads_format1_tracks_separately`; `sysex_f0_and_f7_forms`; `lyrics_and_markers_are_kept`; `format2_is_rejected`; `too_large_is_rejected_before_parsing` (max 100 bytes); `chunk_length_past_end_is_truncated_error` (track length says 1000, file has 20 bytes of track → events read, warning `TruncatedTrack`); `claimed_length_is_not_preallocated` (a 30-byte file declaring a 0xFFFF_FFF0 track length parses with a warning and no huge allocation — assert via process-wide `assert_no_alloc` is not usable here; instead assert `Vec::capacity` of the events ≤ 64); `trailing_chunks_yields_bytes_after_tracks` (a format-0 SMF followed by a `CASM` chunk of 4 bytes → one item `(*b"CASM", [1,2,3,4])`); `random_bytes_never_panic` (proptest, 10 000 cases, arbitrary `Vec<u8>` up to 4 KiB, plus mutated valid files).
- [ ] **Step 2:** Run `cargo test -p fk-midi --test it` — FAIL.
- [ ] **Step 3:** Implement with a bounds-checked byte cursor (`get`, `checked_add`), variable-length quantities capped at 4 bytes, never allocating more than the bytes actually remaining.
- [ ] **Step 4:** Run the tests — PASS.
- [ ] **Step 5:** Commit `feat(midi): add MIDI messages and a total Standard MIDI File reader`.

### Task 7: MIDI corpus test

**Files:**
- Create: `crates/fk-midi/tests/it/corpus.rs`

- [ ] **Step 1:** `#[ignore] fn corpus_parses_without_panic()`: walks `FK_TEST_MIDI` (default `../../test-data/midi` relative to the crate) recursively for `.mid`, `.midi`, `.kar` (any case); parses each with `max_bytes = 16 MiB`; prints counts per outcome (ok, ok-with-warnings, each error kind) and the first 20 failures; passes with a note when the folder is missing or empty.
- [ ] **Step 2:** Run `FK_TEST_MIDI=$HOME/MIDIS cargo test --release -p fk-midi --test it corpus:: -- --ignored --nocapture`. Expected: PASS; every file `ok` or `ok-with-warnings`. A failure is investigated with `superpowers:systematic-debugging` and fixed test-first in Task 6's tests.
- [ ] **Step 3:** Commit `test(midi): parse a local MIDI corpus on demand`.

### Task 8: Store — paths, atomic writes, lenient config (`fk-store`)

**Files:**
- Create: `crates/fk-store/src/{lib.rs,paths.rs,atomic.rs,lenient.rs,config_io.rs}`; Test: `crates/fk-store/tests/it/{atomic.rs,config_io.rs}`

**Interfaces:**
- Consumes: `fk_model::config::{Config, ConfigWarning}`.
- Produces: `pub struct AppPaths { pub data: PathBuf, pub logs: PathBuf }` with `fn resolve() -> io::Result<AppPaths>` (`FAUSTE_KEYS_HOME` when set, else `directories::ProjectDirs::from("", "", "fauste-keys")` data dir) and `fn config_file(&self) -> PathBuf` (`data/config.json`); `pub fn write_atomic(path: &Path, bytes: &[u8], backups: usize) -> io::Result<()>` and `pub fn backup_path(path: &Path, n: usize) -> PathBuf` (copied from Fauste Player's `fp-store/src/atomic.rs`, including the Windows retry); `pub fn load_config(path: &Path, backups: usize) -> LoadedConfig` with `pub struct LoadedConfig { pub config: Config, pub source: LoadSource, pub warnings: Vec<String> }`, `pub enum LoadSource { Primary, Backup(usize), Defaults }`; `pub fn save_config(path: &Path, config: &Config, backups: usize) -> io::Result<()>`; `AppPaths::from_home(home: Option<PathBuf>) -> io::Result<AppPaths>` (what `resolve` calls with `FAUSTE_KEYS_HOME`).

Rules: a missing file → defaults with no warning; unparseable JSON → the newest parseable backup, else defaults, the bad file renamed `config.json.corrupt-<unix secs>`; a `schema_version` above `Config::SCHEMA_VERSION` → defaults and the file left untouched (warning "written by a newer version"); each field taken on its own (Fauste Player's `lenient.rs` merge, without its rename table); then `Config::validate` warnings appended.

- [ ] **Step 1:** Tests: `write_atomic_replaces_and_keeps_backups` (3 writes, backups 2 → `.bak1` has write 2, `.bak2` write 1); `stale_tmp_never_replaces_good_file` (a leftover `config.json.tmp` with garbage; load reads the good file); `missing_file_gives_defaults_silently`; `corrupt_file_falls_back_to_backup_and_is_quarantined`; `newer_schema_is_left_untouched`; `one_bad_field_keeps_the_rest` (`{"audio":{"buffer_frames":"big","sample_rate":44100}}` → buffer 128, rate 44100, one warning naming `audio/buffer_frames`); `validate_warnings_are_reported` (buffer 8 → 16 with a warning); `fauste_keys_home_overrides_data_dir`.
- [ ] **Step 2:** Run `cargo test -p fk-store --test it` — FAIL.
- [ ] **Step 3:** Implement, porting Fauste Player's `atomic.rs` and `lenient.rs` (adapted to `fk_model::Config`).
- [ ] **Step 4:** Run the tests — PASS.
- [ ] **Step 5:** Commit `feat(store): add atomic writes and lenient configuration loading`.

### Task 9: Technical documentation and plan close

**Files:**
- Create: `docs/technical/README.md`, `docs/technical/architecture.md`, `docs/technical/persistence.md`, `docs/technical/testing.md`

- [ ] **Step 1:** `architecture.md`: the crate table of spec §2.1 marking which crates exist; `persistence.md`: the files of spec §5.3 that exist now, and one row per `Config` field (default, range) — the table from Task 2; `testing.md`: test layout (one `it` binary per crate), the corpus tests and their variables, `assert_no_alloc`; `README.md`: index of these pages.
- [ ] **Step 2:** Run the full gate: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`. Expected: all green.
- [ ] **Step 3:** Commit `docs: describe the foundation crates, configuration and tests`.
- [ ] **Step 4:** Review: dispatch a fresh reviewer (`superpowers:requesting-code-review`, most capable model) on `master...HEAD`, and the `docs-sync-checker` agent; fix Critical/Important findings test-first; record Minor ones in `.superpowers/sdd/phase1-plan1/progress.md`.
- [ ] **Step 5:** Merge locally: `git checkout master && git merge --no-ff feat/phase1-foundation -m "Merge branch 'feat/phase1-foundation'"` with a summary body; delete the branch.
