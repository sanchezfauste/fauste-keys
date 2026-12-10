# Insert Effects Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give each keyboard part (Right 1–3, Left) one insert effect:
rotary speaker, amp simulation, delay, distortion or phaser. The
player sets it from the part's strip, registrations keep it, and the
rotary speed switches from the modulation wheel or a key.

**Architecture:**
- **`fk-model`:** owns the settings (`InsertKind`, `InsertSettings`,
  `config.sound.inserts`).
- **`fk-synth`:** owns the DSP (`fx::insert::Insert`, preallocated for
  every kind) and the routing.
  - Voices of a channel with an active insert render into that channel's
    private stereo buffer.
  - After all voices, the insert processes the buffer.
  - The result is added to the dry bus and, at the channel's CC91/CC93
    levels, to the reverb and chorus buses.
- **`fk-engine`:** sends the settings to the render and keeps them in
  registrations.
- **`fk-app`:** shows an "FX" panel per part.

**Tech Stack:** Rust, egui.

**Spec:** `docs/superpowers/specs/2026-12-10-phase4-better-sound-design.md` §4.3

## Global Constraints

- **Real-time safety:** the render, the insert's `process`, `set` and a
  change of kind never allocate. Every buffer is sized when the synth is
  built.
- **Indexing:** `fk-synth`, `fk-model` and `fk-engine` deny
  `clippy::indexing_slicing`.
- **Locales:** every new UI string goes in `en-US` and `es-ES`.
- **Names:** use the established effect names only, never any product
  name.
- **Config field:** `sound.inserts` holds four `InsertSettings`, all
  `None` by default. Each parameter is clamped to 0–1, and a value that
  is not finite falls back to the kind's default. Loading is lenient.

## Rulings made in the plan

- **Sends on a channel with an insert:**
  - The ruling: the reverb and chorus sends come after the effect. They
    use the channel's own levels (CC91/CC93); region send levels are
    ignored on that channel.
  - Why: the insert must run once, on the summed signal.
  - Cost if wrong: SF2 presets with their own send amounts sound a
    little drier or wetter on a part with an insert.
- **Delay time:** the delay time is set in milliseconds (10–2000).
  Syncing it to the tempo is deferred.
  - Why: the synth does not know the tempo.
  - Cost if wrong: the player sets the time by ear.
- **Rotary speed:**
  - The ruling: the rotary runs fast while the part's channel has CC1 at
    64 or above, or while the `RotarySpeed` toggle is on. The toggle is
    one shared state with default key `R`, not a per-part binding.
  - Why: the modulation wheel already reaches each part's channel.
  - Cost if wrong: the toggle switches every rotary part at once.

## Review Focus

1. **A part with `None` insert:** its output is bit-identical to before
   this plan, so nothing changes for existing users.
2. **Changing the insert kind while notes sound:** no click larger than
   the effect's own change. The new kind starts from a cleared state,
   with no stale delay tail from another kind.
3. **Delay feedback at the maximum, held for minutes:** the output stays
   bounded and finite.
4. **A registration recalled with Sounds frozen:** the inserts stay. With
   Sounds not frozen, they are set.
5. **Rotary speed changes:** they accelerate smoothly over about a
   second, with no jump in pitch.

---

### Task 1: Model, config and registration fields

**Files:**
- Create: `crates/fk-model/src/insert.rs`, with
  `pub mod insert` in `lib.rs`.
- Modify:
  - `crates/fk-model/src/config.rs`: `SoundConfig.inserts: [InsertSettings; 4]`, and `validate`.
  - `crates/fk-model/src/registration.rs`: `PartSettings.insert: InsertSettings`, with serde default.
  - `crates/fk-model/src/control.rs`: `ControlAction::RotarySpeed`, default key `"R"`, `shortcut_schema` 4.
- Test:
  - `crates/fk-model/tests/it/insert.rs` (new), `config.rs`, `control.rs`.
  - `crates/fk-store/tests/it/config_io.rs`: `schema_3_gains_the_rotary_key`.

**Interfaces:**
- `pub enum InsertKind { #[default] None, Rotary, Amp, Delay, Distortion, Phaser }`
  (serde, `Copy`, `Eq`).
- `pub struct InsertSettings { pub kind: InsertKind, pub params: [f32; 4], pub mix: f32 }`
  - Serde, `Copy`, `PartialEq`, `Default`.
  - `InsertSettings::for_kind(kind)` returns the kind's defaults.
  - `sanitize(&mut self)` clamps the values to 0–1; a NaN takes the
    kind's default.
  - `pub fn param_count(kind) -> usize`.
- Parameter meanings, as values 0–1 mapped by the DSP:

  | Kind | Parameters | Defaults (params; mix) |
  |---|---|---|
  | Rotary | drive, horn/drum balance, depth, — | 0.2, 0.5, 0.7; mix 1 |
  | Amp | drive, bass, treble, level | 0.5, 0.5, 0.5, 0.7; mix 1 |
  | Delay | time, feedback, ping-pong (on at 0.5 or above), tone | 0.15 (310 ms), 0.35, 0, 0.7; mix 0.3 |
  | Distortion | drive, tone, level, hard (on at 0.5 or above) | 0.6, 0.5, 0.6, 0; mix 1 |
  | Phaser | rate, depth, feedback, 8 stages (at 0.5 or above, else 4) | 0.2, 0.7, 0.4, 0; mix 0.5 |

- [ ] **Step 1: Write the failing tests.**
  - `defaults_per_kind`: the table above.
  - `sanitize_clamps_and_repairs`.
  - `config_inserts_default_none_and_are_sanitized`.
  - `rotary_speed_is_bound_to_r`.
  - `old_registration_has_no_insert`: a registration file without
    `insert` loads as `None`.
  - `schema_3_gains_the_rotary_key`.
- [ ] **Step 2:** Run
  `cargo test -p fk-model --test it && cargo test -p fk-store --test it`.
  Expected: FAIL.
- [ ] **Step 3:** Implement. Also add the action's name in
  `fk-app/src/ui/format.rs` and `bindable_actions`, and the
  `action-rotary-speed` string in both locales.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(model): insert effect settings`.

### Task 2: The insert DSP

**Files:**
- Create: `crates/fk-synth/src/fx/insert.rs`, and add the module to `fx/mod.rs`.
- Test: `crates/fk-synth/tests/it/fx.rs`.

**Interfaces:**
- `pub struct Insert`, built with `Insert::new(rate: u32, max_block: usize)`.
  - It holds every kind's state:
    - two delay lines of 2 s for the delay;
    - short delay lines for the rotary's Doppler;
    - 8 all-pass stages per side for the phaser;
    - filters for the amp and distortion tone.
  - `pub fn set(&mut self, s: &InsertSettings)`: a change of kind clears
    the new kind's state.
  - `pub fn process(&mut self, l: &mut [f32], r: &mut [f32], fast: bool)`:
    `fast` is the rotary speed. The speed eases toward its target over
    about 1 s (horn) and 3 s (drum).
  - `pub fn is_active(&self) -> bool`: false for `None`.
- DSP outline, with the details left to the builder:
  - **Rotary:**
    - Split the signal at about 800 Hz, the horn taking the highs and
      the drum the lows.
    - Each rotor modulates amplitude and a 0–2 ms delay (Doppler).
    - Horn rates are 0.8/6.7 Hz (slow/fast); drum rates are 0.7/5.8 Hz.
    - The right channel is offset by a quarter turn.
    - Drive is a tanh pre-gain.
  - **Amp:**
    - Pre-gain of 1–40×, then `tanh`.
    - A bass shelf (±12 dB) and a treble shelf (±12 dB).
    - A cabinet low-pass at 5 kHz.
    - Level 0–1.5×.
  - **Delay:**
    - Time is 10–2000 ms (exponential), and feedback is 0–0.95.
    - Ping-pong crosses the feedback between the channels.
    - The tone is a low-pass in the loop (1–12 kHz).
  - **Distortion:**
    - Drive is 1–100×.
    - The clip is `tanh`, or a hard clip at ±1 when "hard" is on.
    - The tone is a low-pass (1–12 kHz), and the level is 0–1.
  - **Phaser:**
    - 4 or 8 first-order all-pass stages, swept between 200 Hz and
      4 kHz by an LFO at 0.05–5 Hz.
    - Feedback is 0–0.9.
  - **Every kind:** output = dry·(1−mix) + wet·mix. Denormals are
    flushed, and a non-finite sample becomes 0.

- [ ] **Step 1: Write the failing tests.**
  - `none_and_zero_mix_pass_the_dry_signal`: `None`, and every kind at
    mix 0, leave a sine exactly as it was.
  - `silence_in_silence_out`: for every kind, after `set`, silence in
    gives silence out. The delay's tail after a burst decays to below
    1e-6 within 20 s at feedback 0.5.
  - `output_is_bounded`: every kind at its maximum parameters, fed a
    full-scale square wave for 10 s, stays finite and within ±4.
  - `delay_echoes_at_its_time`: an impulse at time 0.15 gives a peak
    near 310 ms, within ±2 ms.
  - `rotary_fast_modulates_faster`: a sine through the rotary. The
    amplitude envelope's rate is above 4 Hz after 3 s fast, and below
    2 Hz after 5 s slow.
  - `phaser_notches_move`: the spectrum differs between two moments
    half an LFO period apart. Compare the RMS of the output through a
    band-pass.
  - `kind_change_does_not_allocate`: `set` and `process` run inside
    `assert_no_alloc`.
- [ ] **Step 2:** Run `cargo test -p fk-synth --test it fx::`.
  Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5:** Commit `feat(synth): insert effects`.

### Task 3: Routing in the synth

**Files:**
- Modify: `crates/fk-synth/src/synth.rs`.
  - `SynthSettings.insert_channels: usize` is the number of inserts on
    group 0's first channels. It is 4 from config, and 0 means none.
  - New `set_insert(&mut self, channel: u8, s: &InsertSettings)`.
  - New `set_rotary_fast(&mut self, fast: bool)`.
  - The routing goes in `render`.
- Test: `crates/fk-synth/tests/it/synth.rs`.

- [ ] **Step 1: Write the failing tests.**
  - `no_insert_renders_as_before`:
    - Synth A has `insert_channels` 4 with every insert `None`.
    - Synth B has `insert_channels` 0.
    - The same notes on channels 0 and 5 give bit-identical output.
  - `an_insert_changes_only_its_channel`:
    - Distortion on channel 0.
    - A note on channel 1 is identical to synth B's.
    - A note on channel 0 differs.
  - `insert_sends_follow_the_channel_levels`:
    - Channel 0 with a delay at mix 1 and CC91 = 0: the reverb bus
      stays silent.
    - At CC91 = 127, the reverb bus is non-zero.
  - `the_mod_wheel_speeds_up_the_rotary`:
    - CC1 = 127 on channel 0 with a rotary.
    - The output differs from the same render with CC1 = 0.
  - Each render runs under `assert_no_alloc`.
- [ ] **Step 2:** Run `cargo test -p fk-synth --test it synth::`.
  Expected: FAIL.
- [ ] **Step 3:** Implement.
  - Each insert slot owns three stereo buffers of `max_block`: dry, plus
    reverb and chorus scratch that is thrown away.
  - Voices whose `(group 0, channel < insert_channels)` slot is active
    render into the slot's buffers.
  - After all voices, each active slot:
    - is processed;
    - is added to the dry bus;
    - is added to the reverb and chorus buses at the channel's
      `mods().reverb` and `mods().chorus` levels.
- [ ] **Step 4:** Run `cargo test -p fk-synth --test it`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(synth): route keyboard parts through their inserts`.

### Task 4: Engine, conductor and registrations

**Files:**
- Modify:
  - `crates/fk-engine/src/command.rs`:
    - `RenderCommand::SetInsert { part: KeyboardPart, settings: InsertSettings }`
    - `RenderCommand::SetRotaryFast(bool)`
    - `Command::SetInsert { part, settings }`
  - `crates/fk-engine/src/render.rs`: apply both commands to the
    synth's channel for the part.
  - `crates/fk-engine/src/conductor.rs`:
    - `SetInsert` updates `config.sound.inserts[part]` (and the
      revision) and sends `RenderCommand::SetInsert`.
    - A `SetConfig` that changes an insert sends it, and so does the
      start-up.
    - `RotarySpeed` toggles the snapshot's `rotary_fast` and sends
      `SetRotaryFast`.
    - Capture keeps each part's insert, and recall sets it in the
      Sounds group.
  - `crates/fk-engine/src/snapshot.rs`: `rotary_fast: bool`.
- Test:
  - `crates/fk-engine/tests/it/conductor.rs` or `registrations.rs`.
  - `crates/fk-engine/tests/it/render.rs`.

- [ ] **Step 1: Write the failing tests.**
  - `set_insert_reaches_the_render_and_the_config`.
  - `rotary_speed_toggles`.
  - `registrations_keep_the_inserts`: store with a delay on Right 1,
    change it, and recall: the delay is back. With Sounds frozen, the
    insert stays as it is.
  - `render_set_insert_distorts_right_1`.
- [ ] **Step 2:** Run `cargo test -p fk-engine --test it`.
  Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(engine): insert effects on the keyboard parts`.

### Task 5: The FX panel

**Files:**
- Modify:
  - `crates/fk-app/src/ui/parts.rs`: an "FX" button on each part strip,
    lit when the insert is not `None`. It opens a popup with:
    - the type selector (None, Rotary speaker, Amp, Delay, Distortion,
      Phaser);
    - the kind's parameter sliders, named per kind;
    - Mix;
    - for Rotary, a Slow/Fast toggle that sends
      `Command::Control(ControlAction::RotarySpeed)`.
  - Every change sends `Command::SetInsert`.
  - The locale files (en-US, es-ES): the `fx-*` keys.
- Test: `crates/fk-app/tests/it/ui_parts.rs` (or the existing parts UI
  test file).

- [ ] **Step 1: Write the failing tests.**
  - `fx_button_opens_the_panel_and_sets_a_kind`: click "FX Right 1",
    choose "Delay", and a `Command::SetInsert` with `kind: Delay` is
    sent.
  - `fx_sliders_send_the_settings`.
  - `fx_strings_exist_in_both_locales`, if the project has a locale
    check. Otherwise rely on the existing locale-completeness test.
- [ ] **Step 2:** Run `cargo test -p fk-app --test it`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(app): insert effect panel on each part`.

### Task 6: Documentation

- [ ] Write:
  - `docs/user/`: the parts page (the FX panel, each kind and its
    parameters, the rotary speed);
  - `getting-started.md`: add the key `R`;
  - `registrations.md`: Sounds keeps the inserts;
  - `docs/technical/architecture.md`: the insert routing and DSP;
  - `persistence.md`: `sound.inserts` and `PartSettings.insert`;
  - the main spec §4.4 effects line;
  - the Phase 4 spec's "As built (plan 4.3)" notes.
- [ ] Run the gate. Commit `docs: insert effects`.
