# Phase 2 "Stage ready": design

Extends the binding design
([`2026-12-08-fauste-keys-design.md`](2026-12-08-fauste-keys-design.md),
§3.6, §5 and the Phase 2 row of the phase table). Where the two differ,
this document is the newer word for Phase 2.

## Intent

A full gig without touching the mouse: the player finds a style in a
collection of tens of thousands, stores the setup of each song as a
registration, orders the songs of the night in a setlist and walks it with
pedals and a cheap MIDI controller, reading a screen made for a stage.

**Acceptance (spec phase table):** a 10-song setlist played start to end
using pedals and a cheap MIDI controller only.

The maintainer handed the how to the builder ("adelante") without a
question round; every decision below not already in the main spec is the
builder's call, marked *(call)*, for the maintainer to correct.

## Goals, non-goals, anti-goals

- **Goals:** find any style in the reference collection (about 28 000 style
  files, 8 800 of them carrying 62 800 song-title records) in under a
  second, by name, folder or song title; one-press recall of a whole setup;
  a setlist driven by pedals; a stage screen readable from a metre away;
  every action bindable to a MIDI control or a computer key.
- **Non-goals:** MIDI songs in the library and in setlists (Phase 3); sound
  quality, new sound libraries (Phase 4, decided 2026-12-09); style
  presets from `OTSc` (Phase 5); network sync of registrations.
- **Anti-goals:** a scan that blocks the UI or the audio; an index whose
  loss loses user data (favourites, registrations, setlists are user data,
  the index is a cache); anything that plays by itself after a start
  (rule 10): recalling a registration never starts the style.

## Plans

Four plans, in this order, each merged before the next:

| Plan | Content |
|---|---|
| 2.1 Library | `fk-library` index and scanner, `MDB` song titles, favourites, the library browser with preview |
| 2.2 Registrations | `Registration`, banks, recall with freeze, the registration bar, store mode |
| 2.3 Setlists and stage mode | `Setlist`, setlist navigation actions, the stage screen |
| 2.4 Bindings editor | every `ControlAction` bindable to MIDI and to computer keys, learn, conflicts, reset |

## 2.1 Library

### Song titles (`fk-style`)

- `parse_mdb(bytes) -> Vec<SongEntry>`: the `FNRc` chunk holds `FNRP`
  records, each `tempo (3 bytes, µs per quarter), beats, beat unit` then
  tagged fields `Mnam` (title), `Gnam` (genre), `Kwd1`, `Kwd2` (keywords),
  each a big-endian 32-bit length and Latin-1 text. Text is trimmed of
  spaces and NULs. `SongEntry { title, genre, keywords: [String; 2],
  tempo_bpm: Option<f32>, time_signature: Option<(u8, u8)> }`. Total: a
  bad length ends the parse with what was read. The `style` fuzz target
  covers it. *(call: Latin-1, as 26 of 62 825 titles are not ASCII and
  read as Latin-1)*

### Index and scanner (`fk-library`)

- **Folders:** `library.style_folders: Vec<String>` in `Config` (default
  empty; up to 64 folders) *(call)*. Settings › Library adds (folder dialog
  on the services thread) and removes folders and starts a rescan.
- **Database:** `library.sqlite` in the data dir through `rusqlite`
  (bundled SQLite). It is a cache: a layout mismatch (`PRAGMA
  user_version`, 1), a damaged file or an open error deletes and rebuilds
  it with a log line; if even that fails it lives in memory.
- **Tables:** `styles` (path unique, root folder, first-level folder,
  name, size, modified time, ok, error text, tempo, time signature, and
  folded twins of the name and folder) and `songs` (style id, title,
  genre, tempo, and one folded text of title, genre and keywords). Folded:
  lowercase, Latin accents folded to ASCII, runs of spaces and punctuation
  collapsed.
- **Scan:** on its own thread (`library` thread, normal priority) at start
  (after the audio is running), when the folders change and on demand.
  Walks the folders (symbolic links not followed), takes the style
  extensions case-insensitively, skips files whose size and modified time
  match the index, parses the rest with `fk-style` (`parse_style` and
  `parse_mdb`) and writes in transactions of 500 files; files gone are
  deleted. Progress (`done/total`, errors) is published for the UI;
  a rescan request cancels and restarts a running scan. A file that fails
  to parse stays in the index with `ok = false` and its error, shown
  greyed out.
- **Search:** the query is folded like the twins and split into words;
  a style matches when every word appears in its name or folder, or in one
  of its songs' title, genre or keywords. Order: name starts with the
  first word, then names holding every word, then folder matches, then
  song matches;
  ties by name.
  At most `library.max_results` rows (default 500) *(call)*. An empty query
  lists the current folder filter. Searches run on the library thread; the
  UI shows the last answer and never waits.

### Favourites (`fk-store`)

`favourites.json` in the data dir: a list of style paths, written
atomically with backups like `config.json`, loaded leniently. A favourite
whose file is gone stays listed (after the others, when its file name
matches), greyed. *(call: user data lives outside
the index so a rebuild never loses it)*

### Library browser (`fk-app`)

- Replaces the style file dialog: the style button and the new action
  `OpenLibrary` (default key `L` *(call)*) open it;
  an "Open file…" button keeps the dialog for files outside the library.
- A window over the main screen: search field (focused on open), filter
  "All / Favourites", folder filter (the library's top-level folders),
  results table (star, name, folder, tempo, time signature, and the
  matching song title and genre when a song matched), index status line.
- Keyboard: type to search, ↑/↓ move, Enter loads and closes, Space
  previews (outside the search field, which takes Space as text; ↑/↓
  leave the field), `Ctrl+D` (Cmd+D on macOS) toggles the favourite, Esc
  closes. Double click loads.
  While the browser is open the computer shortcuts are suspended (Space,
  the arrows and Esc belong to it); MIDI bindings and pedals keep working.
- **Loading a song row** loads its style and sets the song's tempo
  *(call)*.
- **Preview:** plays the selected style's Main A over a held C major chord
  (a chord the conductor sets, not keys) until Space again, another row is
  previewed, a style is loaded, or the window closes; the previous style
  and its state come back when preview ends without loading. Preview is
  refused while a style is running. *(call)*

## 2.2 Registrations

- `Registration` (`fk-model`) per spec §3.6: style path, tempo,
  variation, sync start/stop, accompaniment on, transpose, the four
  keyboard parts (sound choice, volume, octave, on/off), split point,
  left-hand chords, chord mode, part mutes, master effects (reverb and
  chorus type, EQ). The freeze set is not part of it (below).
- **Freeze groups** *(call)*: style (style, tempo, variation), keyboard
  sounds, split and chord mode, transpose, effects. A frozen group is not
  recalled; the freeze set lives in `Config` (`registration.freeze`), not
  in each registration.
- **Banks:** `registrations/<name>.json` (the bank name made safe:
  other characters become `_`, an empty name gives `bank.json`), each `slots_per_bank` slots
  (`registration.slots_per_bank`, default 8, 1..=16), a slot empty or a
  registration with a name. Lenient load; atomic write.
- **Recall:** applies at once; a style change while running follows R13
  (next bar line). Recall never starts or stops the style (rule 10).
- **UI:** a registration bar on the main screen (bank name, slot buttons
  with names, "Store" button: press Store then a slot to store, which
  asks for a name with the current style's name prefilled).
- **Actions:** `Registration(slot)`, `NextBank`, `PreviousBank`,
  `StoreMode`. Default keys *(call)*: `1`–`8` the slots,
  Page Up / Page Down the banks, `S` store mode. A slot pressed from a MIDI
  control in store mode stores at once, named after the style.
- *As built:* part mutes recall with the style group; sync start/stop and
  accompaniment are always recalled; a new bank is named `Bank N`; banks
  are never empty (one `Bank 1` when none is saved); a slot past
  `slots_per_bank` is hidden, not deleted; a recalled style that fails to
  load keeps the current style and the rest applies.

## 2.3 Setlists and stage mode

- `Setlist` (`fk-model`): name and ordered entries `{ bank, slot, note }`;
  `setlists/<name>.json`. A missing bank or slot shows the entry greyed and
  skips it on navigation.
- **Actions:** `SetlistNext`, `SetlistPrevious` (recall the entry's
  registration), `SetlistSelect(n)`.
- **Setlist editor** in its own window: add the current registration,
  reorder, edit notes, choose the active setlist.
- **Stage mode** (`ui.stage_mode`, action `StageMode`, F11 *(call)*): full
  screen; large targets (at least 64 px); shows the current song (entry
  note or registration name) large, the next one, the section buttons, the
  chord, tempo and bar, and the setlist with the current entry marked.
  Everything else is hidden; the action (F11) leaves it (Esc stays Panic).
- *As built:* entries name their bank, so a bank renamed or removed
  greys them; Next stops at the last usable entry and Previous at the
  first (no wrap); default keys `.` and `,` *(call)*; the setlist in use
  is kept by name in `setlists.active`; setlist files follow the bank
  files' rules (own file, only changed ones saved, `Name (2)` for a
  copied name); the stage buttons are 96 × 72 px. The editor creates
  (`Setlist N`), renames (the file keeps its name) and removes entries;
  "Add the current registration" adds the one last recalled and is
  disabled before any recall. Selecting an unusable entry does nothing,
  and Previous with no current song does nothing. Edits name the setlist
  by its file; a rename to a name in use gets ` (N)`. Turning stage mode
  on closes the windows the stage view does not draw. The configuration
  schema is 2: older files gain the new default shortcuts whose key is
  free.

## 2.4 Bindings editor

- Settings › Controls lists every `ControlAction` with its MIDI bindings
  and computer shortcuts. Each can be learned (the next control or key),
  removed, or reset to its default; a binding already used by another
  action asks before moving.
- Computer shortcuts become remappable (`controls.shortcuts`); Phase 1's
  defaults are the defaults.
- Pedals keep their switch semantics (threshold, hysteresis, debounce).
- *As built:* a tab of its own, **Controls**, after MIDI, with the pedal
  switch fields (threshold, hysteresis, debounce) at the top and **Restore
  all defaults** (both lists); one control and one key per action, one
  action per control and per key (the Phase 1 learn rule); a key is
  learned from the next press without Ctrl, Alt or Command, Escape
  cancelling; a learned MIDI control another action has waits in the
  snapshot (`learn_offer`) for Move (`ConfirmLearn`). Configuration
  schema 2 gives files written before it the new default keys.

## What is left to the builder

Table layouts, widget styling, the exact folding table, transaction sizes
and query plans; the plan of each part pins its own values.
