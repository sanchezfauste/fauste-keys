# Harmony and echo Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Right 1's melody gains chord-tone harmony (Duet, Trio, Block, Octave) or an echo, switched from the panel, a control and registrations.

**Spec:** `docs/superpowers/specs/2026-12-10-phase5-musicality-design.md` §5.3 (R35–R37).

## Global Constraints

- Rules are pure, allocation-free `fk-model` functions with one test per rule (`r35_…`, `r36_…`, `r37_…`).
- The render never allocates: harmony and echo state are fixed arrays per key.
- Settings are `Config` fields with defaults, ranges in `Config::validate` and lenient loading: `arranger.harmony.{enabled, kind, volume, echo_repeats, echo_value}`.
- Strings in en-US and es-ES.

## Review Focus

- A melody key released after the chord, transpose, octave or harmony switch changed (R37).
- Harmony notes at the bottom of the key range (no wrap below 0).
- Echo at extreme tempos (more than one repeat per block).
- Panic and a style preview while harmony notes sound.
- Echo with no chord, and harmony with no chord.

### Task 1: Rules (`fk-model`)
`harmony.rs`: `HarmonyType { Duet, Trio, Block, Octave, Echo }` (default Duet), `EchoValue { Quarter, Eighth, TripletEighth, Sixteenth }` (default Eighth), `HarmonyNotes` (at most three keys), `harmony_notes(melody, chord, kind)`, `harmony_velocity(vel, volume)`, `echo_velocity(vel)` (70 %), `echo_frames(rate, tempo, value)`. `HarmonyConfig` in `ArrangerConfig::harmony` (enabled off, volume 80 in 0..=100, echo_repeats 3 in 1..=8). `Registration::{harmony, harmony_type}`. `ControlAction::Harmony`. Tests `harmony::r35_*`, `r36_*`, config ranges.

### Task 2: Render (`fk-engine`)
`Keyboard` keeps the harmony keys and the echo of each held Right 1 key; `press` adds them, `release` and `release_all` end them (R37), `tick` plays the echo repeats. `Context::echo_frames`. The conductor toggles `Harmony` and stores and recalls it in registrations. Tests in `keyboard::` and `registrations::`.

### Task 3: Interface and docs (`fk-app`)
A HARMONY switch in the transport row; Settings › Arranger: type, volume, echo repeats and value; the action's name. User guide, architecture, persistence, spec as built.
