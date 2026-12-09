# Phase 1 Plan 2b: Chord Tables and Note Transposition Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Play a style the way its chord tables say: source channels routed to their parts, notes transposed per NTR × NTT, parts muted by chord root and type, held notes handled per the retrigger rule.

**Architecture:** The rules are pure functions in a new `fk-model::transpose` module (R29–R31). `fk-style` decodes each raw `Ctab`/`Ctb2`/`Cntt` record into a `ChannelRules` value. Each `SectionData` gets a 16-entry routing table, with defaults for styles without `CASM`. `fk-synth` learns to move a sounding note to a new key without a new attack. The engine's sequencer routes, transposes, mutes and retriggers through the model, replacing `stand_in_transpose`.

**Tech Stack:** Rust 2024 workspace as it stands; no dependency changes.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§3.5, R29–R33). Format facts come from the community guide "Style Files — Introduction and Details" v2.1 (2015), which supersedes the v1.01 the spec cites (same authors, same layout, plus `Ctb2`, Guitar and the SFF2 NTT values). The local copies are in `test-data/style-format/` (git-ignored; never committed, never quoted in the repo beyond facts).

Phase 1 plans: 1–6 done · **2b chord tables** (this).

## Global Constraints

- Rule 2: no brand or product names, including the keyboard models the guide names; describe the format in its own terms.
- Rule 5: `transpose_note`, `ChannelRules::plays`, `retrigger` and everything the sequencer calls run on the audio thread: no allocation, lock, log or panic; `get` instead of indexing.
- Rule 7: behaviour lives in `fk-model`, one `rN_…` test per rule.
- Rule 9: every byte value outside the guide's ranges decodes to a documented fallback with a `StyleWarning`, never a panic.
- Format facts used by this plan, from the guide (§4.6.3, §5.2):
  - **Shared first part (`Ctab` and `Ctb2`):**
    - Byte 0: the source channel.
    - Bytes 1–8: the name.
    - Byte 9: the destination channel, 8–15 (the parts sub rhythm, rhythm, bass, chord 1, chord 2, pad, phrase 1, phrase 2).
    - Byte 10: editable.
    - Bytes 11–12: the note mute, big-endian. Bit *i* is pitch class *i* (C=0 … B=11); set means plays.
    - Bytes 13–17: the chord mute, big-endian. Bit *i* is chord type *i* in the format's order, which is `ChordType::ALL`'s order; bit 34 is "autostart".
    - Byte 18: the source root (0–11).
    - Byte 19: the source chord type (0x00–0x21).
  - **`Ctab` second part:**
    - Byte 20: NTR (0 root transposition, 1 root fixed).
    - Byte 21: NTT (0 bypass, 1 melody, 2 chord, 3 bass, 4 melodic minor, 5 harmonic minor).
    - Byte 22: the high key (0–11).
    - Bytes 23–24: the note low and high limits.
    - Byte 25: RTR (0 stop, 1 pitch shift, 2 pitch shift to root, 3 retrigger, 4 retrigger to root, 5 note generator).
    - Bytes 26 and on: special features (ignored).
  - **`Ctb2` second part:**
    - Byte 20: the lowest note of the middle range; 0 means no low range.
    - Byte 21: the highest note of the middle range; 127 means no high range.
    - Bytes 22–27, 28–33 and 34–39: a sub-structure for the low, middle and high ranges. Each holds NTR (0 root transposition, 1 root fixed, 2 guitar), NTT, the high key, the low limit, the high limit and RTR.
    - The NTT byte has bit 7 = bass on. Bits 0–6, when NTR is not guitar: 0 bypass, 1 melody, 2 chord, 3 melodic minor, 4 melodic minor 5th var., 5 harmonic minor, 6 harmonic minor 5th var., 7 natural minor, 8 natural minor 5th var., 9 dorian, 10 dorian 5th var. When NTR is guitar: 0 all-purpose, 1 stroke, 2 arpeggio.
    - Bytes 40–46: unknown (ignored).
  - **`Cntt`:** byte 0 is the source channel, byte 1 is an NTT in the `Ctb2` encoding. It overrides the NTT of the `Ctab` for that channel and is not used with `Ctb2`.

## Review Focus

1. A style whose patterns use source channels 1–8 (36 % of the reference collection's tables) plays them on their destination parts instead of dropping them.
2. A note held across a chord change ends exactly once, at the key it is sounding, whatever the retrigger rule did to it: no stuck note after shift, restrike or a mute by the new chord.
3. Two source channels mapped to the same part with the same key keep separate sounding entries; one's note-off does not end the other's note.
4. A chord table with out-of-range bytes (destination < 8, NTR 28, RTR 110, a low limit above the high limit) still plays, with a warning, never a panic or a silent part.
5. A style without `CASM`, or a section no `Sdec` names, plays its channels 9–16 with the default rules (source CM7), not untransposed.

---

### Task 1: The transposition model (`fk-model::transpose`)

**Files:**
- Create: `crates/fk-model/src/transpose.rs`; add `pub mod transpose;` in `crates/fk-model/src/lib.rs`
- Test: `crates/fk-model/tests/it/transpose.rs` (+ `mod transpose;` in `tests/it/main.rs`)

**Interfaces:**
- Produces:
  ```rust
  pub enum Ntr { RootTransposition, RootFixed, Guitar }
  pub enum Ntt { Bypass, Melody, Chord, MelodicMinor, MelodicMinor5, HarmonicMinor, HarmonicMinor5,
                 NaturalMinor, NaturalMinor5, Dorian, Dorian5, GuitarAllPurpose, GuitarStroke, GuitarArpeggio }
  pub enum Rtr { Stop, PitchShift, PitchShiftToRoot, Retrigger, RetriggerToRoot, NoteGenerator }
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub struct NoteRules { pub ntr: Ntr, pub ntt: Ntt, pub bass_on: bool, pub high_key: PitchClass,
                         pub low: u8, pub high: u8, pub rtr: Rtr }
  pub fn transpose_note(source_note: u8, source_chord: Chord, chord: Chord, rules: &NoteRules) -> Option<u8>
  ```
  `Chord` and `PitchClass` are the existing types. `source_chord.bass` is ignored.

The guide states each value's meaning in words and gives four worked examples, but no note tables. The algorithm below is this program's reading of those words. Each step that goes beyond the guide is a ruling (see the end of this task).

**Algorithm** (all pitch-class arithmetic mod 12; *d* = `(source_note − source root) mod 12`; "chord scale" and "voice slots" are the tables in Step 3):

1. **Bypass:** the note itself, folded (step 6).
2. **Guitar NTR:**
   - **String.** Source pitch classes map to strings: B → E4 (64), A → B3 (59), G → G3 (55), F → D3 (50), E → A2 (45), D → E2 (40), and a sharp → the string of the natural below it.
   - **Fret window.** The source octave picks where the frets start: notes below 60 start at fret 0, 60–71 at fret 2, 72–83 at fret 5, and 84 and above at fret 7.
   - **The note.** It is the open string plus the lowest fret at or above the start whose pitch class is a tone of the target chord (`ChordType::intervals` from the root).
   - **C and C#.** C plays the target root and C# its fifth (root + 7, or the type's fifth slot). Either goes at the lowest pitch at or above 40 + start. When `bass_on` is set and the chord has a bass note, both play that bass note instead.
   - The three guitar NTTs behave alike. The result is then folded (step 6).
3. **Target interval *e*** (relative to the target root), by NTT:
   - **Melody:**
     - Find *d* in the source type's chord scale (a 7-entry interval list) at index *k*. Then *e* = the target scale's entry *k*.
     - A *d* that is not in the scale sits between entries *k* and *k*+1; then *e* = target scale entry *k* + (*d* − source scale entry *k*).
   - **Chord:**
     - If *d* is one of the source type's voice slots [root, third, fifth, seventh, ninth, eleventh, thirteenth], take the first matching slot. Then *e* = the target type's interval in that slot.
     - Otherwise, use Melody.
   - **Minor NTTs:** *e* = *d*, with these changes:
     - Every minor NTT moves the third: 4 → 3 when the source type has a major third (4) and the target a minor third (3 and not 4), and 3 → 4 the other way.
     - Harmonic minor also moves the sixth: 9 ↔ 8.
     - Natural minor moves the sixth (9 ↔ 8) and the seventh (11 ↔ 10).
     - Dorian moves the seventh (11 ↔ 10).
     - The "5th var." variants also map the fifth (7) to the target type's fifth slot, for example 6 for dim or 8 for aug.
   - **Bass on:** when `bass_on` is set, the chord has a bass note and *d* = 0, the target pitch class is the bass note instead of the root.
4. **Placement, root transposition:**
   - Let *p* = the target root's position: `rt` if `rt ≤ high_key`, else `rt − 12`. Let *q* = the source root's position, computed the same way. The shift is *p* − *q*.
   - The result is `source_note + shift + wrap(e − d)`, where `wrap` maps the difference into −6..=5.
5. **Placement, root fixed:**
   - **Chord NTT** (guide §5.2.5.4: the most important notes map onto the most important notes, with no two on one note):
     - The important tones are: all of them for a triad or smaller; all but the root for a four-note type; all but the root and the fifth for a five-note type.
     - Sort the source's and the target's important tones as absolute pitch classes. Pick the cyclic rotation *k* that minimises the summed |`wrap`| movement; ties go to the smallest *k*. Source tone *i* maps to target tone (*i* + *k*) mod *m*.
     - Source tones that are not important (the root, the fifth) map to the target's root and fifth. Non-chord tones use Melody.
   - **Other NTTs:** one nearest move of the root (`wrap(rt − rs)`, a tie down) plus `wrap(e − d)`, so a line keeps its shape (changed in the final review's fix pass; first written as "nearest pitch per note").
   - For the Chord NTT, the note is the pitch with that class nearest to `source_note`; a tie goes down.
6. **Fold:**
   - While the note is below `low`, add 12. While it is above `high`, subtract 12. Clamp to 0..=127.
   - If the result is still outside [`low`, `high`] (a range narrower than an octave that misses the class), the answer is `None`.
   - When `low > high`, the limits are treated as 0..=127.

**Chord scales and voice slots** go in two `const` tables indexed like `ChordType::ALL`, each line commented:
- **Scales:**
  - Ionian [0,2,4,5,7,9,11]: Major, Sixth, Maj7, Add9, Maj7Nine, SixNine, OnePlusEight, OnePlusFive.
  - Lydian [0,2,4,6,7,9,11]: Maj7Sharp11.
  - [0,2,4,5,8,9,11]: Aug.
  - [0,2,4,6,8,9,11]: Maj7Aug.
  - Dorian [0,2,3,5,7,9,10]: Minor, Minor6, Minor7, MinorAdd9, Minor7Nine, Minor7Eleven.
  - Melodic minor [0,2,3,5,7,9,11]: MinorMaj7, MinorMaj7Nine.
  - Locrian [0,1,3,5,6,8,10]: Minor7Flat5.
  - [0,2,3,5,6,8,9]: Dim, Dim7.
  - Mixolydian [0,2,4,5,7,9,10]: Seventh, SevenNine, SevenThirteen.
  - [0,2,5,5,7,9,10]: SevenSus4.
  - [0,2,4,5,6,9,10]: SevenFlat5.
  - [0,2,4,6,7,9,10]: SevenSharp11.
  - [0,1,4,5,7,8,10]: SevenFlat9.
  - [0,2,4,5,7,8,10]: SevenFlat13.
  - [0,3,4,5,7,8,10]: SevenSharp9.
  - [0,2,4,5,8,9,10]: SevenAug.
  - [0,2,5,5,7,9,11]: Sus4.
  - [0,2,2,5,7,9,11]: OnePlusTwoFive.
- **Voice slots** [R,3,5,7,9,11,13] come from the type's intervals, with these substitutes for a missing slot:
  - Third: the sus note (5 or 2), or the fifth for 1+5, or the root for 1+8.
  - Fifth: the root for 1+8.
  - Seventh: the sixth (9) if present, else the root.
  - Ninth: the root.
  - Eleventh: the fifth.
  - Thirteenth: the fifth.

- [x] **Step 1: Write the failing tests** (`tests/it/transpose.rs`). Notes are MIDI numbers, C4 = 60.
  - `r30_root_transposition_keeps_the_voicing`: C major chord rules (RootTransposition, Chord, high_key B). [48,52,55] under F major → [53,57,60] (guide §5.2.5.1).
  - `r30_root_fixed_keeps_the_range`: the same with RootFixed → [48,53,57] (guide §5.2.5.1).
  - `r30_high_key_drops_roots_above_it`: RootTransposition, high_key F, source C major, [48,52,55]. Roots C, C#, D, F, F# → [48,52,55], [49,53,56], [50,54,57], [53,57,60], [42,46,49] (guide §5.2.7).
  - `r30_limits_fold_by_octaves`: limits 48..=62, RootTransposition, source C, [52,55,60]. Roots C, C#, D# → [52,55,60], [53,56,61], [55,58,51] (guide §5.2.6; the output keeps the input's order).
  - `r30_melody_maps_scale_degrees` (high key B in these tests unless stated): CM7 source, Melody. 64 (E) under C minor → 63. 71 (B) under C7 → 70. 62 (D) under F major → 67.
  - `r30_minor_tables_move_only_their_degrees`: HarmonicMinor, CM7 source, target C minor: 64 → 63, 69 → 68, 62 → 62, 71 → 71. MelodicMinor: 69 → 69.
  - `r30_bass_on_plays_the_bass_note`: Melody with `bass_on`, target C major with bass E. Source 48 → 52. Without `bass_on` → 48.
  - `r30_guitar_maps_source_notes_to_strings`: Guitar/Stroke, target C major, source notes 50,52,53,55,57,59 (D E F G A B, below 60 → fret 0). Result: [40,48,52,55,60,64] (the lowest chord tone at or above each open string).
  - `r30_bypass_returns_the_note`: 61 → 61 for any chord. Limits 0..=127.
  - `r30_narrow_limits_can_drop_a_note`: limits 60..=64, a note of class A → `None`.
  - **`proptest` properties:**
    - Results stay in [low, high] when `high − low ≥ 11`.
    - Chord-NTT results of source chord tones are target chord tones (with `ChordType::intervals`).
    - Root-transposition results of chord tones under a same-type chord keep the source's order.
- [x] **Step 2:** `cargo test -p fk-model --test it transpose` → fails (module missing).
- [x] **Step 3:** Implement `transpose.rs` as above: two const tables, pure functions, no indexing.
- [x] **Step 4:** `cargo test -p fk-model --test it transpose` → PASS.
- [x] **Step 5: Golden table.**
  - `r30_golden_table_cm7`: for source CM7, every (NTR, NTT) pair the guide documents × every `ChordType` × roots C, F#, B × source notes 60..=71, with limits 0..=127 and high key F#, render one line per case: `"{ntr:?} {ntt:?} {root} {kind:?}: n1 n2 … n12"` (`-` for `None`).
  - Compare the lines with `tests/it/golden/transpose_cm7.txt`. With `FK_BLESS=1` the test writes the file instead.
  - Bless it once, read a sample of lines (C → F#, Major → Minor7, root fixed chord) against the guide's words, and commit it. A later change that moves any note fails this test.
- [x] **Step 6:** Commit `feat(model): note transposition rules (R30)`.

**Rulings this task carries** (copy them to the ledger):
- The chord scales and voice slots.
- Root fixed uses the minimal-movement rotation for Chord and the nearest pitch for the others.
- The high key acts through the root positions *p* and *q*.
- The guitar windows, the sharps and the identical guitar NTTs.
- The "5th var." fifth mapping.
- `low > high` is treated as 0..=127.
- A golden table pinned from this implementation, since the guide has no tables.

### Task 2: Mutes and retrigger rules (`fk-model::transpose`)

**Files:**
- Modify: `crates/fk-model/src/transpose.rs`
- Test: `crates/fk-model/tests/it/transpose.rs`

**Interfaces:**
- Consumes: Task 1's types.
- Produces:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub struct ChannelRules {
      pub part: u8,               // destination part 0..=7 (channel 9..=16)
      pub source_chord: Chord,    // bass None
      pub note_mute: u16,         // bit i = root pitch class i plays
      pub chord_mute: u64,        // bit i = ChordType::ALL[i] plays; bit 34 autostart (unused)
      pub middle: (u8, u8),       // lowest and highest source note of the middle range
      pub rules: [NoteRules; 3],  // low, middle, high
  }
  impl ChannelRules {
      pub fn default_for_part(part: u8) -> ChannelRules;
      pub fn rules_for(&self, source_note: u8) -> &NoteRules;
      pub fn plays(&self, chord: Option<Chord>) -> bool;   // R29
  }
  pub enum Retrigger { Keep, Release, Shift(u8), Restrike(u8) }
  pub fn retrigger(played: u8, source_note: u8, source_chord: Chord, chord: Chord, rules: &NoteRules) -> Retrigger
  ```

- **`rules_for`:** the low rules when `source_note < middle.0`, the high rules when `source_note > middle.1`, otherwise the middle rules. A `Ctab` repeats one set three times with middle (0, 127).
- **`plays`:**
  - `None` (no chord yet) → true.
  - Otherwise, the note-mute bit of the chord's root and the chord-mute bit of its type must both be set.
- **`default_for_part`** (the guide §5.2.1: no `CASM` means channels 9–16, CM7). Every part has limits 0..=127, high key F# and RTR pitch shift (the collection's most common values). By part:
  - Parts 0–1: RootFixed, Bypass.
  - Part 2: RootTransposition, Melody, `bass_on`.
  - Parts 3–5: RootFixed, Chord.
  - Parts 6–7: RootTransposition, Melody.
  - All mute bits are set.
- **`retrigger`** (R31). Let `new` = `transpose_note(...)` for the new chord. "To root" means the pitch with the chord's root class (its bass note when `bass_on` and a bass is set) nearest to `played`, tie down, folded. NoteGenerator acts as Retrigger.

  | RTR | `new` is `None` | `new == played` | otherwise |
  |---|---|---|---|
  | Stop | Release | Release | Release |
  | PitchShift | Release | Keep | `Shift(new)` |
  | PitchShiftToRoot | — | Keep (when the to-root pitch equals `played`) | `Shift(to_root)` |
  | Retrigger | Release | Keep | `Restrike(new)` |
  | RetriggerToRoot | — | Keep (when the to-root pitch equals `played`) | `Restrike(to_root)` |

- [x] **Step 1: Failing tests:**
  - `r29_note_mute_silences_a_root`: a mask without C → `plays(C major)` is false and `plays(D major)` is true.
  - `r29_chord_mute_silences_a_type`: a mask without bit 8 (Minor) → C minor is false and C major is true.
  - `r29_no_chord_plays`.
  - `ctb2_ranges_pick_rules_by_source_note`: middle (50, 70) → notes 49, 50, 70 and 71 pick low, middle, middle and high.
  - `r31_each_retrigger_rule`: one case per table row, with C major → F major on source 64.
  - `default_rules_follow_the_part_roles`.
- [x] **Step 2:** Run → FAIL. **Step 3:** Implement. **Step 4:** `cargo test -p fk-model --test it transpose` → PASS.
- [x] **Step 5:** Commit `feat(model): chord mutes and retrigger rules (R29, R31)`.

### Task 3: Decode chord tables and route sections (`fk-style`)

**Files:**
- Modify: `crates/fk-style/src/casm.rs`, `crates/fk-style/src/style.rs`, `crates/fk-style/src/error.rs`, `crates/fk-style/src/lib.rs` (re-exports)
- Test: `crates/fk-style/tests/it/casm.rs`; the corpus test in `crates/fk-style/tests/it/`

**Interfaces:**
- Consumes: `ChannelRules`, `NoteRules` and the enums from Task 1/2.
- Produces:
  - `RawChordTable::decode(&self, warnings: &mut Vec<StyleWarning>) -> Option<ChannelRules>`.
  - `SectionData::channels: [Option<ChannelRules>; 16]`, indexed by source channel.
  - `StyleWarning::ChordTableValue { field: &'static str, value: u8 }` (one per distinct field/value per style).
  - `StyleWarning::ChordTableDestination(u8)`.

**Decode:**
- **Layout.** Use the byte layout in Global Constraints.
- **Ctab NTT 3.** It decodes to Melody with `bass_on`.
- **Cntt.** It overrides a `Ctab`'s NTT and `bass_on`, in the `Ctb2` encoding.
- **Fallbacks:**
  - A destination outside 8–15 drops the table (`ChordTableDestination`).
  - An NTR outside the guide's range becomes RootTransposition.
  - An NTT outside the range becomes Melody, or Bypass for the rhythm parts 0–1.
  - An RTR outside the range becomes PitchShift.
  - A high key above 11 is taken mod 12.
  - A source type above 0x21 becomes Maj7.
  - Each fallback warns with `ChordTableValue`.
- **Short records.** A record too short for its second part is already `ShortChordTable` and is dropped.

**Routing:**
- **Every section.** For each section, the first table per source channel in the group that names the section fills `channels`.
- **Sections no group names.** When the style has a `CASM`, these get the defaults for channels 8–15 only. When it has none, every section gets `ChannelRules::default_for_part(c − 8)` for channels 8–15.
- **Raw records** stay in `chord_tables` for the UI and tests.

- [x] **Step 1: Failing tests** in `casm.rs`, using the existing chunk writers in `tests/it/support.rs`:
  - `ctab_fields_decode`: every field of a hand-built `Ctab` (destination 12, note mute 0x0FFE, chord mute without Minor, source D Minor7, RootFixed/Chord, high key G, limits 40..=80, RTR Retrigger).
  - `ctb2_ranges_decode`: middle 50..=70 and three different NTR/NTT sets, guitar included, and bit 7 as `bass_on`.
  - `cntt_overrides_the_ctab_ntt`: `Cntt` 0x85 → HarmonicMinor + `bass_on`.
  - `ctab_ntt_bass_is_melody_with_bass_on`.
  - `odd_values_fall_back_with_warnings`: NTR 28, RTR 110, destination 3.
  - `sections_get_their_channels`: two groups (Main A; Main B,Fill In BB) route channel 3 to parts 4 and 6.
  - `no_casm_routes_9_to_16_by_default`.
- [x] **Step 2:** Run `cargo test -p fk-style --test it casm` → FAIL. **Step 3:** Implement. **Step 4:** PASS. Run the whole `fk-style` suite.
- [x] **Step 5:** Extend the ignored corpus test to count decoded tables and `ChordTableValue` warnings, and print the counts. Run it on `~/Styles` (`FK_TEST_STYLES`). Expected: no panic, and over 99 % of tables decode without a fallback. Ledger the numbers.
- [x] **Step 6:** Commit `feat(style): decode chord tables and route source channels`.

### Task 4: Shift a sounding note without a new attack (`fk-synth`, `fk-engine::output`)

**Files:**
- Modify: `crates/fk-synth/src/voice.rs`, `crates/fk-synth/src/synth.rs`, `crates/fk-engine/src/output.rs`
- Test: `crates/fk-synth/tests/it/` (the synth's voice tests file), `crates/fk-engine/tests/it/parts.rs` (`output_shift_follows_sound_map_transpose`, with Task 5)

**Interfaces:**
- Produces:
  - `Synth::shift_note(&mut self, group: usize, ch: u8, from: u8, to: u8)`: every voice of that channel playing `from` keeps its sample, envelope and position. Its pitch moves by (`to − from`) × the region's key tracking, and its key becomes `to`. The channel's key record (velocity and timing) moves from `from` to `to`, so a later note-off for `to` releases it and one for `from` does nothing.
  - `Output::shift(&mut self, frame: usize, group: usize, ch: u8, from: u8, to: u8)`: maps both keys through the channel's sound-map adjustment and its `played` record, as `adjust` does, then calls `shift_note`. A `from` whose note-on was dropped by a velocity zone does nothing.

- [x] **Step 1: Failing tests:**
  - `shift_moves_pitch_without_restart`: render a sine-like test region at key 60, shift to 67, and render on. There is no new attack (the envelope level does not drop to the attack start), and the frequency estimate is ×1.498 ±1 %. Use the existing synth test fixtures.
  - `shifted_note_ends_by_its_new_key`.
  - `output_shift_follows_sound_map_transpose`.
- [x] **Step 2:** Run → FAIL. **Step 3:** Implement (`Voice::shift(semitones: f32, key: u8)` adjusts `base_cents`; no allocation). **Step 4:** PASS. Run `cargo test -p fk-synth -p fk-engine`.
- [x] **Step 5:** Commit `feat(synth): move a sounding note to a new key without an attack`.

### Task 5: The sequencer plays through the chord tables (`fk-engine`)

**Files:**
- Modify: `crates/fk-engine/src/parts.rs`, `crates/fk-engine/src/sequencer.rs`, `crates/fk-engine/src/render.rs`
- Test: `crates/fk-engine/tests/it/parts.rs` (`stand_in_moves_by_the_root` becomes `r30_default_bass_follows_the_root`), `crates/fk-engine/tests/it/stress.rs` (the log checker follows shifts), `crates/fk-engine/tests/it/support.rs` (style builder gains `CASM` tables)

**Interfaces:**
- Consumes: Tasks 2–4.
- Produces:
  - `Sounding::note_on(part, src: u8, source: u8, played: u8, vel: u8, frame, out)`.
  - `Sounding::note_off(part, src, source, frame, out)`. Entries are keyed by (source channel, source key) and keep `vel`.
  - `Sequencer::chord_changed(&mut self, chord: Option<Chord>, frame: usize, out: &mut Output)`.
  - `stand_in_transpose` is removed.

**Behaviour:**
- **Event routing.** An event on source channel *c* uses `section.channels[c]`. Without rules, it is counted as `foreign_channel_events`. Otherwise:
  - Its note-ons play on `rules.part`.
  - Its other channel messages go to channel `8 + rules.part`, with the channel rewritten.
  - A note-on is dropped when the part is muted (R26) or when `!plays(chord)` (R29).
  - Rhythm parts (0–1) play untransposed and without a chord (R2b, R32).
  - Other parts need accompaniment on and a chord. Their key is `transpose_note(key, source_chord, chord, rules_for(key))`, and `None` drops the note.
- **Setup bar (R33).** It routes each source channel through the first section's table that has it (the sections in file order). Channels 8–15 without one pass through.
- **`chord_changed`.** For every sounding entry of parts 2–7:
  - When `!plays(new chord)`, release the entry.
  - Otherwise, apply `retrigger`: `Release` sends a note-off; `Shift(k)` calls `out.shift` and updates `played`; `Restrike(k)` sends a note-off, then a note-on at `k` with the stored velocity, and updates `played`.
  - A `None` chord releases nothing, because left hold covers a cleared chord.
- **Render.** It calls `chord_changed` everywhere it emits `RenderEvent::ChordChanged`: the input drain and the transpose shift (a cleared chord is not forwarded: it changes nothing).

- [x] **Step 1: Failing tests** (Offline backend, event log):
  - `casm_routes_channel_3_to_the_bass`.
  - `r29_muted_chord_silences_the_part`.
  - `r30_notes_follow_the_chord_tables`: a chord part RootFixed/Chord, [52,55,59], under F major → the logged keys match `transpose_note`.
  - `r31_pitch_shift_moves_a_held_note`: a whole-bar note, then a chord change mid-note. The log has no note-off/note-on pair for it, and its note-off at bar end carries the shifted key.
  - `r31_retrigger_restrikes`.
  - `r31_new_chord_mute_releases`.
  - `r31_stop_ends_the_note`.
  - `r32_rhythm_routes_untransposed`.
  - `r33_setup_follows_the_routing`: a program change on source channel 2, routed to part 5, reaches channel 13.
  - `same_key_two_sources_one_part`.
- [x] **Step 2:** Run `cargo test -p fk-engine --test it parts` → FAIL. **Step 3:** Implement. **Step 4:** PASS, then the whole workspace suite. Run the `rt-safety-reviewer` agent on the diff of Tasks 1, 4 and 5.
- [x] **Step 5:** Run `cargo test --release -p fk-engine --test it stress:: -- --ignored` (it now exercises the tables) → PASS.
- [x] **Step 6:** Commit `feat(engine): play styles through their chord tables (R29–R33)`.

### Task 6: Documentation

**Files:** the spec §3.5, `docs/technical/architecture.md`, `docs/technical/testing.md` (golden bless), `docs/user/getting-started.md` (if it mentions the stand-in), `crates/fk-style/src/casm.rs` module doc, `README.md` (status line, if any).

- [x] **Step 1:** Spec §3.5:
  - Cite the guide v2.1.
  - The `Ctb2` ranges are by source note (the guide's words), not by chord root.
  - R31's pitch shift moves the synth voice. The bend-range clause applies to destinations that only take MIDI (Phase 4 plugins).
  - Defaults without `CASM` per `default_for_part`.
  - R30's golden table is the guide's worked examples plus a pinned table of this implementation.
  - Remove the "Plan 2b starts once the guide is available" sentence.
- [x] **Step 2:** In `architecture.md`, `fk-style` becomes "done for Phase 1". Describe the `transpose` module and the routing, and delete the stand-in paragraph.
- [x] **Step 3:** Run the `docs-sync-checker` agent; fix what it lists.
- [x] **Step 4:** Commit `docs: chord tables and note transposition`.
