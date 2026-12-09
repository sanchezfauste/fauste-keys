# Phase 1 · Plan 3b — SFZ, Sample Decoding, Effects and the Sound Map Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `fk-synth` also plays SFZ instruments and SF3 sounds (samples decoded from WAV, FLAC and Ogg Vorbis), renders the shared reverb and chorus and the master EQ and limiter, and `fk-model`/`fk-store` resolve a style's sound requests through an editable sound map.

**Architecture:** The instrument model gains the SFZ concepts (groups and "off by", release triggers, round robin, random, key switches, velocity curves, one-shot), so both loaders produce the same `Instrument`. `decode` wraps symphonia for every compressed or PCM sample. `fx` holds allocation-free effect units fed by the synth's reverb and chorus buses. The sound map is pure data and a pure resolver in `fk-model`; `fk-store` loads and saves it leniently.

**Tech Stack:** Rust 1.98, edition 2024; new dependency `symphonia = { version = "0.6.1", default-features = false, features = ["wav", "pcm", "flac", "ogg", "vorbis"] }` (MPL-2.0, allowed by `deny.toml`) in `fk-synth` only.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§2.3, §4.2, §4.3, §4.4, §5.3, §8).

Out of scope here: reporting substitutions in the snapshot and wiring the sound map to loaded sources (plan 4, engine); pre-filling the sound sources with a system SoundFont on first start (plan 5, app).

Phase 1 plans: 1 foundation (done) · 2 styles and sections (done) · 2b chord tables (waits for the format guide) · 3a synth core and SF2 (done) · **3b SFZ, decoding, effects, sound map** (this) · 4 engine, backends, MIDI input · 5 app.

## Global Constraints

- English everywhere; no brand or product names (spec §1.2): effect designs are described by structure (feedback-delay network, comb and all-pass), never by a product's name.
- `unsafe_code = "forbid"`; `unwrap_used`, `expect_used`, `panic` denied outside tests; `fk-synth` denies `clippy::indexing_slicing`.
- `Synth::handle`, `Synth::render`, `Synth::set_instrument` and every `fx` unit's `process` and `set_*` are allocation-free and panic-free (tests wrap them in `assert_no_alloc`). Effect buffers are sized at construction for the largest setting.
- Loaders and parsers are total: any bytes or text give a result with warnings, never a panic, never an allocation larger than the input and the limits imply.
- Every user-changeable value is a `Config` field with a default, a range in `Config::validate` and a row in `docs/technical/persistence.md`.
- Branch `feat/phase1-sfz-effects-soundmap`; Conventional Commits, scopes `synth`, `model`, `store` (and `docs`, `ci`, `deps`).

## Facts this plan pins

- **Groups:** a region has `group: u32` and `off_by: u32` (0 = none). A starting region of group `G ≠ 0` fades out (steal fade) the same channel's voices whose region has `off_by == G`, except voices of the same note-on. SF2 `exclusiveClass c` maps to `group = off_by = c` (replaces `Region::exclusive_class`).
- **Triggers:** `Trigger::{Attack, Release}`. Release regions start on the key's note-off (whether or not a pedal holds the attack voices) with the note-on velocity, at gain `10^(−rt_decay · t / 20)` where `t` is seconds since the note-on (`rt_decay` in dB/s, default 0).
- **Round robin:** each channel counts note-ons (`u32`, wrapping). A region with `seq_length = n > 1` plays when `counter % n + 1 == seq_position`.
- **Random:** one value `r` in [0, 1) per note-on from a xorshift32 seeded with 0x9E3779B9 when the synth is built; a region plays when `lorand ≤ r < hirand` (defaults 0 and 1; `hirand = 1` includes 1).
- **Key switches:** `Instrument::keyswitch: Option<KeySwitch { lo, hi, default: Option<u8> }>`; a region with `sw_last = Some(k)` plays only while the channel's last switch key is `k`. Notes in `lo..=hi` set it (and play only regions that cover them). Setting an instrument resets the switch to `default`.
- **Velocity curves:** `VelocityGain::Curve(Box<[f32; 128]>)`: gain = the table at the velocity. SFZ `amp_velcurve_N=g` points interpolate linearly; unspecified ends are vel 0 → 0 and vel 127 → 1. `amp_veltrack=p` without curve points → `Track(p/100)`.
- **One shot:** `LoopMode::OneShot` plays to the sample's end; note-off and the damper do not release it (all-sound-off and stealing still fade it).
- **SFZ units:** `volume` dB; `pan` −100..100 → −1..1; `ampeg_*` seconds, `ampeg_sustain` % → /100; `pitch_keytrack` cents per key; `transpose` semitones; `tune` cents; `cutoff` Hz; `resonance` dB; `fil_veltrack` cents at velocity 127 (→ cutoff raised by it, `velocity_cents = −fil_veltrack`); `loop_end` inclusive (→ +1); `offset` → start; note names `c4 = 60`, `#` sharp, `b` flat, octave −1..9. Defaults: `lokey 0`, `hikey 127`, `pitch_keycenter 60`, `pitch_keytrack 100`, `amp_veltrack 100`, `loop_mode` = `loop_continuous` when the sample file declares a loop, else `no_loop`.
- **SFZ text:** comments `//` to end of line and `/* … */`; headers `<control> <global> <master> <group> <region>`; `name=value` where a value runs to the next `name=`, header, comment or end of line (paths may hold spaces); `#define $NAME value` replaces `$NAME` in later values; `#include "path"` reads through the caller's file source, at most 16 levels deep, and all text read counts against `limits.max_sfz_text_bytes`. A region's opcodes are control ← global ← master ← group ← region (later wins). Backslashes in paths become `/`; paths resolve from the `.sfz` file's folder plus `default_path`.
- **Decoding:** `decode_audio(bytes, ext)` → interleaved `f32`, rate, channels 1 or 2 (more channels keep the first two), and a WAV `smpl` chunk's first loop as `(start, end_exclusive)`. SF3: a sample header with kind bit `0x10` holds Ogg Vorbis bytes at byte offsets `start..end` of `smpl`; its loop points are relative to the decoded sample.
- **Reverb:** an 8-line feedback-delay network with a Householder feedback matrix, a one-pole damping low-pass in each line, pre-delay, and decorrelated stereo taps. Base line lengths in ms `[29.7, 37.1, 41.1, 43.7, 47.3, 53.9, 59.3, 67.1] × size`; line gain `10^(−3 · len_s / T60)`. Types (T60 s, damping Hz, pre-delay ms, size): Room (0.6, 6000, 5, 0.45), Hall (2.2, 5000, 20, 1.0), Stage (1.5, 7000, 12, 0.75), Plate (1.8, 9000, 0, 0.55). Buffers sized for size 1.0 at the build rate.
- **Chorus:** two modulated delay lines (L, R; LFO phases 90° apart, sine), linear interpolation. Chorus: base 15 ms, depth 5 ms, rate 0.8 Hz, no feedback (later lowered to base 12 ms, depth 2 ms, 0.5 Hz: the first values detuned by about 45 cents). Flanger: base 2 ms, depth 1.5 ms, rate 0.25 Hz, feedback 0.5.
- **Master chain:** low shelf 200 Hz, peaking 1 kHz (Q 0.7), high shelf 5 kHz (standard biquad cookbook forms, gains `sound.eq_*_db`), then a compressor (threshold −12 dBFS, ratio 3:1, attack 10 ms, release 100 ms, stereo-linked peak detector), then a look-ahead limiter (1.5 ms look-ahead, 50 ms release) whose output never exceeds `sound.limiter_ceiling_db` (default −0.3 dBFS). These fixed dynamics constants are engine tuning, not user settings.
- **Denormals:** every recursive state (filter, reverb, chorus feedback, biquads, envelope followers) is flushed to 0 below 1e-20 in magnitude.
- **Sound map resolution** (§4.3): request `(msb, lsb, program, drum)`; a request is a drum request when `drum` or `msb ∈ sound.drum_bank_msbs`. Entries match `msb` and optionally `lsb` and `program`. Order: (1) entry with equal msb, lsb and program whose target exists; (2) entry with equal msb and program and no lsb whose target exists; (3) General MIDI: a drum request finds bank `128 · 128` program `program`, else program 0 of that bank; otherwise bank 0 program `program`; (4) the first sound of the first source. Transpose, volume offset and velocity zones come from the most specific matching entry, including a msb-only entry (`program: None`), whatever level found the sound. The result says which level was used.
- **Velocity zones:** `{ lo, hi, action: Play | Remap { lo, hi } | Drop }`; the first zone containing the velocity decides; `Remap` maps `lo..=hi` linearly onto the new range, rounding; no zone → unchanged. Default map: one entry `msb 8` with zones `[{1, 100, Remap 1..127}, {101, 127, Drop}]`.

## Review Focus

1. **An SFZ whose `#include`s loop or nest deeply, or whose `#define`s expand without end**: the parser stops with a warning and keeps what it read: test `include_cycles_and_depth_stop` (Task 4).
2. **A sample file that is missing, truncated, of an unsupported codec or of zero frames**: its regions are dropped with one warning per file, the rest of the instrument loads: tests `missing_and_bad_samples_are_reported_once` (Task 5), `decode_rejects_truncated_and_empty` (Task 3).
3. **Effects fed silence for a long time, or NaN/huge values**: output stays finite, decays to exact 0, and the CPU cost does not jump (no denormals): tests `reverb_tail_reaches_zero`, `effects_survive_non_finite_input` (Tasks 6–7).
4. **A sound map naming a source or preset that is not loaded**: resolution falls to the next level and says so; a corrupt `soundmap.json` loads the default with a warning and is kept aside: tests `missing_target_falls_through`, `corrupt_sound_map_is_quarantined` (Tasks 8–9).
5. **Key switches and release triggers across an instrument swap or a pedal**: no stuck notes and no release sample without a matching note-on: test `release_trigger_needs_a_note_on` (Task 2).

---

### Task 1: Instrument model for both formats

**Files:** Modify `crates/fk-synth/src/instrument.rs`, `src/voice.rs`, `src/sf2/load.rs`, `src/synth.rs` (exclusive class → groups); tests `tests/it/instrument.rs`, `tests/it/sf2_load.rs`, `tests/it/voice.rs`.

**Interfaces — Produces:** `Region` gains `group: u32`, `off_by: u32` (replacing `exclusive_class`), `trigger: Trigger`, `rt_decay_db: f32`, `seq: (u32, u32)` (length, position; default (1, 1)), `rand: (f32, f32)` (default (0.0, 1.0)), `sw_last: Option<u8>`; `pub enum Trigger { Attack, Release }`; `VelocityGain::Curve(Box<[f32; 128]>)`; `LoopMode::OneShot`; `Instrument` gains `keyswitch: Option<KeySwitch>` with `pub struct KeySwitch { pub lo: u8, pub hi: u8, pub default: Option<u8> }`; `Voice::start` returns the voice's previous `Option<Arc<Instrument>>`.
- [ ] **Step 1:** tests — `region_new_has_neutral_sfz_fields` (group 0, off_by 0, Attack, rt_decay 0, seq (1,1), rand (0,1), sw_last None); `sf2_exclusive_class_maps_to_group_and_off_by` (generator 57 = 3 → group 3, off_by 3); `velocity_curve_table_sets_gain` (a curve with table[64] = 0.25 → level ratio 0.25 against table[127] = 1); `one_shot_ignores_release` (after `release`, the voice plays to the sample end); `non_finite_region_values_are_sanitised` (pan, sends, gain, tune, keytrack NaN/inf → the voice renders finite output and ends at the sample end); `start_returns_the_previous_instrument`; `filter_state_flushes_denormals` (deferred 3a minor: after a loud input then 10 s of zeros through a resonant `LowPass`, its state is exactly 0); `loop_wrap_interpolates_from_the_loop_end` (deferred 3a minor: just after a wrap, the Hermite `x0` is `loop_end − 1`; a loop over one period of a sine is as smooth as the middle of the sample).
- [ ] **Steps 2–5**; commit `feat(synth): instrument model for SFZ concepts`.

### Task 2: Synth behaviours for groups, triggers, round robin, random and key switches

**Files:** Modify `crates/fk-synth/src/synth.rs`; test `tests/it/synth.rs` (or a new `tests/it/sfz_behaviour.rs`).

**Interfaces — Consumes:** Task 1. **Produces:** behaviour only; `Synth` keeps per channel the note-on velocity and start frame per key (`[u8; 128]`, `[u64; 128]`), the round-robin counter and the last switch key, all allocated in `Synth::new`.
- [ ] **Step 1:** tests — `off_by_fades_the_other_group` (group 1 off_by 2 playing; a group-2 note fades it; a group-1 note does not); `release_region_plays_on_note_off` (release region at the note-on velocity; none before note-off); `rt_decay_lowers_late_release_samples` (rt_decay 6 dB/s, key held 1 s → release peak −6 dB ± 0.3 against an immediate release); `release_trigger_needs_a_note_on` (a note-off with no note-on, a note-off after an instrument swap to one without release regions, and a damper-held note: no stray release voice, no stuck voice); `round_robin_cycles_positions` (seq_length 3: positions 1, 2, 3, 1 in turn); `random_ranges_split_note_ons` (two regions 0–0.5 and 0.5–1: over 1000 note-ons each plays 400–600 times, and exactly one per note-on); `keyswitch_selects_regions` (switch keys 24–26, default 24; regions sw_last 24 and 25; pressing 25 switches; the switch key itself is silent; `set_instrument` resets to the default); `one_shot_survives_note_off_and_damper`; `sfz_behaviours_do_not_allocate` (`assert_no_alloc` over a mix of all of these).
- [ ] **Steps 2–5**; commit `feat(synth): groups, release triggers, round robin and key switches`.

### Task 3: Sample decoding and SF3

**Files:** Create `crates/fk-synth/src/decode.rs`, `crates/fk-synth/tests/fixtures/{README.md,sine-440-mono.flac,sine-440-mono.ogg,sine-440-stereo.ogg}`, `tests/it/decode.rs`; modify `crates/fk-synth/Cargo.toml` (symphonia), `src/testing.rs` (`WavWriter`, `Sf2Writer::compressed_sample`), `src/sf2/load.rs` (SF3); `Cargo.toml` workspace dependency.

**Interfaces — Produces:** `pub fn decode_audio(bytes: &[u8], ext: &str) -> Result<Decoded, DecodeError>`; `pub struct Decoded { pub rate: u32, pub channels: u8, pub samples: Vec<f32> /* interleaved */, pub loop_points: Option<(u32, u32)> }`; `pub enum DecodeError { Unsupported, Corrupt, Empty }`; `testing::WavWriter::new(rate, channels).bits(16 | 24 | 32).float(bool).samples(&[f32]).loop_points(Option<(u32, u32)>).build() -> Vec<u8>`; `Sf2Writer::compressed_sample(name, ogg_bytes: &[u8], rate, root, loop)`. `LoadWarning::CompressedSample` is now emitted only when decoding fails (rename the doc, keep the variant).
- [ ] **Step 1:** generate the fixtures once (`ffmpeg -f lavfi -i "sine=frequency=440:sample_rate=44100:duration=0.25" -ac 1 -c:a flac …`; Vorbis `-c:a libvorbis -q:a 2`; stereo with `-ac 2`), each under 8 KB; `fixtures/README.md` records the commands and why they are committed (no encoder can be written for the tests). Tests — `wav_16_24_float_decode` (values within 1/32768 of the written ones; rate and channels kept); `wav_smpl_loop_is_read`; `flac_and_vorbis_decode` (440 Hz ± 2 by zero crossings, length 0.25 s ± 5 ms); `more_than_two_channels_keep_two`; `decode_rejects_truncated_and_empty` (truncated FLAC → `Corrupt` or a shorter result, never a panic; zero frames → `Empty`; an unknown extension with unknown bytes → `Unsupported`); `decoder_is_total` (proptest: random bytes and mutated fixtures with each extension); `sf3_sample_is_decoded` (`Sf2Writer::compressed_sample` with the Vorbis fixture → a preset that renders 440 Hz through `Synth`).
- [ ] **Steps 2–5**; `cargo deny check`; commit `feat(synth): decode WAV, FLAC and Ogg Vorbis samples and SF3`.

### Task 4: SFZ text parser

**Files:** Create `crates/fk-synth/src/sfz/{mod.rs,parse.rs}`, `tests/it/sfz_parse.rs`, `fuzz/fuzz_targets/sfz.rs`; modify `crates/fk-model/src/config.rs` (`limits.max_sfz_text_bytes`, default 16 MiB, 64 KiB..=256 MiB), `docs/technical/persistence.md`, `fuzz/Cargo.toml`, `.github/workflows/fuzz.yml`.

**Interfaces — Produces:** `pub fn parse_sfz(root: &str, include: &mut dyn FnMut(&str) -> Option<String>, max_bytes: u64) -> SfzText`; `pub struct SfzText { pub regions: Vec<SfzRegion>, pub control: Vec<(String, String)>, pub warnings: Vec<SfzWarning> }`; `pub struct SfzRegion { pub opcodes: Vec<(String, String)> }` (inheritance applied, later wins); `pub enum SfzWarning { IncludeMissing(String), IncludeTooDeep(String), TooLarge, UnknownHeader(String), BadLine(usize) }`.
- [ ] **Step 1:** tests — `inheritance_global_master_group_region` (a value set at each level; the most specific wins; a new `<group>` resets group values, a new `<master>` resets master and group); `values_with_spaces_and_comments` (`sample=Piano C4 soft.wav pan=-10 // note` → sample `Piano C4 soft.wav`, pan `-10`; `/* */` across lines); `defines_are_substituted` (`#define $KEY 60` then `key=$KEY`; an undefined `$X` stays literal); `includes_are_read_in_place` (an included file's regions in order, relative to the root text); `include_cycles_and_depth_stop` (a self-include and a 20-level chain → `IncludeTooDeep`, the text read so far kept; total text over `max_bytes` → `TooLarge`); `control_opcodes_are_kept` (`default_path`); `parser_is_total` (proptest over random text and mutations of a valid file). Fuzz target `sfz` calls `parse_sfz` with an include source that returns the input again.
- [ ] **Steps 2–5**; commit `feat(synth): SFZ text parser`.

### Task 5: SFZ instruments

**Files:** Create `crates/fk-synth/src/sfz/load.rs`, `tests/it/sfz_load.rs`, `tests/it/sfz_corpus.rs`; modify `src/instrument.rs` (warnings).

**Interfaces — Consumes:** Tasks 1, 3, 4; `sf2::LoadOptions` (moved to `crate::LoadOptions`, gaining `max_sfz_text_bytes: u64`). **Produces:** `pub trait FileSource { fn read(&self, path: &Path) -> std::io::Result<Vec<u8>>; }` with `pub struct DiskFiles;` and (testing) `MemFiles(HashMap<PathBuf, Vec<u8>>)`; `pub fn load_sfz(path: &Path, files: &dyn FileSource, opts: &LoadOptions) -> Result<SoundBank, SfzError>` (one preset, bank 0, program 0, named after the file stem; `SfzError::{Unreadable, NoRegions}`); `LoadWarning` gains `UnknownOpcode { name: String, count: usize }` (one per name), `UnsupportedValue { opcode: String, value: String }`, `MissingSample(String)`, `UndecodableSample(String)`.
- [ ] **Step 1:** tests (WAV samples from `WavWriter` in `MemFiles`) — `opcodes_map_to_the_region` (every opcode of the spec §4.4 list once, with the units above: key with a note name, lokey/hikey, lovel/hivel, pitch_keycenter, pitch_keytrack, transpose + tune, volume, amp_veltrack, pan, ampeg_*, loop_mode each value, loop_start/loop_end (+1), offset, trigger, rt_decay, seq_length/seq_position, lorand/hirand, group/off_by, fil_type lpf_2p, cutoff, resonance, fil_veltrack, sw_lokey/sw_hikey/sw_last/sw_default); `amp_velcurve_points_interpolate` (points 64 → 0.5 only: table[32] = 0.25, table[96] = 0.75, table[0] = 0, table[127] = 1); `sample_loop_sets_default_loop_mode`; `stereo_samples_stay_stereo`; `default_path_and_backslashes`; `samples_are_decoded_once` (two regions on one file share one `Arc<Sample>`); `missing_and_bad_samples_are_reported_once`; `unknown_opcodes_are_counted` (`foo=1` twice → `UnknownOpcode { "foo", 2 }`; `fil_type=hpf_2p` → `UnsupportedValue`, no filter); `region_and_memory_limits_apply`; `sfz_corpus_loads_local_instruments` (ignored; every `.sfz` under `FK_TEST_SFZ`, default `test-data/sfz`; passes with a note when empty).
- [ ] **Steps 2–5**; commit `feat(synth): SFZ instruments`.

### Task 6: Send effects: reverb and chorus

**Files:** Create `crates/fk-synth/src/fx/{mod.rs,reverb.rs,chorus.rs}`, `tests/it/fx.rs`; modify `crates/fk-model/src/config.rs` (`sound.reverb_type: ReverbType { Room, Hall, Stage, Plate }` default `Hall`; `sound.chorus_type: ChorusType { Chorus, Flanger }` default `Chorus`), `docs/technical/persistence.md`.

**Interfaces — Produces:** `pub struct Reverb` with `new(rate: u32) -> Reverb`, `set_type(&mut self, ReverbType)`, `process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32])` (adds the wet signal); `pub struct Chorus` with the same shape and `set_type(ChorusType)`.
- [ ] **Step 1:** tests — `reverb_t60_matches_its_type` (impulse into each type; the time for the output energy envelope to fall 60 dB is T60 ± 25 %); `reverb_is_stereo` (L and R impulse responses differ; correlation < 0.5); `reverb_tail_reaches_zero` (after an impulse and 2·T60 + 1 s of silence the output is exactly 0, and processing silence is no slower than processing noise ± 50 %); `chorus_delay_stays_in_range` (an impulse comes out between base − depth and base + depth ms); `flanger_feedback_is_stable` (10 s of white noise at 0 dBFS: peak output < 4); `set_type_mid_stream_is_click_free_and_allocation_free` (`assert_no_alloc`; no sample jumps by more than 0.5 on a sine).
- [ ] **Steps 2–5**; commit `feat(synth): reverb and chorus send effects`.

### Task 7: Master chain and the effects rack

**Files:** Create `crates/fk-synth/src/fx/{eq.rs,dynamics.rs,rack.rs}`; modify `crates/fk-model/src/config.rs` (`sound.eq_low_db`, `sound.eq_mid_db`, `sound.eq_high_db` default 0, −12..=12; `sound.limiter_ceiling_db` default −0.3, −6.0..=0.0), `docs/technical/persistence.md`; test `tests/it/fx.rs`.

**Interfaces — Consumes:** `Buses` (3a), Task 6. **Produces:** `pub struct EffectSettings { pub reverb: ReverbType, pub chorus: ChorusType, pub eq_db: [f32; 3], pub ceiling_db: f32, pub master_gain: f32 }` with `from_config(&Config)`; `pub struct Effects` with `new(&EffectSettings, rate: u32, max_block: usize) -> Effects`, `set(&mut self, &EffectSettings)` (allocation-free), `process(&mut self, buses: &Buses, frames: usize, out_l: &mut [f32], out_r: &mut [f32])` (out = master chain of (dry + reverb + chorus) × master_gain).
- [ ] **Step 1:** tests — `eq_bands_set_their_gain` (with +6/−6/+6 dB: steady sine gain at 50 Hz, 1 kHz, 12 kHz within 0.5 dB of the setting); `flat_eq_is_transparent` (0 dB: output equals input ± 1e-4); `limiter_never_passes_the_ceiling` (a +12 dBFS sine and full-scale noise: every output sample ≤ 10^(−0.3/20) + 1e-6); `compressor_reduces_loud_passages` (a −3 dBFS sine comes out quieter than a −20 dBFS sine × (−3 − −20) dB, by ≥ 4 dB); `effects_survive_non_finite_input` (a NaN or inf in any bus: output finite, and back to normal within 1 s); `rack_does_not_allocate` (`assert_no_alloc` over process and set).
- [ ] **Steps 2–5**; commit `feat(synth): master EQ, compressor and limiter`.

### Task 8: The sound map

**Files:** Create `crates/fk-model/src/soundmap.rs`, `crates/fk-model/src/default_soundmap.json`, `crates/fk-model/tests/it/soundmap.rs`.

**Interfaces — Produces:** `pub struct SoundMap { pub schema_version: u32, pub entries: Vec<MapEntry> }` (serde; `SoundMap::default_map()` parses the embedded JSON; `SCHEMA_VERSION = 1`); `pub struct MapEntry { pub msb: u8, pub lsb: Option<u8>, pub program: Option<u8>, pub target: Option<Target>, pub transpose: i8, pub volume_offset_db: f32, pub velocity_zones: Vec<VelocityZone> }`; `pub enum Target { Gm { program: u8 }, GmKit { program: u8 }, Bank { source: String, bank: u16, program: u8 }, File { source: String } }`; `pub struct VelocityZone { pub lo: u8, pub hi: u8, pub action: ZoneAction }`, `pub enum ZoneAction { Play, Remap { lo: u8, hi: u8 }, Drop }`, `pub fn apply_zones(zones: &[VelocityZone], vel: u8) -> Option<u8>` (allocation-free); `pub struct SoundRequest { pub msb: u8, pub lsb: u8, pub program: u8, pub drum: bool }`; `pub trait SoundCatalog { fn find(&self, source: Option<&str>, bank: u16, program: u8) -> Option<SoundRef>; fn first(&self) -> Option<SoundRef>; }` with `pub struct SoundRef { pub source: usize, pub preset: usize }`; `SoundMap::resolve(&self, req: &SoundRequest, drum_msbs: &[u8], catalog: &dyn SoundCatalog) -> Resolved` with `pub struct Resolved { pub sound: Option<SoundRef>, pub level: Fallback, pub transpose: i8, pub volume_offset_db: f32, pub velocity_zones: Vec<VelocityZone> }`, `pub enum Fallback { Exact, SameMsbProgram, GeneralMidi, FirstSound, Nothing }`; `SoundMap::validate(&mut self) -> Vec<String>` (drops entries with out-of-range numbers or zones with `lo > hi`).
- [ ] **Step 1:** tests (a `Vec`-backed test catalog) — `exact_entry_wins`; `same_msb_and_program_is_second`; `missing_target_falls_through` (an entry naming an unloaded source → GM level, reported `GeneralMidi`); `gm_program_and_kits` (melodic → bank 0 same program; `drum` and each of msb 120/126/127 → bank 16384 same program, else program 0 of it); `first_sound_last` and `nothing_when_empty`; `adjustments_come_from_the_most_specific_entry` (msb-only entry's zones apply when no closer entry matches; a closer entry replaces them); `zones_remap_drop_and_pass` (default msb 8: 1 → 1, 50 → 63, 100 → 127, 101 → None, msb 0 unchanged); `default_map_parses_and_holds_numbers_only` (round trip; every entry is numbers and zones); `validate_drops_bad_entries`; `apply_zones_does_not_allocate`.
- [ ] **Steps 2–5**; commit `feat(model): sound map and request resolution`.

### Task 9: Sound map file

**Files:** Create `crates/fk-store/src/soundmap_io.rs`, `crates/fk-store/tests/it/soundmap_io.rs`; modify `crates/fk-store/src/{lib.rs,paths.rs}` (`AppPaths::sound_map_file()` → `<data>/soundmap.json`), `docs/technical/persistence.md`.

**Interfaces — Consumes:** Task 8; `write_atomic`, the config quarantine helper. **Produces:** `pub fn load_sound_map(path: &Path) -> LoadedSoundMap` with `pub struct LoadedSoundMap { pub map: SoundMap, pub warnings: Vec<String>, pub quarantined: Option<PathBuf> }`; `pub fn save_sound_map(path: &Path, map: &SoundMap, backups: usize) -> io::Result<()>`.
- [ ] **Step 1:** tests — `missing_file_gives_the_default`; `saved_map_loads_back`; `bad_entries_are_dropped_with_warnings` (one bad entry among good ones: the good ones load); `corrupt_sound_map_is_quarantined` (not JSON → default map, warning, the file renamed aside like a corrupt config); `newer_schema_is_not_overwritten` (schema 2 → loads what it understands, `save` refuses with an error, as the config does).
- [ ] **Steps 2–5**; commit `feat(store): sound map file`.

### Task 10: Documentation

- [ ] `docs/technical/architecture.md` (fk-synth row; Synth section: groups and off-by, release triggers, round robin, random, key switches, one-shot; new sections "Sample decoding", "SFZ loading", "Effects"; fk-model sound map; fk-store sound map file), `docs/technical/testing.md` (fixtures folder and why it is committed, SFZ corpus, `sfz` fuzz target), `docs/technical/persistence.md` (every new field; `soundmap.json`), `test-data/README.md` (`FK_TEST_SFZ`), `CLAUDE.md` (commands: SFZ corpus, `sfz` fuzz target; fuzz list), spec §4.4 (replace the effect product reference with "a comb and all-pass design"; pin the facts above where they differ) and §4.3 (resolution details). Run `docs-sync-checker`. Commit `docs: SFZ, decoding, effects and the sound map`.

## Execution notes

What the code ended up with where it differs from the tasks above (each
recorded as a ruling in the plan's ledger):

- Release-trigger voices play out like one-shots (a looped release sample would never end); CC123–127 forget the keys without release samples. `Synth::sounding_regions` and `Voice::region_index` were added for tests.
- `decode_audio` takes a third argument, `max_bytes`, and `DecodeError` gained `TooLarge`, so a header announcing a huge length cannot exhaust memory. The FLAC fixture is 11 KB.
- The SFZ parser also bounds the bytes inheritance and `$` substitution produce (four times the text limit) and reports at most 64 bad lines; `<control>` opcodes are inherited into every region.
- `FileSource` gained a provided `size()`, so a file that could never fit is skipped unread. `LoadWarning` gained `TooManyRegions { dropped }` and `Text(SfzWarning)`; `sf2::LoadOptions` remains a re-export of `crate::LoadOptions`.
- Effect types glide (line lengths and delays) instead of switching, and a type set before any audio applies at once. The reverb clears its tail below −120 dB. `MasterEq`, `Compressor` and `Limiter` are public units.
- The final review added: a per-key region index (`Instrument::new`, `build_key_index`, field `key_index`) and at most `max_voices` layers per note; SF3 loop points taken as relative; `key=-1` regions, `legato` and controller-triggered regions dropped, `first`/`release_key` mapped; held keys forgotten on an instrument swap and CC120; the limiter dropping non-finite input.
- `serde_json` is a normal dependency of `fk-model` (the embedded default map). A sound map from a newer version keeps its schema number, so `save_sound_map` refuses it. `soundmap.json` is read up to 16 MiB (a format bound, like the configuration's 4 MiB).
- The `sfz` fuzz target parses with a 1 MiB text limit, every include answered with the input itself.
