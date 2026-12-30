# Chord changes in time Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** a chord struck about the beat sounds with the beat.

**Architecture:** the model says what a full triad is and what a late note
does; the keyboard says whether a chord is being read; the table of sounding
notes holds back and corrects the notes.

**Tech Stack:** Rust, egui, Fluent.

**Spec:** [`2026-12-30-chord-timing-design.md`](../specs/2026-12-30-chord-timing-design.md)

## Global Constraints

- Nothing on the audio callback allocates, frees, locks or panics.
- `arranger.late_chord_ms`: default 80, range 0..=500.

## Review Focus

- Striking the sounding chord again delays nothing.
- A note shorter than the wait still sounds, and ends.
- A melody in `FullKeyboard` delays nothing.
- A stop or section change with notes held leaves none behind.

### Task 1: Rules and configuration (`fk-model`)

- [x] `config.rs`: `ArrangerConfig::late_chord_ms: u16`, clamped; test.
- [x] `recognize.rs`: `is_full_triad(KeySet) -> bool`; `ChordWindow::age()`,
  the frames since its first key, and `fresh()`; tests.
- [x] `transpose.rs`: `correct(played, source_note, source_chord, chord,
  rules) -> Retrigger`; test `r83_…`.

### Task 2: The render (`fk-engine`)

- [x] `tests/it/chord_timing.rs`: a bass on every beat; hand early, on the
  beat, late; the review focus above.
- [x] `keyboard.rs`: read at once (R81), `reading(arranger, transpose) -> bool` (R82),
  `KeyNews::read_after`; `parts.rs`: held notes and note ages;
  `sequencer.rs`, `render.rs`: feed them.

### Task 3: Screen, documents, review

- [x] The settings row with its string in every locale file; test.
- [x] Main spec, user guide, technical docs.
- [x] `rt-safety-reviewer`, `docs-sync-checker`, a fresh code reviewer.
- [ ] Whole suite; pull request; CI green; merge.
