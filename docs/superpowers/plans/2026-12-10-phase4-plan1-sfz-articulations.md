# SFZ Articulations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Well-made SFZ libraries play as their authors meant: first and
legato triggers, controller-gated regions, crossfades, release samples
that wait for the damper, polyphony limits, note-off modes, and key and
velocity tracking of gain and pitch.

**Architecture:** The loader (`fk-synth/src/sfz/load.rs`) maps new
opcodes into new `Region` fields (`fk-synth/src/instrument.rs`). The
synth (`synth.rs`) checks them when a note starts or a release region
fires. The voice (`voice.rs`) folds the gain and pitch terms into its
start values. Everything on the render stays allocation-free: the new
region data is read, never built, on the audio thread.

**Tech Stack:** Rust, `fk-synth` only (plus docs).

**Spec:** `docs/superpowers/specs/2026-12-10-phase4-better-sound-design.md` §4.1

## Global Constraints

- Real-time safety (CLAUDE.md rule 5): `Synth::handle` and `render` never
  allocate, lock or panic; the tests wrap them in `assert_no_alloc`
  where the existing tests do.
- `fk-synth` denies `clippy::indexing_slicing`: use `get`.
- Never crash on bad data: every value is clamped to the spec's range;
  an unusable value is one `UnsupportedValue` warning, as today.
- No product names anywhere.

## Review Focus

1. A piano library whose release samples are gated by `loccN`/`hiccN` on
   CC64 (pedal-down vs pedal-up releases): the right set plays when the
   damper is up or down at the time the release fires.
2. A key released under the damper, then the damper lifted while other
   keys are still down: only the released keys start their release
   regions; keys still held do not.
3. Re-striking a key under the damper several times, then lifting: no
   release region at all for the earlier strikes (one per key at most,
   for the last strike only if its key is up).
4. `polyphony=1` on a monophonic legato instrument with `trigger=legato`
   regions: playing overlapping notes leaves one voice sounding.
5. A region with `xfin_lovel` above `xfin_hivel` (reversed range): no
   division by zero or NaN; treated as a step at `hivel`.

---

### Task 1: Region fields and the loader

**Files:**
- Modify: `crates/fk-synth/src/instrument.rs` (`Trigger`, `Region`, new
  `Crossfade`, `OffMode`)
- Modify: `crates/fk-synth/src/sfz/load.rs` (`region`, `opcode`)
- Modify: `crates/fk-synth/src/lib.rs` (re-exports)
- Test: `crates/fk-synth/tests/it/sfz_load.rs`

**Interfaces:**
- Produces:
  - `Trigger::{Attack, Release, First, Legato}`
  - `pub enum OffMode { #[default] Fast, Normal }`
  - `pub struct Crossfade { pub key_in: (u8,u8), pub key_out: (u8,u8), pub vel_in: (u8,u8), pub vel_out: (u8,u8), pub key_power: bool, pub vel_power: bool }`
    - `Default`: `key_in (0,0)`, `key_out (127,127)`, `vel_in (0,0)`,
      `vel_out (127,127)`, both curves power.
    - `pub fn gain(&self, key: u8, vel: u8) -> f32`
  - New `Region` fields, with their `Region::new` defaults:
    - `cc_ranges: Vec<(u8, u8, u8)>` (controller, lo, hi): empty
    - `xf: Crossfade`
    - `amp_keytrack_db: f32` (0)
    - `amp_keycenter: u8` (60)
    - `pitch_veltrack_cents: f32` (0)
    - `polyphony: Option<u32>`
    - `note_polyphony: Option<u32>`
    - `off_mode: OffMode`
    - `off_time: Option<f32>`

- [ ] **Step 1: Write the failing tests.**
  - `articulation_opcodes_map_to_the_region`: one region with
    `trigger=legato locc64=64 hicc64=127 lohdcc1=0 xfin_lovel=20
    xfin_hivel=60 xf_velcurve=gain xfout_lokey=c5 xfout_hikey=c6
    amp_keytrack=-1.5 amp_keycenter=c4 pitch_veltrack=1200 polyphony=1
    note_polyphony=2 off_mode=normal off_time=0.3`. Assert:
    - `trigger == Trigger::Legato`
    - `cc_ranges == vec![(64, 64, 127)]` (`lohdcc1` is an unknown opcode)
    - `xf.vel_in == (20, 60)`, `!xf.vel_power`, `xf.key_out == (72, 84)`
    - `amp_keytrack_db == -1.5`, `amp_keycenter == 60`
    - `pitch_veltrack_cents == 1200.0`
    - `polyphony == Some(1)`, `note_polyphony == Some(2)`
    - `off_mode == OffMode::Normal`, `off_time == Some(0.3)`
  - `first_trigger_and_cc_bounds`:
    - `trigger=first` maps to `Trigger::First`.
    - `locc300=1` and `hicc64=200` are each one `UnsupportedValue`
      (controller and value must be 0–127) and add no range.
    - A lone `hicc64=63` gives `(64, 0, 63)`.
  - `crossfade_gain_curves` (in `instrument.rs` tests, or
    `tests/it/instrument.rs`):
    - `Crossfade::default().gain(k, v) == 1.0` for every k and v.
    - `vel_in (20,60)` with power: 0 at 20, `sqrt(0.5)` at 40, 1 at 60.
    - `key_out (72,84)` with gain: 1 at 72, 0.5 at 78, 0 at 84.
    - Reversed `vel_in (60,20)`: 0 below 20 and 1 at or above 20 (a
      step at `hi`, no NaN).
  - Update `keyless_and_unsupported_trigger_regions_are_dropped`:
    - `trigger=legato` loads (`Trigger::Legato`).
    - `trigger=first` is `Trigger::First`.
    - `on_locc64` is still dropped with its warning.
- [ ] **Step 2:** Run `cargo test -p fk-synth --test it sfz_load
  instrument`. Expected: FAIL (fields and variants do not exist).
- [ ] **Step 3:** Implement.
  - Opcode ranges:
    - `loccN`/`hiccN`: N 0–127, value 0–127.
    - `xf*_lo*`/`xf*_hi*`: notes or bytes.
    - `xf_keycurve`/`xf_velcurve`: `power` or `gain`.
    - `amp_keytrack`: ±96.
    - `amp_keycenter`: a note.
    - `pitch_veltrack`: ±9600.
    - `polyphony`/`note_polyphony`: 1–256.
    - `off_mode`: `fast` or `normal`.
    - `off_time`: 0–100.
  - `loccN` and `hiccN` for the same N merge into one entry. The defaults
    are lo 0 and hi 127.
  - Remove the legato drop in `region()`.
  - `Crossfade::gain` is the product of the four ramps:
    - `xfin`: 1 at or above hi, else 0 at or below lo, else `t = (v-lo)/(hi-lo)`.
    - `xfout`: 1 at or below lo, else 0 at or above hi, else `t = (hi-v)/(hi-lo)`.
    - The power curve gives `sqrt(t)`; the gain curve gives `t`.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5:** Commit `feat(synth): load SFZ articulation opcodes`.

### Task 2: First, legato and controller conditions at note-on

**Files:**
- Modify: `crates/fk-synth/src/channel.rs` (`ChannelState`:
  `cc: [u8; 128]`, `pub fn controller(&self, n: u8) -> u8`)
- Modify: `crates/fk-synth/src/synth.rs` (`note_on`, `release_trigger`)
- Test: `crates/fk-synth/tests/it/synth.rs`, `crates/fk-synth/tests/it/channel.rs`

**Interfaces:**
- Consumes: Task 1 (`Trigger::First`, `Trigger::Legato`, `Region::cc_ranges`).
- Produces: `ChannelState::controller(n)`, which returns the last value
  of CC n.
  - Defaults: 7 → 100, 10 → 64, 11 → 127, all others 0.
  - CC 121 resets 1, 11 (127), 64, 66 and 67, as the existing fields do.

- [ ] **Step 1: Write the failing tests.**
  - `channel.rs` `controller_values_are_kept`:
    - `controller(64)` is 0, then 100 after CC64=100.
    - `controller(7)` is 100 by default.
    - After CC 121, `controller(64)` is 0.
  - `synth.rs` `first_plays_only_without_other_keys`:
    - Layered instrument: region 0 `First`, region 1 `Legato`.
    - Note-on 60: regions playing `[0]`.
    - Note-on 62 while 60 is down: region 1 starts and region 0 does not.
  - `legato_needs_another_key_down`:
    - After note-off 60 and note-off 62, a new note-on 64 plays `First`
      again.
  - `cc_ranges_gate_regions_at_note_on`:
    - Region 0 has `cc_ranges = [(64,0,63)]`; region 1 has `[(64,64,127)]`.
    - With CC64=0, a note plays region 0. With CC64=127, it plays
      region 1.
  - `cc_ranges_gate_release_regions_when_they_fire`:
    - Release regions with pedal ranges 0–63 and 64–127.
    - Releasing a key with the damper up plays the 0–63 one.
- [ ] **Step 2:** Run `cargo test -p fk-synth --test it synth::
  channel::`. Expected: the new tests FAIL.
- [ ] **Step 3:** Implement.
  - In `note_on`, count the keys down other than this one (from
    `keys.vel`, before this key's velocity is stored). A key whose
    velocity is non-zero counts as down.
  - `First` needs 0 keys down; `Legato` needs at least 1.
  - Both act like `Attack` otherwise (round robin, random, switch).
  - `cc_ranges` are checked against `ChannelState::controller` in both
    `note_on` and `release_trigger`.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5:** Commit `feat(synth): first, legato and controller-gated SFZ regions`.

### Task 3: Crossfades, amp key tracking and pitch velocity tracking

**Files:**
- Modify: `crates/fk-synth/src/voice.rs` (`Voice::start`)
- Test: `crates/fk-synth/tests/it/synth.rs`

**Interfaces:** Consumes Task 1's `xf`, `amp_keytrack_db`,
`amp_keycenter` and `pitch_veltrack_cents`.

- [ ] **Step 1: Write the failing tests.**
  - `crossfade_scales_the_voice`:
    - `xf.vel_in = (0, 127)` with the gain curve.
    - The peak at velocity 127 over the peak at velocity 64 is within 2 %
      of `127/64`, after dividing out the region's `VelocityGain::Track(0.0)`.
  - `amp_keytrack_changes_gain_per_key`:
    - `amp_keytrack_db = -6.0`, `amp_keycenter = 60`.
    - Key 61 is 6 dB below key 60, within ±0.3 dB, measured by RMS.
  - `pitch_veltrack_raises_pitch_with_velocity`:
    - `pitch_veltrack_cents = 1200.0`, `VelocityGain::Track(0.0)`.
    - Velocity 127 gives about twice the rising crossings of velocity 1.
    - Velocity 1 has an offset of 1200/127 cents, about 9.4 cents; check
      the crossings ratio is within 2 % of 2·2^(-9.45/1200).
- [ ] **Step 2:** Run `cargo test -p fk-synth --test it synth::`.
  Expected: FAIL.
- [ ] **Step 3:** Implement in `Voice::start`:
  - gain ×= `xf.gain(key, vel)`
  - gain_db += `(key − keycenter) · amp_keytrack_db`
  - `base_cents` += `pitch_veltrack_cents · vel / 127`
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5:** Commit `feat(synth): SFZ crossfades and key/velocity tracking`.

### Task 4: Release regions wait for the damper

**Files:**
- Modify: `crates/fk-synth/src/synth.rs` (`Keys`, `note_off`,
  `release_trigger`, `release_held`, `note_on`)
- Test: `crates/fk-synth/tests/it/synth.rs`

**Interfaces:** Internal.
- `Keys` gains `pending: [u8; 128]`: the velocity of a key released
  under the damper whose release regions wait.
- `since` keeps the strike frame; the release moment is stored in a new
  `up_at: [u64; 128]`, so `rt_decay` counts from the key's release.

- [ ] **Step 1: Write the failing tests.**
  - `release_regions_wait_for_the_damper`:
    - CC64=127, note-on 60, note-off 60: no release region yet.
    - CC64=0: the release region starts.
  - `held_keys_start_no_release_when_the_damper_lifts`:
    - CC64=127, note-on 60 and 62, note-off 60 only, then CC64=0.
    - Only key 60's release region plays.
  - `restruck_key_drops_the_earlier_release` (Review Focus 3):
    - CC64=127, note-on 60, note-off 60, note-on 60 again.
    - CC64=0 while 60 is still down: no release region.
    - Then note-off 60: one release region.
  - `rt_decay_counts_from_the_key_release`:
    - `rt_decay_db = 6`. Hold the key 10 ms, release it under the damper,
      and lift the damper after one second.
    - The level is within 0.3 dB of an immediate release with a 10 ms
      hold. The decay is not measured to the pedal lift.
  - Keep `release_region_plays_on_note_off` and
    `rt_decay_lowers_late_release_samples` green.
- [ ] **Step 2:** Run `cargo test -p fk-synth --test it synth::`.
  Expected: the new tests FAIL.
- [ ] **Step 3:** Implement.
  - `note_off` with the damper at or above `DAMPER_HOLD` moves the key's
    velocity to `pending`, sets `up_at`, and clears `vel`. Release regions
    do not start.
  - `release_held` with the damper now below the hold starts the pending
    release regions of every key, then clears `pending`. This also covers
    a CC 121 reset or a notes-off.
  - `note_on` clears `pending` for its key.
  - All-notes-off (`key: None`) starts no release regions, as today.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5:** Commit `feat(synth): release samples wait for the damper`.

### Task 5: Polyphony limits and note-off modes

**Files:**
- Modify: `crates/fk-synth/src/synth.rs` (`start_region`)
- Modify: `crates/fk-synth/src/voice.rs` (`pub(crate) fn choke(&mut self, fade: u32)`)
- Test: `crates/fk-synth/tests/it/synth.rs`

**Interfaces:** Consumes Task 1's `polyphony`, `note_polyphony`,
`off_mode` and `off_time`.

- [ ] **Step 1: Write the failing tests.**
  - `polyphony_limits_a_group`:
    - `group = 1`, `polyphony = Some(1)`.
    - Note-ons 60, 62, 64 held. After 200 frames, the sounding keys are
      `[64]`.
  - `note_polyphony_limits_one_key`:
    - `note_polyphony = Some(1)`, a `OneShot` sample.
    - Three quick strikes of 60 leave one voice of key 60 after 200 frames.
  - `off_mode_normal_releases_with_the_region_release`:
    - Region A has `off_by = 2`, a release of 0.5 s and
      `off_mode = Normal`. Region B (key 70) has `group = 2`.
    - After B starts, A is still sounding 2400 frames later. It is
      released, not faded in 2 ms.
  - `off_time_sets_the_choke_time`:
    - The same, with `off_time = Some(0.01)`. A has stopped within
      1440 frames.
  - Keep `off_by` tests green (fast mode).
- [ ] **Step 2:** Run `cargo test -p fk-synth --test it synth::`.
  Expected: FAIL.
- [ ] **Step 3:** Implement.
  - In `start_region`, before taking a slot:
    - While the channel's non-fading, unreleased voices whose region
      `group` equals the new region's number at least `polyphony`, fade
      the oldest with `steal_fade`.
    - Do the same per key for `note_polyphony`.
  - `off_by` chokes call `Voice::choke(steal_fade)`:
    - `Fast`: `fade_out(steal_fade)`.
    - `Normal` without `off_time`: `release(1.0)`.
    - With `off_time`: release with `off_time / amp_env.release`, or a
      fade of `off_time` when the region's release is 0.
- [ ] **Step 4:** Run `cargo test -p fk-synth --test it` (the whole
  crate). Expected: PASS.
- [ ] **Step 5:** Commit `feat(synth): SFZ polyphony limits and note-off modes`.

### Task 6: Corpus report and documentation

**Files:**
- Modify: `crates/fk-synth/tests/it/sfz_corpus.rs`: at the end, print
  the unknown opcodes summed over all files, most frequent first, top 40.
- Modify: `docs/superpowers/specs/2026-12-08-fauste-keys-design.md`
  §4.4: the SFZ opcode list gains the new opcodes.
- Modify: `docs/technical/architecture.md` "SFZ loading": the new
  opcodes, units and synth rules.
- Modify: the user documentation that lists SFZ support (`grep -rn
  "SFZ" docs/user`).
- Modify: the Phase 4 spec: "As built (plan 4.1)" notes.

- [ ] **Step 1:** Run `cargo test --release -p fk-synth --test it
  sfz_corpus -- --ignored --nocapture`. Expected: runs, and prints
  "nothing to check" without `FK_TEST_SFZ`.
- [ ] **Step 2:** Write the docs.
- [ ] **Step 3:** Run the full gate (fmt, clippy, workspace tests).
  Expected: green.
- [ ] **Step 4:** Commit `docs: SFZ articulations`.
