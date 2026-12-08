# Phase 1 · Plan 2 — Style Structure and Section Transport Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `fk-style` reads every style file of the reference collection into an immutable `Style` (sections with their events, setup bar, tempo, time signature, generation, raw chord tables), and `fk-model` gains the section transport: the pure state machine of rules R13–R24 and R26–R28.

**Architecture:** `fk-style` builds on `fk_midi::parse_smf` for the track and walks the trailing chunks itself, so it can recover from a track whose declared length is off by a few bytes (1145 files of the reference collection). Chord tables are kept as raw, length-checked records with only the fields the public sources document (source channel, part name); decoding NTR/NTT/RTR and the mute masks, and `transpose_note` (R29–R33), move to **Plan 2b**, written once the format guide is available (the guide's host refuses automated fetches). The transport is a value type in `fk-model` with allocation-free methods that the render will call: it answers "what plays now" and "what happens at this bar line".

**Tech Stack:** Rust 1.98, edition 2024; `fk-midi`, `fk-model`, `thiserror`; dev: `proptest`, `assert_no_alloc`; fuzz: `libfuzzer-sys`.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§3.1, §3.4, §4.5, §5.1, §8).

Phase 1 plans: 1 foundation (done) · **2 style structure and section transport** (this) · 2b chord tables and note transposition · 3 synth · 4 engine, backends and MIDI input · 5 app, docs and listening session.

## Global Constraints

- English everywhere; no brand or product names (spec §1.2). Section names appear as the format writes them in the bytes (`Main A`, `Fill In BA`).
- `unsafe_code = "forbid"`; `unwrap_used`, `expect_used`, `panic` denied outside tests; `fk-model` denies `clippy::indexing_slicing`, and so does `fk-style`.
- Transport methods and the section helpers are allocation-free: tests wrap them in `assert_no_alloc`.
- The style parser is total: any byte sequence gives a `Style` or a `StyleError`, never a panic; it allocates nothing beyond the input it was given (input capped by `limits.max_style_file_bytes`).
- Format facts come from the bytes of the reference collection and from public sources; nothing about NTR/NTT/RTR/mute-mask meaning is written in this plan.
- Branch `feat/phase1-styles`; Conventional Commits with scopes `model`, `style`, `midi`, `docs`, `ci`.

## Facts measured on the reference collection (28,212 files, 2026-12-08)

- 28,111 start with `MThd`; 26,675 have `CASM`, 21,476 `OTSc`, 8,823 `FNRc`, 28 `MHhd`/`MHtr`.
- Markers: `SFF1` 23,978 files, `SFF2` 3,965, `SInt` 27,941. Section markers: `Intro A–D`, `Main A–D`, `Fill In AA/BB/CC/DD/BA/AB`, `Ending A–C`; rare: `Break AA`/`Break BB` (≈120), `Triplet` (336), `Main E/F` and others (single files).
- 1,145 files: the chunk after the track starts one byte later than the track's declared length says (the track's last `00` of `FF 2F 00` is outside its declared length). A handful are off by −3, −1, +2, +6 bytes; 20 have no `CASM` near the track end.
- Chord-table record lengths: `Ctab` 27 (1,231,751), 31, 29, 33, 35, 37; `Ctb2` 47 (252,759), 51, 53, 57; `Cntt` always 2. Unknown sub-chunks inside `CASM`: `TrMt` (96).
- Public source (a 2004 structure overview): in a `Ctab`, byte 0 is the source channel (0–15) and bytes 1–8 are the part name in ASCII.

## Review Focus

1. **A track whose declared length is off by a few bytes** must still yield its chord tables: test `casm_found_after_off_by_one_track_length` (Task 5).
2. **A marker repeated or out of order** (two `Main A` markers, a `Fill In` before `Main A`): the parser keeps the first occurrence, warns, and never builds a section of negative length: test `repeated_marker_keeps_first_and_warns` (Task 4).
3. **A variation change and a fill requested in the same bar, or a fill requested during a fill**: the transport ends in the last requested variation and never plays two fills back to back unless asked: test `r16_second_variation_change_during_fill_retargets` (Task 3).
4. **Ending pressed during the intro, or Start/Stop during an ending**: the transport stops cleanly and restores sync start: tests `r17_ending_during_intro_plays_ending_next_bar` and `r14_start_stop_during_ending_stops_now` (Task 2).
5. **A style missing Main A** (only B–D present): the transport still has a main to play: test `r22_missing_main_a_falls_back_upward` (Task 1).

---

### Task 1: Sections, availability and fallbacks (`fk-model::section`)

**Files:**
- Create: `crates/fk-model/src/section.rs`, `crates/fk-model/tests/it/section.rs`
- Modify: `crates/fk-model/src/lib.rs`, `crates/fk-model/tests/it/main.rs`

**Interfaces:**
- Produces:
  - `pub enum Variation { A, B, C, D }` (`Copy`, `Eq`, `Ord`, serde), `Variation::ALL: [Variation; 4]`, `fn index(self) -> u8` (0–3), `fn from_index(u8) -> Option<Variation>`, `fn next(self) -> Variation` (A→B→C→D→A), `fn letter(self) -> char`.
  - `pub enum Section { Intro(Variation), Main(Variation), Fill { from: Variation, to: Variation }, Ending(Variation) }` with `fn index(self) -> u8` (Intro 0–3, Main 4–7, Fill 8 + from·4 + to, Ending 24–27), `Section::COUNT = 28`, `fn from_index(u8) -> Option<Section>`, `fn from_marker(&[u8]) -> Option<Section>` (exact, case-sensitive: `Intro A`…`Intro D`, `Main A`…, `Fill In AA`…`Fill In DD`, `Ending A`…; anything else `None`), `fn name(self) -> SectionName` where `SectionName` is a `[u8; 10]` + length with `as_str()` (no allocation), `fn is_fill(self) -> bool`.
  - `pub const BREAK: Section = Section::Fill { from: B, to: A }` (R21: the break is `Fill In BA`).
  - `pub struct SectionSet(u32)` (`Copy`, `Default`): `insert`, `contains`, `is_empty`, `main_for(Variation) -> Option<Variation>`, `fill_toward(Variation) -> Option<Section>`.

- [ ] **Step 1: Write the failing tests** in `tests/it/section.rs`:
  - `section_index_round_trips`: every `Section::from_index(i)` for `i < 28` is `Some(s)` with `s.index() == i`; `from_index(28)` is `None`.
  - `markers_parse_exactly`: `from_marker(b"Main A") == Some(Main(A))`, `b"Fill In BA"` → `Fill{from:B,to:A}`, `b"Ending C"` → `Ending(C)`; `b"MAIN A"`, `b"Break AA"`, `b"Triplet"`, `b"Main E"`, `b""` → `None`; `name()` of every section round-trips through `from_marker`.
  - `r22_missing_main_falls_back_down`: set {Main A, Main B}: `main_for(D) == Some(B)`, `main_for(C) == Some(B)`, `main_for(A) == Some(A)`.
  - `r22_missing_main_a_falls_back_upward`: set {Main C, Main D}: `main_for(A) == Some(C)`, `main_for(B) == Some(C)`; empty set: `None`.
  - `r20_fill_fallback_order`: set {Fill In AA, Fill In CC}: `fill_toward(C) == Some(Fill{C,C})`, `fill_toward(D) == Some(Fill{A,A})` (order: target's letter, then A, B, C, D), `fill_toward(B) == Some(Fill{A,A})`; set with only `Fill In BA`: `fill_toward(A) == None` (the break is never a fill).
  - `section_helpers_do_not_allocate`: the calls above inside `assert_no_alloc`.

- [ ] **Step 2: Run** `cargo test -p fk-model --test it section::` — Expected: FAIL (module missing).
- [ ] **Step 3: Implement** `section.rs`. `main_for(v)`: `v` if present, else letters below `v` in descending order, else letters above `v` in ascending order (Ruling: R22 lists only downward fallbacks; upward keeps a style with no Main A playable). `fill_toward(v)`: `Fill{v,v}`, then `Fill{X,X}` for X in A, B, C, D.
- [ ] **Step 4: Run** the tests — Expected: PASS. Run fmt, clippy, the whole suite.
- [ ] **Step 5: Commit** `feat(model): style sections, availability and fallbacks`.

### Task 2: Transport — start, stop, sync, intro, ending, variation, bar lines

**Files:**
- Create: `crates/fk-model/src/transport.rs`, `crates/fk-model/tests/it/transport.rs`
- Modify: `crates/fk-model/src/lib.rs`, `crates/fk-model/tests/it/main.rs`

**Interfaces:**
- Consumes: `Section`, `SectionSet`, `Variation` (Task 1); `ArrangerConfig` (`config.rs`).
- Produces (all methods allocation-free, `Transport: Clone + Debug`):
  - `pub struct Transport` (private fields), `Transport::new(available: SectionSet, style_tempo: u32, cfg: &ArrangerConfig) -> Transport`: stopped, Main A selected (through `main_for(A)`), no intro armed, `sync_start = cfg.sync_start`, `sync_stop = cfg.sync_stop`, accompaniment on, tempo = `style_tempo` (BPM × 100), transpose 0, no mutes (R28).
  - `pub enum Request { StartStop, SetSyncStart(bool), SetSyncStop(bool), Variation(Variation), NextVariation, Fill, Break, Intro(Variation), Ending(Variation), Accompaniment(bool), Transpose(i8), SetTempo(u32), ToggleMute(u8), Panic }`.
  - `pub enum Action { None, Start(Section), Stop, Enter { section: Section, bar_fraction: f32 } }`: `Start` plays `section` from its first tick now; `Stop` stops now, releasing sounding notes; `Enter` jumps into `section` at `bar_fraction` of its first bar (late-start fill, Task 3).
  - `pub enum BarLine { Continue, Switch(Section), Stop }`.
  - `fn request(&mut self, r: Request, bar_fraction: f32, cfg: &ArrangerConfig) -> Action` (`bar_fraction` ∈ [0,1): the position within the current bar; ignored while stopped).
  - `fn chord_zone_pressed(&mut self) -> Action` (a chord-zone key went down; R15/R18), `fn chord_zone_released(&mut self) -> Action` (the last chord-zone key went up; R18), `fn key_pressed(&mut self) -> Action` (any key while accompaniment is off; R15).
  - `fn bar_line(&mut self, section_ended: bool) -> BarLine` (called by the sequencer at every bar line of the playing section; `section_ended` when the bar line is the section's end).
  - `fn load_style(&mut self, available: SectionSet, style_tempo: u32, cfg: &ArrangerConfig)` (R13).
  - Getters: `running()`, `current() -> Option<Section>` (`None` while stopped), `pending() -> Option<Section>`, `selected_variation()`, `armed_intro() -> Option<Variation>`, `selected_ending()`, `sync_start()`, `sync_stop()`, `accompaniment()`, `tempo()`, `transpose()`, `mutes() -> u8`, `available()`.

- [ ] **Step 1: Write the failing tests** (`fn full() -> SectionSet` with all 28 sections; `cfg()` = `ArrangerConfig::default()`):
  - `r28_new_transport_is_stopped_with_main_a`: not running, `current() == None`, `selected_variation() == A`, tempo is the style tempo.
  - `r14_start_plays_armed_intro_else_main`: `request(Intro(B))` while stopped returns `Action::None` and arms B; `StartStop` → `Start(Intro(B))`; a fresh transport → `Start(Main(A))`.
  - `r14_start_stop_while_running_stops_now`: running → `StartStop` → `Stop`, not running.
  - `r14_start_stop_with_stop_with_ending_plays_ending`: `stop_with_ending = true`: running → `StartStop` → `Action::None`, `pending() == Some(Ending(A))`; `bar_line(false)` → `Switch(Ending(A))`.
  - `r14_start_stop_during_ending_stops_now`: during an ending, `StartStop` → `Stop` (even with `stop_with_ending`).
  - `r15_sync_start_starts_on_first_chord`: sync start armed, stopped: `chord_zone_pressed()` → `Start(Main(A))`; with accompaniment off, `key_pressed()` → `Start(Main(A))` and `chord_zone_pressed()` is not used for it; sync start off: both return `None`.
  - `r16_variation_change_without_fill_waits_for_bar`: `fill_on_change = false`, running Main A: `Variation(C)` → `None`, `pending() == Some(Main(C))`; `bar_line(false)` → `Switch(Main(C))`; stopped: `Variation(C)` only selects.
  - `r17_ending_plays_next_bar_then_stops`: running: `Ending(B)` → `None`; `bar_line(false)` → `Switch(Ending(B))`; `bar_line(false)` → `Continue`; `bar_line(true)` → `Stop`; afterwards `sync_start()` equals its value before the start.
  - `r17_ending_during_ending_stops_next_bar`: during an ending, `Ending(A)` → `None`; `bar_line(false)` → `Stop`.
  - `r17_ending_during_intro_plays_ending_next_bar`: during `Intro(A)`, `Ending(A)` → next `bar_line(false)` → `Switch(Ending(A))`.
  - `r18_sync_stop_releases_stop_and_chord_restarts`: `SetSyncStop(true)`, running Main B: `chord_zone_released()` → `Stop`; `chord_zone_pressed()` → `Start(Main(B))`; with accompaniment off, `chord_zone_released()` → `None`.
  - `r19_intro_returns_to_selected_variation`: start with `Intro(A)` armed and variation C selected: `bar_line(true)` at the intro's end → `Switch(Main(C))`; running Main A, `Intro(B)` → next `bar_line(false)` → `Switch(Intro(B))`, its end → `Switch(Main(A))`.
  - `r22_missing_sections_are_skipped`: available = mains A–B only: `Intro(A)` armed then `StartStop` → `Start(Main(A))`; `Ending(A)` while running → `bar_line(false)` → `Stop`; `Variation(D)` → pending `Main(B)`.
  - `r23_main_loops_at_its_end`: running Main A: `bar_line(false)` → `Continue`; `bar_line(true)` → `Switch(Main(A))`.
  - `r13_load_while_stopped_resets`: `load_style(new, 9000, cfg)` while stopped → tempo 9000 (unless `tempo_hold`, then unchanged), Main A selected.
  - `r13_load_while_running_switches_same_kind_next_bar`: running Main C, `load_style` with mains A–B → `pending() == Some(Main(A))` (spec R13: fall back to Main A) and `bar_line(false)` → `Switch(Main(A))`; tempo kept.
  - `transport_does_not_allocate`: a start/variation/bar-line/stop sequence inside `assert_no_alloc`.
- [ ] **Step 2: Run** `cargo test -p fk-model --test it transport::` — Expected: FAIL.
- [ ] **Step 3: Implement** `transport.rs`. One `pending: Option<Section>` applied by `bar_line`, one `after_fill: Option<Variation>`, and `sync_start_before_run: bool` restored on any stop caused by an ending. An intro, when it ends, switches to `Main(main_for(selected))`. Every requested section passes through availability (R22) before it becomes pending.
- [ ] **Step 4: Run** the tests — Expected: PASS; fmt, clippy, the whole suite.
- [ ] **Step 5: Commit** `feat(model): section transport for start, sync, intro, ending and variations`.

### Task 3: Transport — fills, break, tempo, transpose, mutes, panic, tap tempo

**Files:**
- Modify: `crates/fk-model/src/transport.rs`, `crates/fk-model/tests/it/transport.rs`
- Create: `crates/fk-model/src/tap.rs`

**Interfaces:**
- Consumes: Task 2.
- Produces: the `Fill`, `Break`, `Variation` (with fill), `Accompaniment`, `Transpose`, `SetTempo`, `ToggleMute`, `Panic` requests; `pub struct TapTempo` with `TapTempo::new() -> TapTempo` and `fn tap(&mut self, now_us: u64, taps: u8) -> Option<u32>` (BPM × 100 once `taps` taps have been made; a gap longer than `TapTempo::RESET_US = 3_000_000` µs starts over); `pub const TEMPO_MIN: u32 = 500` and `TEMPO_MAX: u32 = 50_000` (BPM × 100) in `transport.rs`.

- [ ] **Step 1: Write the failing tests:**
  - `r16_variation_change_with_fill_plays_fill_then_target`: running Main A at `bar_fraction` 0.9 (≥ 0.75): `Variation(C)` → `None`, `pending() == Some(Fill{C,C})`; `bar_line(false)` → `Switch(Fill{C,C})`; next `bar_line(false)` → `Switch(Main(C))`.
  - `r20_early_fill_enters_now_at_same_position`: running Main B at 0.25: `Fill` → `Enter{section: Fill{B,B}, bar_fraction: 0.25}`; the next `bar_line(false)` → `Switch(Main(B))`.
  - `r20_late_fill_waits_a_bar`: at 0.8: `Fill` → `None`; `bar_line(false)` → `Switch(Fill{B,B})`; then `bar_line(false)` → `Switch(Main(B))`.
  - `r20_missing_fill_uses_fallback_or_none`: available without any fill: `Fill` → `None` and the next `bar_line(false)` → `Continue`; with `Variation(C)` and no fills, the change happens at the bar line with no fill.
  - `r16_second_variation_change_during_fill_retargets`: during `Fill{C,C}` toward C, `Variation(D)` → the fill's end switches to `Main(D)` (no second fill).
  - `r21_break_returns_to_current_variation`: running Main C at 0.1: `Break` → `Enter{section: Fill{B,A}, bar_fraction: 0.1}`; the next bar line → `Switch(Main(C))`; without `Fill In BA` → `None`.
  - `r2b_accompaniment_toggle_is_state_only`: `Accompaniment(false)` → `None`, `accompaniment() == false`, running unchanged.
  - `r24_tempo_is_clamped`: `SetTempo(10)` → `tempo() == TEMPO_MIN`; `SetTempo(99_999)` → `TEMPO_MAX`.
  - `r24_tap_tempo_averages_last_taps`: taps at 0, 500_000, 1_000_000, 1_500_000 µs with `taps = 4` → `Some(12000)`; the third tap returns `None`; a tap 4 s later starts over (`None`).
  - `r25_transpose_is_clamped`: `Transpose(+20)` from 0 → 12; `Transpose(-30)` → −12 (the request carries a delta).
  - `r26_mutes_toggle_per_part`: `ToggleMute(3)` sets bit 3, again clears it; `ToggleMute(8)` is ignored (8 accompaniment parts, bits 0–7).
  - `r27_panic_stops_and_keeps_settings`: running with pending fill, `Panic` → `Stop`, not running, `pending() == None`, tempo, transpose, mutes and selections unchanged.
  - `fills_and_tap_do_not_allocate`.
- [ ] **Step 2: Run** — Expected: FAIL.
- [ ] **Step 3: Implement.** Fill target is `pending` main's variation if one waits, else the current variation (`after_fill`). A fill or break entered by `Enter` or switched in at a bar line ends at the next `bar_line` call (fills last at most one bar, spec R20). `Break` while a fill plays replaces it. `TapTempo` keeps the last 8 tap times in a fixed array; the tempo is `60_000_000_00 / mean interval` rounded (BPM × 100), clamped to `TEMPO_MIN..=TEMPO_MAX`.
- [ ] **Step 4: Run** — Expected: PASS; fmt, clippy, the whole suite.
- [ ] **Step 5: Commit** `feat(model): fills, break, tap tempo, transpose, mutes and panic`.

### Task 4: `fk-style` crate — the track into sections

**Files:**
- Create: `crates/fk-style/{Cargo.toml,src/lib.rs,src/style.rs,src/error.rs,tests/it/main.rs,tests/it/support.rs,tests/it/sections.rs}`
- Modify: workspace `Cargo.toml` (`fk-style` path dependency), `release-please-config.json` (`extra-files` for `fk-style` in `Cargo.lock`), `deny.toml` if needed.

**Interfaces:**
- Consumes: `fk_midi::{parse_smf, Smf, EventKind, MetaEvent, MidiMessage, Division}`, `fk_midi::testing::SmfWriter` (tests); `fk_model::section::{Section, SectionSet}`.
- Produces:
  - `pub fn parse_style(bytes: &[u8], max_bytes: usize) -> Result<Style, StyleError>`.
  - `pub struct Style { pub generation: Generation, pub ticks_per_quarter: u16, pub tempo: u32 /* BPM×100, default 12000 */, pub time_signature: (u8, u8) /* (num, denominator) default (4,4) */, pub setup: Vec<StyleEvent>, pub sections: Vec<SectionData>, pub available: SectionSet, pub chord_tables: Vec<ChordTableGroup> /* Task 5 */, pub warnings: Vec<StyleWarning> }` with `fn section(&self, s: Section) -> Option<&SectionData>`.
  - `pub enum Generation { Sff1, Sff2, Unmarked }`.
  - `pub struct SectionData { pub section: Section, pub length_ticks: u32, pub events: Vec<StyleEvent> }` (tick-sorted, ticks relative to the section's marker).
  - `pub struct StyleEvent { pub tick: u32, pub kind: StyleEventKind }`, `pub enum StyleEventKind { Channel(MidiMessage), SysEx(Vec<u8>) }`.
  - `pub enum StyleError { Smf(SmfError), SmpteDivision, NoSections }` (`thiserror`).
  - `pub enum StyleWarning { Smf(SmfWarning), UnknownSection(String) /* lossy UTF-8, ≤ 32 chars */, RepeatedSection(Section), NotWholeBars(Section), ChunksResynced { offset: i64 }, NoChordTables, UnknownChunk([u8; 4]), OrphanCntt, ChordTableForMissingSection(Section), UnknownSectionName(String) }` (the last five used by Task 5).

- [ ] **Step 1: Write the failing tests** (`support.rs`: `fn style_bytes(track: &[(u32, Ev)], chunks: &[([u8;4], Vec<u8>)]) -> Vec<u8>` built on `SmfWriter`, format 0, 1920 ticks per quarter, where `Ev` is marker, tempo, time signature, note on/off, program change, SysEx):
  - `sections_split_at_markers`: markers `SFF2`@0, `SInt`@0, `Main A`@1920·4, `Fill In AA`@1920·8, end of track @1920·12 → `generation == Sff2`, `available` = {Main A, Fill In AA}, Main A length 7680 with its events relative to its marker, Fill length 7680.
  - `setup_bar_events_are_kept`: program change and SysEx between `SInt` and `Main A` land in `setup`, not in a section.
  - `tempo_and_time_signature_come_from_the_track`: tempo meta 500_000 µs → `tempo == 12000`; 3/4 → `(3, 4)`; no tempo meta → 12000.
  - `unknown_marker_drops_its_events_and_warns`: a `Triplet` marker: its events are dropped and `UnknownSection("Triplet")` is reported.
  - `repeated_marker_keeps_first_and_warns`: two `Main A` markers → the first one's span is kept, `RepeatedSection(Main(A))`; a marker earlier in the file than the previous one cannot happen in a track (ticks only grow), so no negative lengths.
  - `section_not_whole_bars_warns`: Main A of 7000 ticks in 4/4 → `NotWholeBars(Main(A))`, still loaded.
  - `no_sections_is_an_error`: a track with only `SFF1`/`SInt` → `Err(NoSections)`; random bytes → `Err(Smf(_))`; an SMPTE division → `Err(SmpteDivision)`.
  - `parser_is_total` (proptest, 512 cases): random bytes and random mutations of a valid style never panic.
- [ ] **Step 2: Run** `cargo test -p fk-style --test it` — Expected: FAIL (crate missing).
- [ ] **Step 3: Implement.** Use the first track only (format 0). A section spans from its marker to the next marker or the end of track. Meta events inside sections are dropped (spec §4.5); tempo and time signature are taken from the first occurrence anywhere in the track. Note-on with velocity 0 stays as it is (the sequencer treats it as note-off).
- [ ] **Step 4: Run** — Expected: PASS; fmt, clippy, the whole suite.
- [ ] **Step 5: Commit** `feat(style): read a style's track into sections`.

### Task 5: `fk-style` — `CASM`, raw chord tables and chunk resync

**Files:**
- Create: `crates/fk-style/src/casm.rs`, `crates/fk-style/tests/it/casm.rs`
- Modify: `crates/fk-style/src/style.rs`

**Interfaces:**
- Produces:
  - `pub struct ChordTableGroup { pub sections: Vec<Section>, pub tables: Vec<RawChordTable> }`.
  - `pub struct RawChordTable { pub kind: TableKind, pub source_channel: u8 /* byte 0, low nibble */, pub name: [u8; 8] /* bytes 1–8 */, pub body: Vec<u8> /* the whole record, decoded in Plan 2b */, pub cntt: Option<[u8; 2]> }`, `pub enum TableKind { Ctab, Ctb2 }`.
  - `fn chunks_after_track(bytes: &[u8], track_end: usize, warnings: &mut Vec<StyleWarning>) -> Vec<([u8;4], &[u8])>` (private).

- [ ] **Step 1: Write the failing tests:**
  - `casm_groups_sections_with_their_tables`: one `CSEG` with `Sdec` "Main A,Fill In AA" and two 27-byte `Ctab` (channels 8 and 9, names "Rhythm  ", "Bass    ") → one group with sections `[Main(A), Fill{A,A}]`, tables with `source_channel` 8 and 9, `name` as given, `body.len() == 27`.
  - `ctb2_records_are_kept_whole`: a 47-byte `Ctb2` → `TableKind::Ctb2`, `body.len() == 47`.
  - `cntt_attaches_to_the_preceding_table`: `Ctab` then `Cntt [0x01, 0x02]` → that table's `cntt == Some([1,2])`; a `Cntt` first in an `Sdec` group → `OrphanCntt` warning.
  - `casm_found_after_off_by_one_track_length`: a style whose track's declared length is one byte short (the trailing `00` outside) → chord tables found, `ChunksResynced { offset: 1 }`; also offsets −3 and +6.
  - `unknown_and_short_chunks_are_skipped`: a `TrMt` sub-chunk → `UnknownChunk(*b"TrMt")`, the rest kept; a `Ctab` shorter than 9 bytes is dropped with a warning; a chunk length running past the end stops the walk with what was read.
  - `sdec_names_outside_the_track`: `Sdec` naming `Main D` when the track has no Main D → `ChordTableForMissingSection(Main(D))`; an unknown name → `UnknownSectionName`.
  - `missing_casm_warns`: no `CASM` → `NoChordTables`, the style still loads.
  - `otsc_fnrc_mdb_are_skipped_silently`: trailing `OTSc`, `FNRc`, `MDB `, `MHhd`, `MHtr` produce no warning.
- [ ] **Step 2: Run** — Expected: FAIL.
- [ ] **Step 3: Implement.** Walk the top-level chunks from the track's declared end; when the 4 bytes there are not a known tag (`CASM`, `OTSc`, `FNRc`, `MDB `, `MHhd`, `MHtr`), search `CASM` in `[end − 8, end + 16]` once, continue from there and warn with the signed offset. Known tags are walked by their declared lengths, clamped to the input. `Sdec` names are split on `,` and trimmed of spaces and NULs.
- [ ] **Step 4: Run** — Expected: PASS; fmt, clippy, the whole suite.
- [ ] **Step 5: Commit** `feat(style): chord-table records and chunk resync`.

### Task 6: Style corpus test, fuzz target, documentation

**Files:**
- Create: `crates/fk-style/tests/it/corpus.rs`, `fuzz/fuzz_targets/style.rs`
- Modify: `fuzz/Cargo.toml`, `.github/workflows/fuzz.yml` (matrix or second step for `style`), `.github/workflows/ci.yml` if the fuzz build lists targets, `CLAUDE.md` (commands: style fuzz target; table: `fuzz/` targets), `README.md`, `docs/technical/architecture.md` (fk-style and the transport), `docs/technical/testing.md` (style corpus), the spec §5.1 (resync and record lengths measured; §11 plan list) and §3.5 (Plan 2b).

- [ ] **Step 1:** `corpus_parses_without_panic` (ignored; `FK_TEST_STYLES`, default `test-data/styles`; extensions `sty prs bcs sst pst pcs`, case-insensitive) prints counts per outcome, per generation and per warning kind, and the files with errors; it fails only on a panic (the test wraps each file in `catch_unwind`).
- [ ] **Step 2: Run** `FK_TEST_STYLES=~/Styles cargo test --release -p fk-style --test it corpus:: -- --ignored --nocapture` — Expected: no panic; errors only for the 101 files without `MThd` and files with no section; the resync count close to 1,145. Record the numbers in the ledger.
- [ ] **Step 3:** The `style` fuzz target calls `parse_style(data, 1 << 20)`; build it with `cargo +nightly fuzz build --fuzz-dir fuzz style` when nightly is available (CI builds it otherwise).
- [ ] **Step 4:** Documentation as listed above. Run the `docs-sync-checker` agent.
- [ ] **Step 5: Commit** `test(style): corpus test and fuzz target` and `docs: style structure and section transport`.
