# Score Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** A Score view of a song channel and a live staff of what is played.

**Architecture:** Engraving is a pure function in `fk-model::score` (timed notes, meters, keys, quantum → bars of positioned symbols). The song's per-channel notes, key signatures and melody hint are extracted once when it loads (loader thread) and reach the UI in `SongInfo`. The UI caches the engraving per channel and draws it with shapes and a bundled music font (Noto Music, OFL); the live staff engraves the UI's own recent-notes buffer, read from the telemetry's held keys.

**Spec:** `docs/superpowers/specs/2026-12-15-phase7-advanced-design.md` §7.2 (R55–R58).

## Global Constraints

- `score.live_bars` 4 (1..=16), `score.quantum` `Sixteenth`; `score.show_song` and `score.show_live` (both off) keep the views open across starts.
- The engraving is allocation-tolerant but never runs on the render; the UI engraves only when the song or channel changes.
- Strings in en-US and es-ES; docs updated.

## Review Focus

- A channel with notes overlapping in one voice (legato, pedalled piano).
- Meter changes mid-song and pickup bars.
- A song with an SMPTE time base (no quarter notes).
- Keys with many accidentals (6–7 sharps or flats) and notes outside the key.
- A very long song (hundreds of bars) and a channel with thousands of notes.

### Task 1: Song key signatures and melody hint (`fk-midi`)
`Song::keys: Vec<KeyChange { tick, fifths, minor }>` from key-signature meta events; `Lyrics::melody: Option<u8>`, the channel the lyrics' track plays most notes on. Tests in `song` and `lyrics`.

### Task 2: Engraving (`fk-model::score`)
`engrave(&ScoreInput) -> Score`: quantise per beat to the quantum or its triplets, staff choice (treble, bass, grand split at middle C), one voice per staff (chords on shared starts, overlaps cut), aligned note values with ties across beats and bar lines, rests, spelling by key with accidentals carried through the bar, beams per beat group; `estimate_key`, `melody_channel`. One test per rule (`r55_…`, `r56_…`).

### Task 3: Song score data (`fk-engine`) and config (`fk-model`)
`SongInfo::score: Option<Arc<SongScore>>` (`None` in SMPTE time) (per-channel notes, meters, keys, ticks per quarter, melody); `ScoreConfig`. Tests: notes reach the snapshot; SMPTE songs give no score.

### Task 4: Views (`fk-app`)
The Score toggle and view under the song (channel choice, bar highlight, line turning, click to seek when stopped), the Live staff toggle and view; Noto Music bundled with its licence. UI tests; user guide, architecture, spec as built.
