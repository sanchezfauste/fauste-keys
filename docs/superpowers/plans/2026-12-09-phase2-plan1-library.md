# Phase 2 Plan 1: Library Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Find any style of a collection of tens of thousands by name, folder or song title in a library browser, mark favourites, preview a style over a held chord and load it, replacing the style file dialog.

**Architecture:** `fk-style` reads the song titles of the `FNRc` chunk. A new crate `fk-library` keeps a SQLite cache of every style file under the configured folders, filled by an incremental scanner on its own thread and queried by the same thread; the UI sends requests and reads the last published view. Favourites are user data in `fk-store`. The conductor gains preview (a held chord set by command) and opening a style at a song's tempo; `fk-app` adds the browser window and the Library settings page.

**Tech Stack:** Rust 2024, `rusqlite` 0.43 (feature `bundled`), `crossbeam-channel`, `arc-swap`, egui, `egui_kittest`, `tempfile`.

**Spec:** `docs/superpowers/specs/2026-12-09-phase2-stage-ready-design.md` §2.1, under `docs/superpowers/specs/2026-12-08-fauste-keys-design.md`.

## Global Constraints

- All code, comments, docs and commits in English; UI strings are Fluent messages written in `en-US` and `es-ES` with each change (rule 1).
- No keyboard, instrument or music-software brand or product name anywhere, and no vendor marketing name for a feature (rules 2, 3). Format markers as they appear in the bytes (`FNRc`, `FNRP`, `Mnam`, `Gnam`, `Kwd1`, `Kwd2`) are allowed.
- Every user-changeable value is a `Config` field with a default, a range in `Config::validate` and lenient loading (rule 4).
- `unwrap`, `expect`, `panic` denied outside tests; `fk-style` and `fk-model` deny `clippy::indexing_slicing`; `fk-library` is `forbid(unsafe_code)` and denies `clippy::indexing_slicing` too.
- The UI never blocks: no scanning, searching, file loading or dialogs on the UI thread (rule 8).
- Untrusted input (style files, the database file, `favourites.json`) degrades to "not available" with a log line; parsers are total and fuzzed (rule 9).
- Nothing plays by itself: preview starts only on the user's request and never after a restart (rule 10).
- The index is a cache: losing or rebuilding it never loses user data.
- Dependency direction: `fk-app → fk-library → {fk-style, fk-model}`; `fk-library` never depends on `fk-engine`.
- Commits pass `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; `cargo deny check` after adding `rusqlite`.

## Review Focus

1. **A style folder that disappears or becomes unreadable mid-scan** (USB disk unplugged): the scan ends with the files it read, logs once, and the browser keeps answering from the index. Test: `scan::a_vanished_folder_keeps_the_index` (Task 3).
2. **A damaged or foreign `library.sqlite`** (truncated, another program's database, a newer schema): opening deletes and rebuilds it, never fails the app. Test: `index::a_damaged_database_is_rebuilt` (Task 3).
3. **Search text with SQL wildcards or quotes** (`100%`, `o'clock`, `_`): matches literally, never errors. Test: `search::wildcards_match_literally` (Task 3).
4. **Preview pressed while a style is running, or a style loaded during preview**: preview is refused while running; loading ends the preview without a stuck chord or a restored old style. Tests: `conductor::preview_is_refused_while_running`, `conductor::loading_during_preview_keeps_the_new_style` (Task 5).
5. **Thousands of results and typing fast**: the UI shows the newest answer only (sequence numbers) and the library thread drops superseded searches. Test: `thread::only_the_newest_search_is_answered` (Task 4).

---

### Task 1: Song titles from the `FNRc` chunk

**Files:**
- Create: `crates/fk-style/src/mdb.rs`
- Modify: `crates/fk-style/src/lib.rs`, `crates/fk-style/src/casm.rs` (make `chunk_at`, `track_end`, `find` `pub(crate)`), `fuzz/fuzz_targets/style.rs` (also call `parse_mdb`)
- Test: `crates/fk-style/tests/it/mdb.rs` (+ `mod mdb;` in `tests/it/main.rs`)

**Interfaces:**
- Produces: `pub struct SongEntry { pub title: String, pub genre: String, pub keywords: [String; 2], pub tempo_bpm: Option<f32>, pub time_signature: Option<(u8, u8)> }` (`Clone, Debug, PartialEq`) and `pub fn parse_mdb(bytes: &[u8]) -> Vec<SongEntry>`.

- [ ] **Step 1: Write the failing tests**

Build records with a helper in the test file: `record(tempo_us: u32, beats: u8, unit: u8, fields: &[(&[u8; 4], &[u8])]) -> Vec<u8>` (`FNRP`, big-endian length, 3 tempo bytes, beats, unit, then each field as tag, big-endian length, text), and wrap them with `support::style(&support::head(), &[(*b"FNRc", body)])`.

```rust
#[test]
fn reads_titles_genres_keywords_tempo_and_meter() {
    let body = [
        record(500_000, 4, 4, &[(b"Mnam", b"Blue Night   "), (b"Gnam", b"Jazz"), (b"Kwd1", b"slow"), (b"Kwd2", b"")]),
        record(400_000, 3, 4, &[(b"Mnam", b"Waltz\0\0"), (b"Gnam", b"Ballroom")]),
    ].concat();
    let songs = parse_mdb(&support::style(&support::head(), &[(*b"FNRc", body)]));
    assert_eq!(songs.len(), 2);
    assert_eq!(songs[0].title, "Blue Night");
    assert_eq!(songs[0].genre, "Jazz");
    assert_eq!(songs[0].keywords, ["slow".to_owned(), String::new()]);
    assert_eq!(songs[0].tempo_bpm, Some(120.0));
    assert_eq!(songs[0].time_signature, Some((4, 4)));
    assert_eq!(songs[1].title, "Waltz");
    assert_eq!(songs[1].time_signature, Some((3, 4)));
}

#[test]
fn latin1_titles_and_no_chunk() {
    let body = record(500_000, 4, 4, &[(b"Mnam", b"Caf\xe9")]);
    assert_eq!(parse_mdb(&support::style(&support::head(), &[(*b"FNRc", body)]))[0].title, "Café");
    assert!(parse_mdb(&support::style(&support::head(), &[])).is_empty());
}

#[test]
fn bad_lengths_keep_what_was_read() {
    let mut body = record(500_000, 4, 4, &[(b"Mnam", b"One")]);
    body.extend(b"FNRP\xff\xff\xff\xff\x07");
    let songs = parse_mdb(&support::style(&support::head(), &[(*b"FNRc", body)]));
    assert_eq!(songs.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["One"]);
    // Tempo 0 and meter 0 are unknown, not a division by zero.
    let zero = record(0, 0, 0, &[(b"Mnam", b"Z")]);
    let s = &parse_mdb(&support::style(&support::head(), &[(*b"FNRc", zero)]))[0];
    assert_eq!((s.tempo_bpm, s.time_signature), (None, None));
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p fk-style --test it mdb::`
Expected: compile error, `parse_mdb` not found.

- [ ] **Step 3: Implement `parse_mdb` in `crates/fk-style/src/mdb.rs`**

Walk the top-level chunks from `track_end` with `chunk_at` until `FNRc`; when the walk meets an unknown tag first, look for `FNRc` with `find` from the track end to the file end. Inside, read `FNRP` records while they fit; in each, fields are tag + length + bytes from offset 5; unknown tags are skipped. Text: Latin-1 (each byte to the `char` of the same value), trimmed of spaces and NULs. `tempo_bpm = 60_000_000 / µs` when µs > 0; `time_signature` when both bytes are non-zero. A field or record whose length passes the data ends the parse with what was read. Export `SongEntry` and `parse_mdb` from `lib.rs`. Add `let _ = fk_style::parse_mdb(data);` to the `style` fuzz target.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p fk-style --test it mdb::`
Expected: 3 passed.

- [ ] **Step 5: Corpus check**

Run: `FK_TEST_STYLES=~/Styles cargo test --release -p fk-style --test it corpus:: -- --ignored --nocapture`
Expected: passes as before. Extend `corpus.rs` to also call `parse_mdb` on every file and print the count of songs. The reference collection gives about 62 800.

- [ ] **Step 6: Commit**

`feat(style): read song titles from the FNRc chunk`. Also update `docs/technical/architecture.md` (`fk-style` row: `MDB` song titles) and the main spec line "`OTSc` and `MDB ` are parsed in Phase 5 … and Phase 2" to name the chunk as it appears in the bytes: `FNRc`.

---

### Task 2: Library settings, the `OpenLibrary` action

**Files:**
- Modify: `crates/fk-model/src/config.rs` (new `LibraryConfig`), `crates/fk-model/src/control.rs` (`ControlAction::OpenLibrary`, default shortcut `"L"`), `crates/fk-store/src/lenient.rs` (load `library` leniently), `crates/fk-app/locales/*/main.ftl` (action name)
- Test: `crates/fk-model/tests/it/config.rs`, `crates/fk-store/tests/it/` (the existing lenient-config test file), `crates/fk-model/tests/it/control.rs`

**Interfaces:**
- Produces: `Config.library: LibraryConfig { pub style_folders: Vec<String>, pub max_results: u32 }`, `#[serde(default)]`. The defaults are `[]` and `500`. Ranges: `max_results` 10..=5000 and at most 64 folders, with extra folders dropped with a warning. `ControlAction::OpenLibrary`.

- [ ] **Step 1: Failing tests**

`config::library_defaults_and_ranges`: the default config has no folders and 500 results. `max_results: 3` validates to 10 with a warning, and 70 folders validate to 64 with a warning. A lenient load of `{"library": {"max_results": "x", "style_folders": ["/a"]}}` keeps `/a`, uses 500 and warns once. `control::open_library_has_a_default_key`: `default_shortcuts()` maps `"L"` to `OpenLibrary`, and no two default shortcuts share a key.

- [ ] **Step 2: Run them; expect compile errors**

- [ ] **Step 3: Implement**

Follow the pattern the existing sections use for `Config::validate` and `config_from_value`. Every `match` on `ControlAction` gains the arm. The conductor's arm is added in Task 5; until then, add a no-op arm in `conductor.rs`. Add the Fluent name `action-open-library` = "Open the library" / "Abrir la biblioteca".

- [ ] **Step 4: Run** `cargo test -p fk-model -p fk-store` and expect it to pass.

- [ ] **Step 5: Commit**

`feat(model): library settings and the open-library action`. Also update `docs/technical/persistence.md`: add the `library.*` rows to the config table.

---

### Task 3: `fk-library`: the index, the scanner and the search

**Files:**
- Create: `crates/fk-library/Cargo.toml` (`license.workspace = true`; deps `fk-style`, `fk-model`, `rusqlite = { version = "0.43", features = ["bundled"] }`, `tracing`; dev `tempfile`, `fk-midi` with `testing`), `crates/fk-library/src/lib.rs`, `crates/fk-library/src/index.rs` (open, schema, rebuild), `crates/fk-library/src/scan.rs`, `crates/fk-library/src/search.rs`, `crates/fk-library/src/fold.rs`
- Modify: root `Cargo.toml` (`fk-library` in `[workspace.dependencies]`, `rusqlite` pinned), `release-please-config.json` (`extra-files`)
- Test: `crates/fk-library/tests/it/{main,support,fold,index,scan,search}.rs`

**Interfaces:**
- Consumes: `fk_style::{parse_style, parse_mdb, SongEntry, Generation}`.
- Produces:
  - `pub fn fold(s: &str) -> String`: lowercase; Latin-1 letters with accents fold to their ASCII base (`é→e`, `ñ→n`, `ü→u`, `ß→ss`, `æ→ae`, `ø→o`); every run of characters that are neither letters nor digits becomes one space; trimmed.
  - `pub struct Index` with `pub fn open(path: &Path) -> Index`, which never fails. A file that does not open, is not a SQLite database, or has a `user_version` other than `SCHEMA_VERSION` (1) is deleted and created again, with a `tracing::warn!`. If even that fails it falls back to an in-memory database.
  - `pub struct ScanProgress { pub done: usize, pub total: usize, pub failed: usize }`; `pub struct ScanReport { pub added: usize, pub updated: usize, pub removed: usize, pub failed: usize, pub cancelled: bool }`.
  - `impl Index { pub fn scan(&mut self, roots: &[PathBuf], max_bytes: usize, cancel: &AtomicBool, progress: &mut dyn FnMut(ScanProgress)) -> ScanReport }`.
  - `pub struct Query { pub text: String, pub folder: Option<String>, pub favourites: Option<Vec<String>>, pub limit: usize }` (`favourites: Some(paths)` keeps only those paths).
  - `pub struct StyleHit { pub path: PathBuf, pub name: String, pub folder: String, pub tempo_bpm: Option<f32>, pub time_signature: Option<(u8, u8)>, pub ok: bool, pub error: Option<String>, pub song: Option<SongHit> }`; `pub struct SongHit { pub title: String, pub genre: String, pub tempo_bpm: Option<f32> }`.
  - `impl Index { pub fn search(&self, q: &Query) -> Vec<StyleHit>; pub fn folders(&self) -> Vec<String>; pub fn count(&self) -> usize }`.
  - `pub const STYLE_EXTENSIONS: [&str; 6] = ["sty", "prs", "sst", "bcs", "pst", "pcs"]`.

Schema (`user_version = 1`):

```sql
CREATE TABLE styles (id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, root TEXT NOT NULL,
  folder TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  ok INTEGER NOT NULL, error TEXT, tempo REAL, beats INTEGER, unit INTEGER,
  name_f TEXT NOT NULL, folder_f TEXT NOT NULL);
CREATE TABLE songs (style_id INTEGER NOT NULL REFERENCES styles(id) ON DELETE CASCADE,
  title TEXT NOT NULL, genre TEXT NOT NULL, tempo REAL, text_f TEXT NOT NULL);
CREATE INDEX songs_style ON songs(style_id);
```

`folder` is the first path component under its root, or `""` for files at the root. `name` is the file stem. `text_f` folds title, genre and both keywords joined by spaces.

- [ ] **Step 1: Failing tests** (in `support.rs`, a `style_file(tempo_us, songs: &[(&str, &str)]) -> Vec<u8>` built with `fk_midi::testing::SmfWriter`, as in `fk-engine`'s `support::style_file`, plus an `FNRc` chunk)

```rust
// fold.rs
assert_eq!(fold("  Café  Olé! "), "cafe ole");
assert_eq!(fold("Straße_100%"), "strasse 100");

// index.rs
#[test] fn a_damaged_database_is_rebuilt()   // write b"not a database", open, count() == 0, scan works
#[test] fn a_newer_schema_is_rebuilt()       // PRAGMA user_version = 9 on a valid file → rebuilt, count() == 0

// scan.rs
#[test] fn scans_style_extensions_case_insensitively()  // a.STY, b.prs, c.txt, d.zip → count() == 2
#[test] fn rescans_only_changed_files()      // second scan: added 0, updated 0; touch one file (new mtime, other size) → updated 1
#[test] fn removed_files_leave_the_index()   // delete one → removed 1, count() drops
#[test] fn a_bad_file_is_indexed_as_failed() // garbage bytes → hit.ok == false, hit.error.is_some()
#[test] fn a_vanished_folder_keeps_the_index() // scan root A then scan [A, missing] → A's styles stay, no panic
#[test] fn cancel_stops_early()              // cancel set before → report.cancelled, nothing removed
#[test] fn progress_reaches_the_total()      // last progress done == total == files

// search.rs
#[test] fn every_word_must_match_name_or_folder()
#[test] fn song_titles_find_their_style()    // "blue night" finds the style whose FNRc has "Blue Night"; hit.song.title == "Blue Night"
#[test] fn order_prefix_then_contains_then_song()
#[test] fn accents_and_case_are_ignored()   // "cafe" finds "Café Bossa"
#[test] fn wildcards_match_literally()      // "100%" finds only "100% Rock"; "o'clock", "_" do not error
#[test] fn folder_and_favourites_filter()
#[test] fn limit_is_respected()
#[test] fn empty_query_lists_by_name()
```

- [ ] **Step 2: Run them; expect compile errors** with `cargo test -p fk-library`.

- [ ] **Step 3: Implement `fold.rs`, `index.rs`, `scan.rs` and `search.rs`**

- **Scan.** Walk with `std::fs::read_dir` recursively, without following symbolic links. An unreadable directory is logged once per scan and skipped. Compare `(size, mtime as unix seconds)` with the stored row. Read files up to `max_bytes` (the `limits.max_style_file_bytes` value, which the caller passes). Store `parse_style` and `parse_mdb` results, writing in transactions of 500 files. Delete rows under the scanned roots whose files were not seen; rows under roots no longer listed are deleted too. Rows under a root that cannot be read at all are kept. Report progress at most every 100 files and at the end.
- **Search.** Fold the query and split it into words. Match each word with `instr(name_f || ' ' || folder_f, ?) > 0` OR an `EXISTS` over `songs.text_f`, so nothing goes through `LIKE`. Order by: name begins with the first folded word (0), name holds every word (1), folder matches (2), song matches (3), then `name`. *(As built, after the final review.)* For the hit's `song`, take the first song whose `text_f` holds every word.

- [ ] **Step 4: Run** `cargo test -p fk-library`; expect every test to pass. Then run `cargo deny check`; expect it to pass (libsqlite3-sys is MIT, SQLite is public domain; if `deny` asks, add the exact SPDX id it reports to the allow list with a comment).

- [ ] **Step 5: Measure on the reference collection**

Add an ignored test `corpus::index_the_collection`. It is driven by `FK_TEST_STYLES` and prints the scan time, `count()`, and the time of searches for `"swing"`, `"blue"` and `"a"`. Run it with `cargo test --release -p fk-library --test it corpus:: -- --ignored --nocapture`.
Expected: the first scan takes under 60 s, a rescan with nothing changed under 5 s, and each search under 200 ms. Ledger the real numbers. If a search is slower, add a ruling. Do not reach for FTS in this plan.

- [ ] **Step 6: Commit**

`feat(library): index and search the style collection`. Also update: `CLAUDE.md` (crates table: `crates/fk-library`; Commands: the corpus line), `docs/technical/architecture.md` (`fk-library` row and a "Library" section: schema, scan, search order), `docs/technical/testing.md` (the corpus test).

---

### Task 4: The library thread

**Files:**
- Create: `crates/fk-library/src/thread.rs`
- Test: `crates/fk-library/tests/it/thread.rs`

**Interfaces:**
- Produces:
  - `pub enum LibraryRequest { Rescan { roots: Vec<PathBuf>, max_bytes: usize }, Search { seq: u64, query: Query }, Shutdown }`.
  - `pub struct LibraryView { pub scanning: Option<ScanProgress>, pub count: usize, pub failed: usize, pub folders: Vec<String>, pub results: Arc<[StyleHit]>, pub results_seq: u64, pub last_scan: Option<ScanReport> }` (`Clone, Debug, Default`).
  - `pub struct LibraryHandle { pub requests: Sender<LibraryRequest>, pub view: Arc<ArcSwap<LibraryView>> }`, with `pub fn spawn_library(db: PathBuf) -> io::Result<(LibraryHandle, JoinHandle<()>)>`. The thread is named `fk-library`.

- [ ] **Step 1: Failing tests**

`thread::rescan_publishes_progress_and_count`: after a `Rescan` of a temporary folder with 3 styles, the view eventually shows `count == 3` and `scanning == None`. Poll with a deadline of 10 s and no fixed sleeps longer than 10 ms.
`thread::only_the_newest_search_is_answered`: send `Search` with seq 1, 2 and 3 back to back. The view's `results_seq` ends at 3 and never shows 2 after it has shown 3.
`thread::a_rescan_cancels_the_running_one`: a second `Rescan` sent during a scan of 2 000 tiny files ends with one finished report that covers the second root list.
`thread::shutdown_ends_the_thread`: the `JoinHandle` joins within 2 s.

- [ ] **Step 2: Run them; expect compile errors**

- [ ] **Step 3: Implement**

The thread owns the `Index`. Drain the channel before each job: keep the last `Search` and the last `Rescan`, and let `Shutdown` win. A scan runs in steps of 100 files. Between steps it drains requests: a `Search` is answered from the index as it stands, and a new `Rescan` sets the cancel flag and starts again. Publish the view after each step and after each answer.

- [ ] **Step 4: Run** `cargo test -p fk-library thread::`; expect it to pass.

- [ ] **Step 5: Commit** `feat(library): a thread that scans and answers searches`

---

### Task 5: Preview, opening at a song's tempo, the library actions in the conductor

**Files:**
- Modify: `crates/fk-engine/src/command.rs` (`RenderCommand::SetChord(Option<Chord>)`), `crates/fk-engine/src/render.rs` (apply it: set the keyboard's chord, then `chord_news`), `crates/fk-engine/src/keyboard.rs` (`pub fn set_chord(&mut self, c: Option<Chord>) -> bool`, true when it changed), `crates/fk-engine/src/conductor.rs`, `crates/fk-engine/src/snapshot.rs`
- Test: `crates/fk-engine/tests/it/render.rs`, `crates/fk-engine/tests/it/conductor.rs`

**Interfaces:**
- Consumes: `ControlAction::OpenLibrary` (Task 2).
- Produces:
  - `Command::Preview(Option<PathBuf>)`, `Command::OpenStyleAt { path: PathBuf, tempo: u32 }` (tempo is BPM × 100), and `Command::AddLibraryFolder(PathBuf)`; *(as built)* `Command::RemoveLibraryFolder(PathBuf)`, with `SetConfig` keeping `library.style_folders` (conductor-owned).
  - `AppSnapshot.preview: Option<PathBuf>`: the style being previewed, set once it has loaded.
  - `AppSnapshot.open_library: u64`, which grows each time `ControlAction::OpenLibrary` runs.

Behaviour:
- **Starting a preview.** `Preview(Some(p))` while the transport is running and no preview is active is ignored with a `tracing::info!`. Otherwise:
  - Remember the current style path, but only if no preview is active.
  - Load `p` the way `OpenStyle` does.
  - When it loads, send `LoadStyle`, then `SetChord(Some(C major))`, then `Transport(StartStop)`. C major is `Chord` root 0 and type major.
- **Ending a preview.** `Preview(None)` sends `Transport(Panic)`, then `SetChord(None)`, then reloads the remembered style if there was one *(as built: and sets back its tempo and Main variation; a preview that fails to load ends the same way)*.
- **Loading during a preview.** `OpenStyle` or `OpenStyleAt` during a preview first ends it as above, but without reloading the old style.
- **Opening at a tempo.** `OpenStyleAt` loads the style and sends `Transport(SetTempo(tempo))` right after its `LoadStyle`.
- **Adding a folder.** `AddLibraryFolder(p)` adds `p` to `config.library.style_folders` if it is not already there, and bumps the config revision.

- [ ] **Step 1: Failing tests**

- `render::set_chord_is_followed_without_keys`: a style plays Main A, `SetChord(Some(C major))` is sent, and the event log shows the bass note transposed to C.
- `conductor::preview_plays_and_restores`: open style A, preview B, wait for the snapshot. Expect `preview == Some(B)`, a running transport and chord C. Send `Preview(None)`: the transport stops and A is loaded again.
- `conductor::preview_is_refused_while_running`
- `conductor::loading_during_preview_keeps_the_new_style`: preview B, then `OpenStyle(C)`. Expect C loaded, `preview == None`, no chord and a stopped transport.
- `conductor::open_style_at_sets_the_song_tempo`: `OpenStyleAt { tempo: 9000 }` gives a snapshot tempo of 9000.
- `conductor::open_library_action_counts`
- `conductor::add_library_folder_once`: adding the same folder twice leaves one entry, and `config_revision` grows once.

Use the conductor tests' existing helpers (`support::style_file`, the offline audio device).

- [ ] **Step 2: Run them; expect them to fail**

- [ ] **Step 3: Implement as described above**

`Keyboard::set_chord` is real-time safe (an assignment). Have the `rt-safety-reviewer` agent check the diff of `render.rs` and `keyboard.rs`.

- [ ] **Step 4: Run** `cargo test -p fk-engine`; expect it to pass.

- [ ] **Step 5: Commit**

`feat(engine): preview a style and open one at a song's tempo`. Also update `docs/technical/architecture.md` (the conductor commands and snapshot fields).

---

### Task 6: Favourites and the app's library wiring

**Files:**
- Create: `crates/fk-store/src/favourites_io.rs`
- Modify:
  - `crates/fk-store/src/lib.rs` and `crates/fk-store/src/paths.rs` (`favourites_file()`, `library_file()`)
  - `crates/fk-app/src/session.rs` (spawn the library thread; `Dialogs::pick_folder`; `ServiceRequest::{AddLibraryFolder, ToggleFavourite(String)}`)
  - `crates/fk-app/src/services.rs`, `crates/fk-app/src/dialogs.rs`, and `crates/fk-app/Cargo.toml` (`fk-library`)
- Test: `crates/fk-store/tests/it/favourites_io.rs`, `crates/fk-app/tests/it/` (the existing session or services test file)

**Interfaces:**
- Consumes: `spawn_library`, `LibraryHandle`, `LibraryRequest` (Task 4); `Command::AddLibraryFolder` (Task 5).
- Produces:
  - `pub fn load_favourites(path: &Path, backups: usize) -> (Vec<String>, Vec<String>)`, returning the paths and the warnings. It behaves like `load_sound_map`: a missing file gives the newest backup, and a damaged file is set aside.
  - `pub fn save_favourites(path: &Path, list: &[String], backups: usize) -> io::Result<()>`. The JSON is `{"schema_version": 1, "paths": [...]}`.
  - The session exposes `library: LibraryHandle` and `favourites: Arc<ArcSwap<Vec<String>>>` to the UI frame.

Behaviour:
- **At start.** Once the audio has started, the session sends a `Rescan` with `config.library.style_folders` and `limits.max_style_file_bytes`.
- **When folders change.** On every round the services thread compares `snapshot.config.library.style_folders` with the folders it last scanned, and sends a `Rescan` when they differ.
- **Favourites.** `ToggleFavourite(path)` adds the path or removes it, publishes the list and saves it.
- **Adding a folder.** `AddLibraryFolder` opens the folder dialog on the dialogs thread and sends `Command::AddLibraryFolder`.

- [ ] **Step 1: Failing tests**

- `favourites_io::round_trip_and_damaged_file`: a save then a load gives the same list. A file holding `[1, 2]` loads as empty, with one warning, and is set aside.
- In the app tests: with `FakeDialogs` returning a folder, `AddLibraryFolder` adds it to the snapshot's config, and the library view's `count` grows after the rescan, polled with a deadline. `ToggleFavourite` twice leaves the list empty, and the file on disk agrees.

- [ ] **Step 2: Run them; expect them to fail**

- [ ] **Step 3: Implement as described above**

- [ ] **Step 4: Run** `cargo test -p fk-store -p fk-app`; expect it to pass.

- [ ] **Step 5: Commit**

`feat(app): run the library and keep favourites`. Also update `docs/technical/persistence.md` (`favourites.json` and `library.sqlite` as a cache) and `docs/technical/architecture.md` (threads: `fk-library`).

---

### Task 7: The library browser and the Library settings page

**Files:**
- Create: `crates/fk-app/src/ui/library.rs`, `crates/fk-app/src/ui/settings/library.rs`
- Modify:
  - `crates/fk-app/src/ui/header.rs`: the style button opens the browser instead of the dialog.
  - `crates/fk-app/src/ui/shortcuts.rs`: shortcuts are suspended while the browser is open.
  - `crates/fk-app/src/ui/app.rs`: open the browser when `snapshot.open_library` grows; draw it.
  - `crates/fk-app/src/ui/settings/mod.rs` (or the page list).
  - `crates/fk-app/locales/en-US/main.ftl`, `crates/fk-app/locales/es-ES/main.ftl`.
- Test: `crates/fk-app/tests/it/ui_library.rs` (egui_kittest), plus a `mod` line.

**Interfaces:**
- Consumes: `LibraryHandle`, `LibraryView`, `Query`, `StyleHit` (Tasks 3–4); `Command::{OpenStyle, OpenStyleAt, Preview}` and `snapshot.preview` (Task 5); `ServiceRequest::{ToggleFavourite, AddLibraryFolder, OpenStyle}` and `favourites` (Task 6).

Browser behaviour (spec §2.1 "Library browser"):
- **Window.** A modal window holding:
  - the search field, focused when the window opens;
  - an "All / Favourites" toggle;
  - a folder combo box listing `view.folders`;
  - the results table: star, name, folder, tempo, meter, and a song column showing "title (genre)" when a song matched;
  - a status line: "N styles", "Indexing done/total" while scanning, and "N could not be read".
- **Searching.** Every change of the text or a filter sends a `Search` with the next sequence number and `limit = config.library.max_results`. The table shows `view.results` only once `results_seq` matches the last number sent.
- **Keys.** ↑/↓ move the selection. Enter loads: `OpenStyleAt` with the song's tempo when the row matched a song that has a tempo, `OpenStyle` otherwise; then the window closes. Space toggles preview of the selected row: `Preview(Some)` or `Preview(None)`. `Ctrl+D` toggles the favourite. Esc closes the window and sends `Preview(None)` if a preview is on. Double-click loads.
- **Display.** Failed rows are greyed and their error shows on hover. The row being previewed shows a play mark.
- **Other entry points.** An "Open file…" button sends `ServiceRequest::OpenStyle`, which is the old dialog.
- **Empty states.**
  - With no folders, the window says so and offers "Add a folder…", which sends `ServiceRequest::AddLibraryFolder`.
  - With folders but no results, it says "No style matches".

Settings › Library: the list of folders, each with a Remove button, which sends `Command::RemoveLibraryFolder` (the folders are conductor-owned: `SetConfig` keeps them; see the Task 5 ruling). It also has "Add a folder…", "Rescan" (a `LibraryRequest::Rescan` with the current folders) and the status line.

New Fluent messages, each in `en-US` and `es-ES`:
- `library-title`
- `library-search`
- `library-all`
- `library-favourites`
- `library-all-folders`
- `library-col-name`
- `library-col-folder`
- `library-col-tempo`
- `library-col-meter`
- `library-col-song`
- `library-count`, with `$count`
- `library-indexing`, with `$done` and `$total`
- `library-failed`, with `$count`
- `library-no-folders`
- `library-add-folder`
- `library-no-match`
- `library-open-file`
- `settings-library`
- `library-rescan`
- `library-remove-folder`

- [ ] **Step 1: Failing UI tests (egui_kittest, with the existing harness of `ui_settings.rs`)**

- `ui_library::style_button_opens_the_browser`.
- `ui_library::typing_sends_a_search_with_a_new_seq`: the fake library handle records requests.
- `ui_library::enter_on_a_song_row_opens_at_its_tempo`: the conductor receives `OpenStyleAt { tempo: 9000 }` for a hit whose song tempo is 90.
- `ui_library::space_previews_and_esc_stops`: `Preview(Some)`, then `Preview(None)` on Esc.
- `ui_library::shortcuts_are_suspended_while_open`: Space does not send `Control(StartStop)`.
- `ui_library::no_folders_offers_to_add_one`.
- `ui_library::stale_results_are_not_shown`: a view with `results_seq` 1 while 2 was sent shows the old rows, not a mix.
- `ui_settings::library_page_removes_a_folder`.

- [ ] **Step 2: Run them; expect them to fail**

- [ ] **Step 3: Implement**

The browser state lives in the UI state struct and holds: open, text, folder, favourites only, selected row, last sequence number sent, and preview path. Every string goes through Fluent.

- [ ] **Step 4: Run** `cargo test -p fk-app`; expect it to pass. Then run the app for real: `FAUSTE_KEYS_HOME=$(mktemp -d) cargo run -p fk-app`. Add `~/Styles` under Settings › Library, wait for indexing, search "swing", then preview one result and load another. Take a screenshot for the PR. Do not start audio playback on the maintainer's machine unasked: preview with the Null audio backend if one can be chosen, or else skip the preview step and say so.

- [ ] **Step 5: Commit**

`feat(app): the library browser`. Also update:
- `docs/user/` (a "Library" page: adding folders, search, song titles, favourites, preview, shortcuts);
- `docs/user/settings.md` (Library page);
- `README.md` (feature list);
- the main spec line "Phase 2 replaces it with the library browser" (now done).

---

## Finish

Run the `docs-sync-checker` agent and fix what it finds. Run the final whole-branch review on the most capable model. Then open one PR per the CLAUDE.md flow, wait for CI on all three OSes and merge.
