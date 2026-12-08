# Phase 1 · Plan 3a — Synth Core and SF2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `fk-synth` plays SF2 sounds: one internal instrument model, real-time-safe voices (Hermite interpolation, DAHDSR envelope, low-pass filter, vibrato), MIDI channel groups with the full controller state, voice stealing without clicks, and a total SF2 reader that builds instruments from generators and the default modulators.

**Architecture:** Pure DSP units (`envelope`, `filter`, `lfo`) feed `Voice`; `Synth` owns a fixed voice pool and `groups × 16` `ChannelState`s, takes `MidiMessage`s per group and renders into preallocated stereo buses (dry, reverb send, chorus send). Instruments arrive as `Arc<Instrument>` handoffs and old ones leave through a retire list the engine drains (spec §2.3). `sf2` parses RIFF bytes into raw records (total, fuzzed), `sf2::load` converts them to a `SoundBank`.

**Tech Stack:** Rust 1.98, edition 2024; `fk-midi`, `fk-model`, `thiserror`; dev: `proptest`, `assert_no_alloc`.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§2.3, §3.2 R4, §4.2, §4.4, §8).

Phase 1 plans: 1 foundation (done) · 2 style structure and section transport (done) · 2b chord tables and note transposition (waits for the format guide) · **3a synth core and SF2** (this) · 3b SFZ, sample decoding, effects and the sound map · 4 engine, backends and MIDI input · 5 app, docs and listening session.

## Global Constraints

- English everywhere; no brand or product names (spec §1.2). SoundFont generator names are format terms (allowed).
- `unsafe_code = "forbid"`; `unwrap_used`, `expect_used`, `panic` denied outside tests; `fk-synth` denies `clippy::indexing_slicing`.
- Everything `Synth::render`, `Synth::handle` and `Synth::set_instrument` run is allocation-free and panic-free: tests wrap them in `assert_no_alloc`. Capacities (`max_voices`, block size, groups) are fixed when the synth is built, from `Config` (`sound.max_voices`, `tuning.voice_steal_fade_ms`, `tuning.release_tail_limit_ms`, `sound.sample_storage`, `limits.max_sample_memory_bytes`).
- The SF2 reader is total: any bytes give a `SoundBank` or an `Sf2Error`, never a panic, never an allocation larger than the input implies.
- Branch `feat/phase1-synth-core`; Conventional Commits, scope `synth` (and `docs`, `ci`).

## Format and DSP facts this plan pins

- **Envelope** (`Envelope { delay, attack, hold, decay, sustain, release }`, seconds; `sustain` an amplitude level 0–1): delay is silent; attack rises linearly in amplitude 0→1; hold stays at 1; decay and release fall **linearly in dB at 96 dB per `decay`/`release` seconds** (the SoundFont convention: the time is that of a full 96 dB fall), decay stopping at the sustain level; a voice whose level falls below −96 dB ends. Times of 0 are instantaneous.
- **SF2 units:** timecents `t` → seconds `2^(t/1200)` (−32768 → 0); centibels of attenuation `cb` → gain `10^(−cb/200)`; sustainVolEnv is attenuation in cB (sustain level `10^(−cb/200)`); absolute cents `c` → Hz `8.176 · 2^(c/1200)`; pan in 0.1 % units (−500 left, +500 right); initialFilterQ in cB above DC gain; sends in 0.1 %. A filter cutoff ≥ 13500 absolute cents means no filter.
- **SF2 generators used:** 0 startAddrsOffset, 1 endAddrsOffset, 2 startloopAddrsOffset, 3 endloopAddrsOffset, 4 startAddrsCoarseOffset (×32768), 6 vibLfoToPitch, 8 initialFilterFc, 9 initialFilterQ, 11 modEnvToFilterFc, 12 endAddrsCoarseOffset, 15 chorusEffectsSend, 16 reverbEffectsSend, 17 pan, 23 delayVibLFO, 24 freqVibLFO, 25–30 delay/attack/hold/decay/sustain/releaseModEnv, 33–38 delay/attack/hold/decay/sustain/releaseVolEnv, 41 instrument, 43 keyRange, 44 velRange, 45 startloopAddrsCoarseOffset, 48 initialAttenuation, 50 endloopAddrsCoarseOffset, 51 coarseTune, 52 fineTune, 53 sampleID, 54 sampleModes (0 no loop, 1 continuous, 3 loop until release), 56 scaleTuning, 57 exclusiveClass, 58 overridingRootKey. Instrument-zone values are absolute (global zone first, local zone overrides); preset-zone values add to them (key and velocity ranges intersect). Of the others, the modulation LFO (5, 10, 13, 21, 22), modEnvToPitch (7), the key-number envelope scaling (31, 32, 39, 40), keynum (46) and velocity (47) are reported once each as `IgnoredGenerator`; unknown operators are ignored silently.
- **SF2 default modulators applied:** velocity → attenuation, concave, 960 cB (gain at velocity `v`: `10^(−(960·concave(1 − v/127))/200)` with `concave(x) = −(20/96)·log10((1 − x)²)` clamped to [0,1], that is gain `(v/127)²`; velocity 64 ≈ −12 dB); velocity → filter cutoff, −2400 cents × `(1 − v/128)` when a filter is active; CC1 and channel pressure → vibrato depth +50 cents each at full value; CC7 and CC11 → gain `(cc/127)²` each; CC10 → pan; CC91/CC93 → send level = region send + `cc/127`, clamped to 1; pitch wheel → ± the channel's bend range (RPN 0, default 2 semitones). Preset and instrument modulator lists (`pmod`, `imod`) are ignored and counted.
- **Channel defaults** (GM): volume 100, expression 127, pan 64, bend range 2 semitones, reverb send 40, chorus send 0, all pedals up. CC121 resets bend, modulation, expression, pressure, pedals and the RPN selection (not volume, pan, sends). CC123 releases the channel's notes (the damper still holds them). CC120 fades every voice of the channel out over the steal fade.
- **Pedals (R4):** damper CC64 ≥ 64 holds released notes until it goes up; values 1–63 (half pedal) release held notes with their release time × `(1 + 8 · cc/64)`. Sostenuto CC66 ≥ 64 holds the notes whose keys are down at that moment. Soft CC67 ≥ 64 lowers new notes by 3 dB.
- **Voice stealing:** pool full → steal the oldest released voice, else the quietest (a voice in delay, attack or hold counts at its peak; the note's own other layers last), else the oldest; the stolen voice moves to one of `max_voices` fade slots and fades out linearly over `voice_steal_fade_ms`; with every fade slot busy, the one closest to the end of its fade is reused. Exclusive class: a new note fades out (same fade) the channel's voices with the same non-zero class, except the note's own layers. A released voice (pedal-held time not counted) older than `release_tail_limit_ms` fades out the same way.

## Review Focus

1. **A loop whose points lie outside the sample, or a sample of zero or one frame**: the voice plays silence or ends, never reads out of bounds: tests `bad_loop_points_are_clamped` and `tiny_samples_do_not_panic` (Task 3).
2. **Instrument swapped while its voices sound**: the old instrument is never freed on the audio thread: test `swapped_instrument_is_retired_not_dropped` (Task 5).
3. **Stealing under a full pool in a dense passage** produces no click: test `stealing_does_not_click` (Task 5).
4. **SF2 with lying chunk sizes (a RIFF size past the end reads what is there; a `pdta` sub-chunk size that is not whole records is `BadRecordSize`), a sample header pointing past `smpl`, generator amounts out of range, zone bags out of order**: the loader drops what is bad with a warning: tests `sf2_lying_sizes_are_errors_not_panics`, `sample_past_smpl_is_dropped`, `bags_out_of_order_are_ignored` (Tasks 6–7).
5. **Pedals across a program change or a swap** (sustain held while the instrument changes): held voices still release when the pedal goes up: test `r4_damper_release_after_instrument_swap` (Task 5).

---

### Task 1: Crate, instrument model and sample storage

**Files:** Create `crates/fk-synth/{Cargo.toml,src/lib.rs,src/instrument.rs,tests/it/main.rs,tests/it/instrument.rs}`; modify workspace `Cargo.toml`, `release-please-config.json` (extra-files for `fk-synth`).

**Interfaces — Produces:**
- `pub enum SampleData { F32(Box<[f32]>), I16(Box<[i16]>) }`; `pub struct Sample { pub name: String, pub rate: u32, pub channels: u8 /* 1 or 2, interleaved */, pub data: SampleData }` with `frames(&self) -> usize`, `bytes(&self) -> usize`, `value(&self, frame: usize, channel: usize) -> f32` (0.0 outside), `Sample::from_i16(name, rate, channels, &[i16], SampleStorage) -> Sample`.
- `pub struct Envelope { pub delay: f32, pub attack: f32, pub hold: f32, pub decay: f32, pub sustain: f32, pub release: f32 }` (`Default`: all 0, sustain 1).
- `pub enum LoopMode { NoLoop, Continuous, UntilRelease }`.
- `pub struct FilterParams { pub cutoff_hz: f32, pub resonance_db: f32, pub velocity_cents: f32, pub env_cents: f32, pub env: Envelope }`.
- `pub struct Vibrato { pub delay: f32, pub freq_hz: f32, pub depth_cents: f32 }`.
- `pub enum VelocityGain { Sf2Concave, Track(f32) }` (`Track(t)`: gain `1 − t + t·(v/127)²`).
- `pub struct Region { pub keys: (u8, u8), pub velocities: (u8, u8), pub sample: usize, pub root_key: u8, pub keytrack_cents: f32, pub tune_cents: f32, pub gain_db: f32, pub pan: f32 /* −1..1 */, pub amp_env: Envelope, pub velocity_gain: VelocityGain, pub filter: Option<FilterParams>, pub vibrato: Vibrato, pub loop_mode: LoopMode, pub start: usize, pub end: usize, pub loop_start: usize, pub loop_end: usize, pub exclusive_class: u32, pub reverb_send: f32, pub chorus_send: f32 }` (`Region::new(sample, frames)` with neutral defaults: full key and velocity range, root 60, keytrack 100, no loop, `end = frames`).
- `pub struct Instrument { pub name: String, pub samples: Vec<Arc<Sample>>, pub regions: Vec<Region> }` with `matching(&self, key: u8, vel: u8) -> impl Iterator<Item = (usize, &Region)>` and `sample_bytes(&self) -> usize`.
- `pub struct Preset { pub bank: u16 /* msb·128 + lsb */, pub program: u8, pub name: String, pub instrument: Arc<Instrument> }`; `pub struct SoundBank { pub presets: Vec<Preset>, pub warnings: Vec<LoadWarning> }` with `find(&self, bank: u16, program: u8) -> Option<&Preset>`.

- [ ] **Step 1:** tests `i16_samples_convert_to_f32_or_stay_i16` (−32768 → −1.0, 32767 → 32767/32768, `bytes()` 4 vs 2 per value), `value_outside_is_silence`, `stereo_values_are_interleaved`, `regions_match_key_and_velocity_ranges` (two regions, 0–59 and 60–127; `matching(60, 100)` yields only the second), `find_preset_by_bank_and_program`.
- [ ] **Step 2:** run, expect FAIL. **Step 3:** implement. **Step 4:** PASS + fmt, clippy, suite. **Step 5:** commit `feat(synth): instrument model and sample storage`.

### Task 2: Envelope, low-pass filter and LFO

**Files:** Create `crates/fk-synth/src/{envelope.rs,filter.rs,lfo.rs}`, `tests/it/dsp.rs`.

**Interfaces — Produces:** `pub struct EnvelopeState` with `new(&Envelope, sample_rate: f32) -> Self`, `next(&mut self) -> f32` (one frame), `release(&mut self, time_scale: f32)`, `level(&self) -> f32`, `finished(&self) -> bool`, `stage(&self) -> Stage` (`Delay, Attack, Hold, Decay, Sustain, Release, Done`). `pub struct LowPass` (topology-preserving state-variable filter) with `new() -> Self`, `set(&mut self, cutoff_hz: f32, resonance_db: f32, sample_rate: f32)` (cutoff clamped to 10 Hz..0.45·rate, Q = `max(0.707, 10^(res_db/20))`), `process(&mut self, x: f32) -> f32`, `reset`. `pub struct Lfo` (triangle) with `new(delay_s, freq_hz, sample_rate) -> Self`, `advance(&mut self, frames: usize) -> f32` (value −1..1, 0 during the delay).

- [ ] **Step 1:** tests — `envelope_attack_reaches_full_at_its_frame` (48 kHz, attack 0.01 s: level at frame 479 < 1.0, frame 480 = 1.0 within 1e-6); `envelope_delay_is_silent`; `envelope_decay_falls_96_db_per_decay_time` (decay 1 s, sustain 0: after 0.5 s level ≈ −48 dB ± 0.1 dB); `envelope_stops_at_sustain`; `envelope_release_from_any_stage_ends_below_minus_96_db` (finished after `release` seconds ± 1 frame from level 1); `release_time_scale_lengthens_release`; `zero_times_are_instant`; `lowpass_passes_low_and_cuts_high` (1 kHz cutoff: a 100 Hz sine keeps > 0.95 of its RMS, a 10 kHz sine < 0.05); `lowpass_is_stable_with_extreme_settings` (cutoff 0 and 1e9, resonance 96 dB, NaN input → finite output after reset); `lfo_waits_its_delay_then_oscillates` (period matches `freq` within 1 frame); `dsp_does_not_allocate`.
- [ ] **Steps 2–5** as Task 1; commit `feat(synth): envelope, low-pass filter and LFO`.

### Task 3: Voice

**Files:** Create `crates/fk-synth/src/voice.rs`, `tests/it/voice.rs`, `tests/it/support.rs` (sine and ramp `Instrument` builders).

**Interfaces — Produces:** `pub(crate) struct Voice` (public for tests through `#[doc(hidden)] pub mod testing` re-export) with `start(&mut self, instrument: &Arc<Instrument>, region: usize, key: u8, vel: u8, params: StartParams)`, `render(&mut self, out_l: &mut [f32], out_r: &mut [f32], rev: (&mut [f32], &mut [f32]), cho: (&mut [f32], &mut [f32]), mods: &VoiceMods)`, `release(&mut self, time_scale: f32)`, `fade_out(&mut self, frames: usize)`, `is_active()`, `level()`. `pub(crate) struct VoiceMods { pub gain: f32, pub pan: f32, pub pitch_cents: f32, pub vibrato_extra_cents: f32, pub reverb: f32, pub chorus: f32 }` (per channel, per block). Pitch: increment = `sample.rate / out_rate · 2^((key − root)·keytrack/100 + tune + mods.pitch_cents + vibrato)/1200`; interpolation 4-point Hermite; constant-power pan of `region.pan + mods.pan` clamped to [−1, 1]; stereo samples play their two channels to left and right.

- [ ] **Step 1:** tests — `key_above_root_plays_higher` (440 Hz sine at root 69, key 81 at 48 kHz: 880 Hz ± 1 Hz by zero crossings over 1 s); `sample_rate_ratio_is_folded_in` (sample at 24 kHz, same key: same pitch); `no_loop_voice_ends_at_sample_end`; `continuous_loop_is_seamless` (ramp sample looping a whole sine period: no sample-to-sample jump larger than the sine's own maximum step × 1.1 across the loop point over 10 loops); `until_release_loop_plays_tail_after_release`; `bad_loop_points_are_clamped` (loop_end past the end, loop_start ≥ loop_end → treated as no loop); `tiny_samples_do_not_panic` (0, 1 and 2 frames, any key, loops); `pan_is_constant_power` (pan −1: right 0; pan 0: both 0.7071 ± 1e-3 of mono); `velocity_gain_sf2_concave` (velocity 127 → 0 dB, 64 → between −6 and −4 dB); `voice_does_not_allocate`.
- [ ] **Steps 2–5**; commit `feat(synth): sample-playing voice`.

### Task 4: Channel state and controllers

**Files:** Create `crates/fk-synth/src/channel.rs`, `tests/it/channel.rs`.

**Interfaces — Produces:** `pub struct ChannelState` (public read accessors: `bank() -> u16`, `program() -> u8`, `volume()`, `expression()`, `pan()`, `bend_cents() -> f32`, `bend_range_cents()`, `modulation()`, `pressure()`, `damper() -> u8`, `sostenuto() -> bool`, `soft() -> bool`, `reverb()`, `chorus()`, `fine_tune_cents()`, `coarse_tune()`) with `Default` = GM defaults, `apply(&mut self, msg: &MidiMessage) -> ChannelChange` where `pub enum ChannelChange { None, Program, NotesOff, SoundOff, Damper, Sostenuto }`, and `mods(&self) -> VoiceMods` (gain `(vol/127)²·(expr/127)²`, pan `(cc10 − 64)/64`, pitch = bend + fine + coarse·100, vibrato extra = `(cc1 + pressure)/127 · 50` cents, sends `cc/127`).

- [ ] **Step 1:** tests — `gm_defaults`; `bank_select_then_program` (CC0 = 8, CC32 = 3, program 25 → `bank() == 8·128 + 3`, change `Program`); `rpn0_sets_bend_range` (CC101 0, CC100 0, CC6 12, CC38 50 → 1250 cents; a bend of +8191 → +1250 ± 0.2); `rpn_null_ignores_data_entry` (CC101/100 = 127 then CC6 → unchanged); `rpn1_fine_and_rpn2_coarse_tuning`; `cc121_resets_the_right_controllers`; `cc123_is_notes_off_and_cc120_sound_off`; `pedal_changes_are_reported`; `mods_follow_controllers`.
- [ ] **Steps 2–5**; commit `feat(synth): MIDI channel state and controllers`.

### Task 5: Synth — voice pool, notes, pedals, stealing, render

**Files:** Create `crates/fk-synth/src/synth.rs`, `tests/it/synth.rs`.

**Interfaces — Produces:**
- `pub struct SynthSettings { pub sample_rate: u32, pub max_voices: usize, pub groups: usize, pub max_block: usize, pub steal_fade_ms: f32, pub release_tail_limit_ms: u32 }`.
- `pub struct Buses { pub dry: [Vec<f32>; 2], pub reverb: [Vec<f32>; 2], pub chorus: [Vec<f32>; 2] }` with `Buses::new(max_block)` and `clear(&mut self, frames)`.
- `pub struct Synth` with `new(&SynthSettings) -> Synth`; `set_instrument(&mut self, group: usize, channel: u8, Option<Arc<Instrument>>) -> Option<Arc<Instrument>>` (the previous one, for the caller's garbage queue); `handle(&mut self, group: usize, msg: &MidiMessage) -> Option<SynthEvent>` with `pub enum SynthEvent { ProgramChange { group: usize, channel: u8, bank: u16, program: u8 } }`; `channel(&self, group, channel) -> Option<&ChannelState>`; `set_group_gain(&mut self, group, gain: f32)`; `render(&mut self, buses: &mut Buses, start: usize, frames: usize)` (adds into `buses[start..start+frames]`, `frames ≤ max_block`); `active_voices(&self) -> usize`; `drain_retired(&mut self) -> std::vec::Drain<'_, Arc<Instrument>>` (instruments whose last voice ended after they were swapped out; capacity reserved at build, so pushing never allocates).
- [ ] **Step 1:** tests (support: sine instrument; a render helper that returns the dry bus) — `note_on_sounds_and_note_off_releases` (silence before; RMS > 0 after on; ends after release time); `layered_regions_all_play` (two overlapping regions → 2 active voices); `velocity_outside_regions_is_silent`; `r4_damper_holds_released_notes`; `r4_half_damper_lengthens_release`; `r4_sostenuto_holds_only_keys_down_at_press`; `r4_soft_pedal_lowers_new_notes_3_db`; `r4_damper_release_after_instrument_swap`; `exclusive_class_chokes_same_class`; `stealing_prefers_released_then_quietest_then_oldest` (pool of 4); `stealing_does_not_click` (pool of 8, 64 overlapping notes of a full-scale sine with instant attack: the largest frame-to-frame step in the output never exceeds 2× the largest step of one undisturbed voice); `release_tail_limit_ends_long_tails`; `all_sound_off_fades_the_channel`; `group_gain_scales_output`; `sends_follow_cc91_cc93`; `swapped_instrument_is_retired_not_dropped` (swap while a note sounds: the returned Arc plus the retired one are the only owners; after release `drain_retired` yields it); `program_change_is_reported`; `render_handle_and_swap_do_not_allocate` (a busy sequence inside `assert_no_alloc`).
- [ ] **Steps 2–5**; commit `feat(synth): voice pool, pedals, stealing and render`.

### Task 6: SF2 reader (raw records) and test writer

**Files:** Create `crates/fk-synth/src/sf2/{mod.rs,riff.rs}`, `crates/fk-synth/src/testing.rs` (feature `testing`: `Sf2Writer`), `tests/it/sf2_read.rs`, `fuzz/fuzz_targets/sf2.rs`; modify `fuzz/Cargo.toml`, `.github/workflows/fuzz.yml`.

**Interfaces — Produces:** `pub fn read_sf2(bytes: &[u8]) -> Result<Sf2File<'_>, Sf2Error>` with `pub struct Sf2File<'a> { pub name: String, pub samples_raw: &'a [u8] /* smpl, 16-bit LE */, pub presets: Vec<PresetHeader>, pub preset_bags: Vec<Bag>, pub preset_gens: Vec<Gen>, pub instruments: Vec<InstHeader>, pub inst_bags: Vec<Bag>, pub inst_gens: Vec<Gen>, pub sample_headers: Vec<SampleHeader>, pub ignored_modulators: usize }`; record structs as in SoundFont 2.04 (`PresetHeader { name, program, bank, bag_index }`, `Bag { gen_index, mod_index }`, `Gen { oper: u16, amount: [u8; 2] }` with `as_i16()`, `as_range() -> (u8, u8)`, `as_u16()`, `InstHeader { name, bag_index }`, `SampleHeader { name, start, end, loop_start, loop_end, rate, original_key, correction: i8, link, kind }`). `pub enum Sf2Error { NotRiff, NotSoundFont, MissingChunk(&'static str), BadRecordSize(&'static str) }`. `Sf2Writer::new().sample(name, &[i16], rate, root, loop: Option<(u32,u32)>).instrument(name, zones: &[&[(u16, [u8;2])]]).preset(name, bank, program, zones).build() -> Vec<u8>` (writes terminal records).
- [ ] **Step 1:** tests — `writer_output_reads_back` (every record field round-trips; terminal `EOP`/`EOI`/`EOS` records are dropped from the lists); `sf2_lying_sizes_are_errors_not_panics` (a RIFF size past the end reads what is there; a `pdta` sub-chunk size not a multiple of its record size → `BadRecordSize`); `missing_pdta_is_an_error`; `reader_is_total` (proptest over random bytes and mutations of a written file); fuzz target `sf2` calling `read_sf2` and `load_sf2`.
- [ ] **Steps 2–5**; commit `feat(synth): SoundFont reader and test writer`.

### Task 7: SF2 → instruments

**Files:** Create `crates/fk-synth/src/sf2/load.rs`, `tests/it/sf2_load.rs`, `tests/it/sf2_corpus.rs`.

**Interfaces — Produces:** `pub struct LoadOptions { pub storage: SampleStorage, pub max_sample_bytes: u64 }` (`from_config(&Config)`); `pub fn load_sf2(bytes: &[u8], opts: &LoadOptions) -> Result<SoundBank, Sf2Error>`; `pub enum LoadWarning { IgnoredGenerator(u16) /* once per operator */, IgnoredModulators(usize), SamplePastData(String), CompressedSample(String) /* SF3, decoded in Plan 3b */, MemoryLimit { dropped_regions: usize }, BadZone { preset: String } }`.
- [ ] **Step 1:** tests (all built with `Sf2Writer`) — `generators_map_to_the_region` (keyRange, velRange, overridingRootKey, coarse/fine tune, initialAttenuation 60 cB → −6 dB, pan 250 → 0.5, the volume envelope in timecents → seconds, sustainVolEnv 200 cB → 0.1, sampleModes 1/3, address offsets incl. coarse, exclusiveClass, sends 500 → 0.5, vibrato LFO, filter Fc 6000 cents → 8.176·2^5 Hz and Q, modEnvToFilterFc with the mod envelope); `filter_at_13500_cents_is_none`; `instrument_global_zone_is_the_default`; `preset_generators_add_and_ranges_intersect`; `preset_global_zone_applies`; `sample_past_smpl_is_dropped`; `bags_out_of_order_are_ignored`; `memory_limit_drops_and_reports`; `i16_storage_halves_memory`; `sf3_compressed_samples_are_reported`; `sf2_corpus_loads_system_soundfonts` (ignored; every `.sf2` under `FK_TEST_SF2`, default `/usr/share/sounds/sf2`: loads, ≥ 128 presets for a GM file, a note of program 0 renders non-silent audio through `Synth`).
- [ ] **Steps 2–5**; commit `feat(synth): SoundFont presets into instruments`.

### Task 8: Documentation

- [ ] `docs/technical/architecture.md` (fk-synth row and a "Synth" section: voices, channels, pedals, stealing, retire list, SF2 mapping), `docs/technical/testing.md` (synth tests, the SF2 corpus test), `CLAUDE.md` (commands: SF2 corpus and fuzz target; rule 6 `fk-synth` already listed), spec §4.4 if a pinned fact above differs from it. Run `docs-sync-checker`. Commit `docs: synth core and SoundFont loading`.

## Execution notes

What the code ended up with where it differs from the tasks above (each
recorded as a ruling in the plan's ledger):

- The DSP units live in `src/dsp/{envelope,filter,lfo}.rs`; `EnvelopeState::tick` (not `next`).
- `pub mod voice` is public; `Voice::render` takes a `BusSlices` (dry, reverb and chorus stereo slices); `fade_out` takes `u32`; `Voice::steal_level` scores voices for stealing.
- `ChannelChange` has `ResetControllers` (CC121 releases pedal-held notes); `ChannelState` has `bank_msb()`; CC6 alone resets the data LSB.
- `Synth` gained `SynthSettings::from_config` and `sounding()`; the Task 5 commit is `feat(synth): voice pool, pedals and click-free stealing`.
- `Sf2Writer` gained `name()`; `preset` takes `program: u16`. `Sf2Error::TooLarge` was dropped (nothing returned it).
- `LoadOptions` gained `max_regions` (from `limits.max_sfz_regions`) and `LoadWarning` gained `RegionLimit { dropped_presets }`, after the final review showed a small file whose zones multiply could exhaust memory.
- The final review also fixed: new notes being stolen first, exclusive classes choking a note's own layers, pedal-held time counting toward the tail limit, the velocity curve (it lacked the square), fade slots running out, a one-frame loop at the step cap spinning, and duplicate entries in the retire list.
