# Microphone Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** A microphone, opened beside the output, sung through a voice chain into the mix, muted at every start.

**Spec:** `docs/superpowers/specs/2026-12-11-phase6-record-connect-design.md` §6.3 (R48–R50).

## Global Constraints

- The input callback and the render only push to and pop from a preallocated `rtrb` queue.
- `mic.*` as in the spec's configuration table. The voice is off at every start (rule 10).
- Strings in en-US and es-ES.

## Review Focus

- An input device at another rate than the output.
- An input whose callbacks come in bursts larger than the render block.
- The microphone unplugged while the voice is on.
- The echo switched on with old repeats in its line.
- Feedback when the voice is switched on.

### Task 1: Voice chain (`fk-synth::fx::VoiceChain`)
Gain, a Butterworth low cut, a compressor, an echo with a preallocated 2 s line, sends; `VoiceSettings`. `MicConfig` in `fk-model`. Tests `mic::*` (fk-synth), `config::microphone_defaults_and_ranges`.

### Task 2: Input and render
`CpalBackend::input_devices`, `start_input`; `fk-engine::mic` (`MicInput`, `MicDevice`, `MicStream`, `CpalMic`); `RenderCommand::SetMicInput`, `SetMicOn`, `SetVoice`, `Garbage::Mic`; the render's pass one behind; telemetry `mic_level`, `mic_underruns`. Tests `mic::r48_*`, `mic::r50_*` (fk-engine).

### Task 3: Conductor and interface
`ControlAction::Mic`, `attach_mic`, following `mic.*`, `LoadError::MicFailed`, `AppSnapshot::mic_on`; `AudioHost::inputs`; the MIC button and level; the microphone settings. Tests `mic::conductor::*`, `ui_main::the_mic_button_switches_the_voice`, `ui_settings::microphone_device_and_voice_chain`. User guide, spec as built.
