# Phase 3 Plan 3.3: Songs Everywhere Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** MIDI songs are first-class: indexed and searched in the library beside styles, kept in registrations and setlists, and driven by their own bindable actions and keys.

**Architecture:** The library index keeps both kinds in one file table with a `kind` column; the browser filters by kind and opens songs through the existing `Command::OpenSong`. `Registration` and `SetlistEntry` gain an optional song path; the conductor captures and recalls it. New `ControlAction`s map to `SongRequest`s in the conductor.

**Tech Stack:** Rust 2024, rusqlite, egui 0.34, egui_kittest, serde.

**Spec:** `docs/superpowers/specs/2026-12-10-phase3-song-player-design.md` (§3.3).

> **As built:** see the spec's "As built (plan 3.3)" notes and the
> ledger rulings: the rename is a load-time migration in `fk-store` (not
> a serde alias), bar back/forward default to `J`/`K` (brackets need AltGr on some layouts), and
> a song entry whose file is gone is skipped but not greyed.

## Global Constraints

- English in code and docs; every new UI string in `en-US` and `es-ES` `main.ftl`.
- No brand names (rule 2); song and style file names from local collections never in commits, docs or tests.
- Config schema 3: `library.style_folders` → `library.folders`, the old name still read (rule 4: lenient loading).
- The library index is a cache: a layout change rebuilds it (version 2), losing no user data.
- Rule 10: a recalled or setlist song loads cued, never plays.
- Old registration and setlist files load unchanged (no song).
- Commit only with fmt, clippy and the whole suite green.

## Review Focus

1. **A configuration file written by the previous version** (`style_folders`, schema 2): the folders survive and the new song keys are added where free — `old_style_folders_load_as_folders` (Task 1), `schema_2_gains_the_song_keys` (Task 4).
2. **A folder mixing styles and MIDI files, and a MIDI file that fails to parse**: each indexed once with its kind; the failed one listed greyed, not hiding the others — `songs_and_styles_index_with_their_kind` (Task 2).
3. **A registration storing a song, recalled while another song plays**: the stored song loads cued; recalled while the style plays, the style keeps playing until the song is started — `recall_with_a_song_loads_it_cued` (Task 5).
4. **A setlist song entry whose file is gone**: greyed and skipped like a missing registration — `a_missing_song_entry_is_skipped` (Task 6).
5. **Freezing the style group**: a recalled registration with a song leaves the loaded song alone — `freeze_style_keeps_the_song` (Task 5).

---

### Task 1: `library.folders` (config schema 3)

**Files:** `crates/fk-model/src/config.rs` (rename the field with `#[serde(alias = "style_folders")]`, `SCHEMA_VERSION = 3`, warning field `library.folders`), every user of `style_folders` (`services.rs`, `ui/library.rs`, `ui/settings/library.rs`, `conductor.rs`), `docs/technical/persistence.md`.

- [ ] **Failing test** in `crates/fk-store/tests/it/` (config): `old_style_folders_load_as_folders` — a schema-2 file with `"library": {"style_folders": ["/a"]}` loads with `folders == ["/a"]`; saving writes `folders` and schema 3.
- [ ] Implement; PASS; commit `feat(model)!: one library folder list for styles and songs`.

### Task 2: Songs in the library index (`fk-library`)

**Files:** `index.rs` (one table `files` replacing `styles`: the old columns plus `kind INTEGER NOT NULL` (0 style, 1 song), `title TEXT`, `bars INTEGER`, `lyrics INTEGER NOT NULL DEFAULT 0`, `title_f TEXT NOT NULL DEFAULT ''`; `songs` keeps the styles' song titles with `REFERENCES files(id)`; `SCHEMA_VERSION = 2`), `scan.rs` (`SONG_EXTENSIONS = ["mid", "midi", "kar"]`; `scan(roots, limits: ScanLimits { style_bytes, song_bytes }, …)`; a song is parsed with `parse_smf`, `Song::from_smf`, `Lyrics::from_smf`: title, bars, first tempo in BPM, first meter, lyrics flag), `search.rs` (`Query.kind: Option<FileKind>`; a word matches name, folder or title; `StyleHit` gains `kind: FileKind`, `title: Option<String>`, `bars: Option<u32>`, `lyrics: bool`), `thread.rs` (`Rescan { roots, limits }`), `lib.rs` exports `FileKind { Style, Song }`, `ScanLimits`, `SONG_EXTENSIONS`.

- [ ] **Failing tests** (`crates/fk-library/tests/it/`):
  - `songs_and_styles_index_with_their_kind` (a folder with one style, one good song with a `@T` title and lyrics, one broken `.mid`: three rows; the song has its title, bars, lyrics; the broken one is `ok == false`)
  - `kind_filter_and_title_search` (`kind: Some(Song)` finds only songs; a word of the title finds the song)
  - `a_version_1_index_is_rebuilt`
- [ ] Implement; PASS (existing library tests pass with `kind` defaulting to styles); commit `feat(library): MIDI songs in the index`.

### Task 3: The browser shows songs (`fk-app`)

**Files:** `ui/library.rs` (a kind selector All / Styles / Songs with accessible names; song rows: a music-note icon, title or name, folder, bars, tempo, a lyrics mark; Enter or double-click on a song sends `Command::OpenSong(path)` and closes; on a song Space does nothing *(ruling: song preview deferred)*; an "Open a file…" button on the Songs kind sends `ServiceRequest::OpenSong`), `ui/header.rs` (the song button opens the browser on Songs instead of the dialog), `services.rs` (rescan limits), locales.

- [ ] **Failing kittests** (`tests/it/ui_library.rs`): `songs_kind_filters_the_query` (clicking "Songs" sends a search with `kind == Some(Song)`), `enter_on_a_song_opens_it` (a song hit selected + Enter → `Command::OpenSong`), `header_song_button_opens_the_library_on_songs` (replaces the old dialog test; the browser opens with Songs selected), `open_a_file_asks_for_a_song`.
- [ ] Implement; PASS; commit `feat(app): songs in the library browser`.

### Task 4: Song actions and keys (`fk-model`, `fk-engine`, `fk-store`)

**Files:** `control.rs` (actions `SongPlayPause`, `SongStop`, `SongBarBack`, `SongBarForward`, `SongTempoUp`, `SongTempoDown`, `OpenSongs`; `request` → `None`; default keys `Home` stop, `BracketLeft` bar back, `BracketRight` bar forward, `M` open songs; `shortcut_schema` 3 for these), the action names in the bindings editor and locales, `conductor.rs` (each song action sends its `SongRequest`, tempo ±1 % clamped, PlayPause puts the song in front), the UI (`OpenSongs` opens the browser on Songs).

- [ ] **Failing tests:** `song_actions_drive_the_song` (engine conductor: each action → song telemetry/state change), `schema_2_gains_the_song_keys` (fk-store), kittest `m_opens_the_library_on_songs`, and the bindings editor lists the new actions (`song_actions_are_bindable`).
- [ ] Implement; PASS; commit `feat: song actions and keys`.

### Task 5: Registrations hold the song (`fk-model`, `fk-engine`)

**Files:** `registration.rs` (`song: Option<String>`, `song_tempo_ratio: u16` (100; 25..=400 in `sanitize`), `song_mutes: u16`, `song_solos: u16`), `conductor.rs` (store: with the song in front, the song path, ratio, mutes and solos; else `None`. Recall: unless the Style group is frozen, a registration with a song loads it (`OpenSong` path, then the stored ratio, mutes and solos once loaded) and puts it in front; without one, the style comes to the front unless a song plays).

- [ ] **Failing tests** (engine `song.rs` conductor module): `store_keeps_the_song_in_front`, `recall_with_a_song_loads_it_cued` (stopped, in front, ratio restored), `recall_without_a_song_brings_the_style_front`, `freeze_style_keeps_the_song`; model: `old_registration_has_no_song` (serde of a file without the fields).
- [ ] Implement; PASS; commit `feat: registrations keep the song`.

### Task 6: Setlist song entries (`fk-model`, `fk-engine`, `fk-app`)

**Files:** `setlist.rs` (`song: Option<String>`), conductor setlist navigation (a song entry loads that song cued and in front; a missing file → greyed and skipped; availability computed off the conductor's existing check), the setlist editor ("Add the current song", rows show the song's file stem), the stage list (song name), locales.

- [ ] **Failing tests:** `a_song_entry_loads_the_song`, `a_missing_song_entry_is_skipped` (engine), kittest `add_the_current_song` (editor sends the edit with `song` set).
- [ ] Implement; PASS; commit `feat: songs in setlists`.

### Task 7: Documentation

`docs/user/library.md` (songs, the kind filter, opening a file), `songs.md`, `registrations.md`, `setlists.md`, `getting-started.md` (keys table), `settings.md` (library folders hold both), `docs/technical/architecture.md` (index layout, actions), `persistence.md`, README (Phase 3 done when this merges), the spec's "As built (plan 3.3)" notes and roadmap row. Run `docs-sync-checker`; commit `docs: songs everywhere`.
