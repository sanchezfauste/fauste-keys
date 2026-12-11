# Phrase pads Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Four pads, each playing a Standard MIDI File phrase the player assigns, moved to the held chord, started on the beat.

**Spec:** `docs/superpowers/specs/2026-12-10-phase5-musicality-design.md` §5.4 (R38, R39).

## Global Constraints

- R38 is a pure `fk-model` function with tests `r38_*`; R39 is tested on the render (`r39_*`).
- Phrases are read off the render (the loader) and reach it in an `Arc` through `RenderCommand`; replaced ones leave through the garbage queue.
- The render never allocates; pad state is fixed per pad.
- Settings: `pads.files` (four optional paths), `pads.looped`, `pads.transpose`; registrations keep the files.
- Strings in en-US and es-ES.

## Review Focus

- A pad pressed again while waiting for its beat.
- The style stopping while a pad waits or plays; a song starting.
- A phrase with no notes, only drums, or several channels.
- Panic while pads sound; a pad file replaced while it plays.
- The chord changing while a pad note sounds (its note-off must find it).

### Task 1: Rule (`fk-model`)
`pads.rs`: `pad_key(key, chord: Option<Chord>) -> u8` (root up to F# up, from G down; major third and sixth lowered for a minor chord). Tests `pads::r38_*`.

### Task 2: Render (`fk-engine`)
`Phrase` (built from a `Song` on the loader: the first channel with notes, its bank and program, drum when channel 10), `Pads` in the render (`RenderCommand::SetPad`, `RenderCommand::Pad(PadRequest)`), the next-beat start from `Sequencer::frames_to_beat`, telemetry of playing and waiting pads. The conductor loads `pads.files`, installs each pad's sound on keyboard channels 4–7, `ControlAction::{Pad(n), PadsStop}`, registrations. Tests `pads::r39_*`.

### Task 3: Interface and docs (`fk-app`)
PAD 1–4 and STOP buttons; Settings › Pads: file, loop and transpose per pad. Docs.
