# Chord loop and section restart Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans
> (inline, the project default). Steps use checkbox (`- [x]`) syntax.

**Goal:** Record the chords played over a style, loop them so the left hand
is free, keep the loop in registrations, and restart the playing section.

**Architecture:** `fk-model::chord_loop` holds the loop (`ChordLoop`) and the
state machine (`ChordLooper`), pure and allocation-free after construction.
The render owns the looper and asks it for the chord at each point of a
pass; the sequencer splits its pass where the chord changes. Loops cross the
queues as `Arc<ChordLoop>`; the conductor keeps the current one for
registrations and the panel. The screen reads one packed telemetry word.

**Tech Stack:** Rust, serde, rtrb, egui 0.38, egui_kittest, Fluent.

**Spec:** `docs/superpowers/specs/2026-12-30-chord-loop-design.md`

## Global Constraints

- `chord_loop.max_bars` 64 (1..=256); `chord_loop.quantise` `Eighth` (`Off`,
  `Quarter`, `Eighth`, `Sixteenth`).
- Nothing on the audio callback allocates, frees, locks, logs or panics.
- One test per rule named `rN_…`; no `unwrap`/`expect`/`panic`/indexing
  outside tests.
- Every string in every locale file; no brand names; English in the repo.

## Review Focus

1. A chord key held from before the loop and let go while it plays: the chord
   and the style go on (`r78_…` in the engine tests).
2. A hand-edited loop with unsorted, repeated, huge or malformed chords: the
   registration still loads (`r80_a_damaged_loop_…` in the model tests).
3. A style in another meter or resolution under a recorded loop: bars stay,
   the pass always advances (`r76_…`).
4. Record pressed again before the conductor sent the next blank loop: it
   waits, nothing is lost (`r75_without_a_blank_…`).
5. Registrations recalled one after another while the loop plays: only the
   last takes over and every replaced loop leaves through the garbage queue.

---

### Task 1: The rules in `fk-model`

**Files:** create `crates/fk-model/src/chord_loop.rs`,
`crates/fk-model/tests/it/chord_loop.rs`; modify `lib.rs`, `config.rs`,
`control.rs`, `transport.rs`, `registration.rs`, `panel.rs` and their tests.

**Produces:**

- `LOOP_TPQ: u32 = 960`; `LoopChord { bar: u32, at: u32, chord: Chord }`
  (`at` in `LOOP_TPQ` per quarter note); `ChordLoop { bars, chords }` with
  `blank(max_bars)`, `sanitize() -> bool`, `chord_at(bar, at, bar_len)`,
  `first_chord()`.
- `ChordLoopConfig { max_bars: u32, quantise: ChordGrid }`, `Config::chord_loop`.
- `LoopRequest { Record, Loop }` and `ChordLooper`: `new(config)`,
  `request(r)`, `load(Arc<ChordLoop>)`, `set_blank(Arc)`,
  `suspend(bool)`, `struck(chord, at, bar_len)`, `started(section, chord)`,
  `bar_line(Option<Section>, chord)`, `restarted(section, fraction, chord)`,
  `stopped()`, `is_playing() -> bool`, `chord_at(at, bar_len)`,
  `next_change(at, bar_len)`, `recording()`, `looping()`, `bar()`, `bars()`,
  `next_chord(at, bar_len)` (the render makes a `LoopView` of them),
  `take_recorded()`, `take_gone()`.
- `Request::RestartSection` → `Action::Restart`; `ControlAction::{ChordRecord,
  ChordLoop, RestartSection}`; `chord_loop: Option<ChordLoop>` in
  `Registration` and `Panel`.

- [x] Write the tests `r75_…` to `r80_…`, one behaviour each: start at the
  bar line with the sounding chord; waits through stop and intro; ends at the
  next bar line and at `max_bars`; stop and ending keep whole bars, off;
  nothing recorded keeps the previous loop; snapping ahead to the next bar
  and dropping at the close; other meters; on at the bar line, off at once;
  intro and ending on the first chord; stop rewinds and stays armed; restart
  to the nearest bar line; load off/on; damaged file.
- [x] See them fail, implement, see them pass. Commit
  `feat(model): chord loop rules`.

### Task 2: The render plays and records it

**Files:** modify `crates/fk-engine/src/{command,render,sequencer,keyboard,telemetry,snapshot}.rs`;
create `crates/fk-engine/tests/it/chord_loop.rs`.

**Produces:** `RenderCommand::{ChordLoop(LoopRequest), LoadChordLoop(Arc<ChordLoop>),
SetLoopBlank(Arc<ChordLoop>), SetLoopConfig(ChordLoopConfig), SuspendLoop(bool)}`;
`Garbage::{ChordLoop, RecordedLoop}(Arc<ChordLoop>)`; `Telemetry::chord_loop() -> u64`
and `LoopView::{bits, from_bits}`.

- [x] Tests, inside `assert_no_alloc` where the render runs: a loop recorded
  from keys replays its chords on the frame of the beat; keys change nothing
  and sync stop does not stop while it plays; right parts sound below the
  split; transposing moves it; the recorded loop comes back through the
  queue; restart goes to beat 1 at once and releases notes.
- [x] See them fail, implement (the sequencer asks for the chord at each
  segment and splits at the next change), see them pass. Commit
  `feat(engine): chord loop and section restart in the render`.

### Task 3: The conductor keeps it

**Files:** modify `crates/fk-engine/src/conductor.rs`,
`conductor/{panel,editing}.rs`, `snapshot.rs`; tests in `registrations.rs`,
`panel.rs`, `chord_loop.rs`.

**Produces:** `Snapshot::chord_loop: Option<LoopInfo { chords, fresh }>`;
`Command::StoreRegistration { slot, name, chord_loop: bool }`.

- [x] Tests: store with and without; recall brings it, none leaves it, frozen
  *Style* leaves it; the default follows on/recorded since the last recall;
  the panel brings it back off; a preview and the style editor suspend it.
- [x] See them fail, implement, pass. Commit
  `feat(engine): registrations and the panel keep the chord loop`.

### Task 4: The screen and the controls

**Files:** modify `crates/fk-app/src/ui/{wings,sections,display,stage,registrations,format}.rs`,
every file in `crates/fk-app/locales/`; tests in `ui_loop.rs`,
`ui_registrations.rs`, `i18n.rs`.

- [x] Tests: the three keys send their actions; loop key disabled with no
  loop; waiting and active looks; the display line while recording and
  playing; the Store window's tick with its default; action names unique.
- [x] See them fail, implement, pass; look at the main screen and stage mode
  at 960×640 and at the default size. Commit `feat(app): chord loop keys`.

### Task 5: Documents and reviews

- [x] User guide, `docs/technical/`, the main spec (R75–R80, freeze group),
  README and landing page where features are listed; status line of the
  design. Commit `docs: chord loop and section restart`.
- [x] `rt-safety-reviewer`, `docs-sync-checker` and a fresh code reviewer;
  fix findings test-first.
- [ ] Whole suite, clippy, fmt; run the application; pull request; CI green
  on the three systems; merge.
