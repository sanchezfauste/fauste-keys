# Recording Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** A RECORD switch writes the performance to a WAV of the mix and a MIDI file of what the synth received.

**Spec:** `docs/superpowers/specs/2026-12-11-phase6-record-connect-design.md` §6.1 (R40–R43).

## Global Constraints

- The render only copies into preallocated `rtrb` queues; a full queue drops and counts (`record_dropped`).
- The writer thread owns the files; the conductor never blocks on it except to join it when it stops.
- `recording.folder` (none: `<data>/Recordings`), `recording.queue_ms` 2000 in 250..=10 000, `recording.midi_queue` 16 384 in 1024..=262 144.
- Nothing records after a start (rule 10). Strings in en-US and es-ES.

## Review Focus

- The queue filling (slow disk): no stall, drops counted, the files still valid.
- Quitting while recording: both files finished.
- A folder that cannot be created or a full disk: a message, files finished.
- Notes held at the stop get note-offs; channels in use get their bank and program at the start.
- Recording across a tempo change, a style change and a song.

### Task 1: Writers (`fk-engine::recorder`)
`WavWriter` (32-bit float stereo, header sizes fixed at `finish`), `smf_bytes(setup, tempo, rate, events, end)` (type 1, a track per group with a port meta event, 960 ticks per quarter, one tempo, note-offs for open notes), `Recording::start` / `stop` (the writer thread). Tests `recording::*`.

### Task 2: Render tap
`RenderCommand::Record(Option<RecordTap>)`, the copy of each pass after the limiter and of every event the synth receives, `Garbage::Tap`, telemetry `record_dropped`. Tests `recording::render_*`.

### Task 3: Conductor and interface
`ControlAction::Record`, file names from the local time, the setup of banks and programs, finishing on stop and quit, messages, the snapshot's recording state and elapsed time; the RECORD button; docs.
