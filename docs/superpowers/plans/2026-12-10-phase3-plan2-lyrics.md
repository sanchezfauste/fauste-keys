# Phase 3 Plan 3.2: Lyrics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A song's lyrics, in every form the files carry them, show to the player on the main screen and the stage screen, highlighted syllable by syllable in time.

**Architecture:** `fk-midi` extracts `Lyrics` from a parsed `Smf` (source choice, text decoding, line rules, headers, credits) and answers "which line, how many syllables reached" for a tick. The loader builds them with the song; the snapshot's `SongInfo` carries them and the song's title; the UI draws two lines from the render's published song tick.

**Tech Stack:** Rust 2024, egui 0.34 (`LayoutJob` for two-colour text), egui_kittest.

**Spec:** `docs/superpowers/specs/2026-12-10-phase3-song-player-design.md` (§3.2).

## Global Constraints

- English in code and docs; new UI strings in `en-US` and `es-ES` `main.ftl`.
- No brand names (rule 2): karaoke headers and credits are file data, shown as the file has them, never written into code, docs or tests.
- `Lyrics::from_smf` is total (rule 9) and the `smf` fuzz target builds it.
- `ui.lyrics_scale`: default 2.0, range 1.0–4.0, lenient (rule 4).
- The UI never waits (rule 8): lyrics arrive in the snapshot, the tick in telemetry.
- Commit only with fmt, clippy and the whole suite green.

## Review Focus

1. **A file whose lyric events carry the line break at the start of the next syllable** (`\rHa`, `/Ten`) and one that sends breaks as separate events (`\r\n` alone): the lines break in the same places — `line_breaks_in_every_position` (Task 1).
2. **Single-byte accented text and UTF-8 text in the same collection:** both read right — `latin_text_and_utf8_both_decode` (Task 1).
3. **Credits and sequencer notices before the music, `@` headers, a text track of spaces:** never shown as sung lines — `credits_headers_and_blank_tracks_are_not_sung` (Task 1).
4. **A seek back or a stop:** the highlight follows the tick back, it does not stay at the furthest point — `the_highlight_follows_the_tick_back` (Task 4).
5. **A song without lyrics:** no empty panel and no stage space taken — `no_lyrics_no_panel` (Task 4).

---

### Task 1: Lyrics extraction (`fk-midi`)

**Files:**
- Create: `crates/fk-midi/src/lyrics.rs`
- Modify: `crates/fk-midi/src/lib.rs`, `fuzz/fuzz_targets/smf.rs`, `crates/fk-midi/tests/it/corpus.rs` (print per file: lines, credits count, title, first two lines)
- Test: `crates/fk-midi/tests/it/lyrics.rs` (+ `mod lyrics;`)

**Interfaces:**
- Produces:
  - `pub struct Syllable { pub tick: u64, pub text: String }`
  - `pub struct LyricLine { pub syllables: Vec<Syllable>, pub paragraph: bool /* a blank line before it */ }` with `pub fn text(&self) -> String` and `pub fn reached(&self, tick: u64) -> usize` (syllables whose tick ≤ `tick`).
  - `pub struct Lyrics { pub lines: Vec<LyricLine>, pub credits: Vec<String>, pub title: Option<String>, pub artist: Option<String> }` (derive `Clone, Debug, Default, PartialEq, Eq`) with `pub fn from_smf(smf: &Smf) -> Lyrics`, `pub fn is_empty(&self) -> bool`, and `pub fn line_at(&self, tick: u64) -> Option<usize>` (the last line whose first syllable tick ≤ `tick`; `None` before the first).
  - `pub fn decode_text(bytes: &[u8]) -> String`: UTF-8 when valid, else Windows-1252 (0x80–0x9F by the standard table, the five undefined bytes dropped); control characters other than `\r` and `\n` dropped.
- Rules (spec §3.2):
  - Source: every lyric meta event (`05`) of every track when one is non-blank; else the text events (`01`) of the one track with the most non-blank text events. Merge by tick, stable.
  - Each event: decode; `@` first → header (`@T`: title, then artist; others dropped; never sung). Leading run of `\r`, `\n`, `/`, `\` → breaks before; trailing run of `\r`, `\n` → breaks after. A `\`, or two or more newlines in one run, makes the next line a paragraph. `_` → space. What remains (spaces kept, they separate words) is the syllable; an empty one is dropped but its breaks count.
  - Lines with no non-blank syllable are dropped. Lines whose every syllable's tick is before the first note-on of the file are credits (their text, trimmed), not lines.

- [ ] **Step 1: Failing tests** with `SmfWriter` and `meta(0x05 | 0x01, …)`:

```rust
#[test] fn syllables_join_into_lines()                     // "Hue","le a ","ai","re\r","ten","go" → lines ["Huele a aire", "tengo"]; ticks kept
#[test] fn line_breaks_in_every_position()                  // "\rHa","ce", "/Ten","go", "a\r\n" + "\r\n" alone + "b" → ["Hace","Tengo a","b"], "b" paragraph
#[test] fn backslash_starts_a_paragraph()                   // "\\No ","sé" → paragraph true
#[test] fn underscore_shows_as_space()                      // "no_es" → "no es"
#[test] fn latin_text_and_utf8_both_decode()                // b"vu\xe9l" → "vuél"; "conocí" UTF-8 → "conocí"; b"\x80" → "€"; b"\x81" → ""
#[test] fn credits_headers_and_blank_tracks_are_not_sung() // text track with "@TSong","@TArtist","@KX", credits line at tick 0 before a note at 480, then sung text → title Some("Song"), artist Some("Artist"), credits == ["Sequenced by X"], lines only the sung ones; a second text track of "    " events is ignored
#[test] fn lyric_events_win_over_text_events()
#[test] fn the_text_track_with_most_text_wins()
#[test] fn no_lyrics_gives_empty()
#[test] fn line_at_and_reached_follow_the_tick()           // line_at(before first) None; at a later tick the right line; reached counts syllables ≤ tick
```

- [ ] **Step 2:** `cargo test -p fk-midi --test it lyrics::` → FAIL (missing types).
- [ ] **Step 3: Implement**; fuzz target builds `Lyrics::from_smf`; corpus prints.
- [ ] **Step 4:** PASS; corpus over a local collection prints sensible lines (read them; ledger anything surprising as a ruling).
- [ ] **Step 5: Commit** `feat(midi): lyrics extraction with text decoding`

### Task 2: Lyrics reach the snapshot (`fk-engine`)

**Files:**
- Modify: `crates/fk-engine/src/loader.rs` (`Loaded::Song` result becomes `Result<SongFile, LoadError>`, `pub struct SongFile { pub song: Arc<Song>, pub lyrics: Arc<Lyrics> }`), `conductor.rs`, `snapshot.rs` (`SongInfo` gains `title: Option<String>` and `lyrics: Arc<Lyrics>`)
- Test: `crates/fk-engine/tests/it/song.rs`

- [ ] **Step 1: Failing test** `open_song_carries_its_lyrics_and_title` (a file with `@T` header and lyric events → `snap.song.title == Some(..)`, `lyrics.lines.len() == 2`).
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5: Commit** `feat(engine): songs carry their lyrics`

### Task 3: `ui.lyrics_scale` (`fk-model`, `fk-app`)

**Files:**
- Modify: `crates/fk-model/src/config.rs` (`Ui::lyrics_scale: f32`, default 2.0, validate 1.0–4.0 with `clamp_finite`), `crates/fk-app/src/ui/settings/interface.rs` (a slider "Lyrics size on stage", 1.0–4.0, step 0.25, under Stage mode), locales, `docs/technical/persistence.md` (field table)
- Test: config test in `fk-model` (`lyrics_scale_is_validated`: 0.5 → 1.0 with a warning, NaN → 2.0), kittest in `ui_settings.rs` (`lyrics_size_slider_sends_config`)

- [ ] Steps: failing tests → implement → pass → commit `feat(app): lyrics size on stage setting`
- Strings: `settings-lyrics-scale` = `Lyrics size on stage` / `Tamaño de la letra en el escenario`.

### Task 4: Lyrics on screen (`fk-app`)

**Files:**
- Create: `crates/fk-app/src/ui/lyrics.rs` — `pub fn show(ui: &mut Ui, f: &Frame<'_>, scale: f32)`: nothing when there is no song, it is not in front, or its lyrics are empty; else the current line (`line_at(song_tick)`, the first line before it) with `reached` syllables in `theme::ACCENT` and the rest in `theme::TEXT`, then the next line in `theme::NEUTRAL_500`; a paragraph start shows an empty line before it. Font size 22 × `scale`.
- Modify: `ui/app.rs` (under the song panel, scale 1.0), `ui/stage.rs` (under the song row, `config.ui.lyrics_scale`), `ui/song.rs` (the song name label shows `title` when present, with a tooltip listing the artist and the credits), `ui.rs`
- Test: `crates/fk-app/tests/it/ui_lyrics.rs` (+ `mod`)

- [ ] **Step 1: Failing tests:**

```rust
#[test] fn the_current_and_next_lines_show()        // tick at line 2's first syllable → line 2 and 3 texts shown, line 1 not
#[test] fn before_the_first_line_it_shows_dimmed()  // tick 0, first syllable at 480 → line 1 and 2 shown
#[test] fn the_highlight_follows_the_tick_back()    // tick at line 3, then tick back at line 1 → line 1 shown again
#[test] fn no_lyrics_no_panel()                     // song without lyrics → no lyric label; style in front → none either
#[test] fn the_title_replaces_the_file_name()       // title "Song" → label "Song" shown, "Ballad" not
#[test] fn stage_shows_the_lyrics_large()           // stage mode + song in front → current line text present
```

(Labels are found by their text: each line is one label whose accessible text is the whole line.)

- [ ] **Step 2–4:** FAIL → implement → PASS; whole suite.
- [ ] **Step 5: Commit** `feat(app): lyrics on the main and stage screens`

### Task 5: Documentation

- `docs/user/songs.md` (a Lyrics section: what shows, how lines are read, credits in the tooltip, the stage size), `docs/user/settings.md` (the new slider), `docs/technical/architecture.md` (lyrics extraction rules), `docs/technical/testing.md` (corpus prints lyrics), README status line, spec "As built (plan 3.2)" notes for rulings.
- [ ] Run `docs-sync-checker`; commit `docs: lyrics`.
