# Phase 3 "MIDI song player": design

Extends the binding design
([`2026-12-08-fauste-keys-design.md`](2026-12-08-fauste-keys-design.md),
§4.2, §4.5, §5.2 and the Phase 3 row of the phase table) and the Phase 2
design ([`2026-12-09-phase2-stage-ready-design.md`](2026-12-09-phase2-stage-ready-design.md)).
Where they differ, this document is the newer word for Phase 3.

## Intent

The player loads a Standard MIDI File, plays it through the app's own
sounds, adds a few notes of their own on top with the keyboard parts they
already have, and reads the song's lyrics as they go, at home or on stage,
from the library, a registration or a setlist, without the mouse.

**Acceptance (spec phase table):** `~/MIDIS`-style collections play;
lyrics follow in time.

What the maintainer decided (2026-12-10):

- Lyrics are supported, in every form the files carry them.
- Lyrics are read by the player only: on the main screen and on the stage
  screen. No second window for a singer or an audience (it can come later
  without rework).
- While a song plays, the player adds notes with another instrument on the
  keyboard: the keyboard parts (Right 1/2, Left) play over the song as
  they do over a style. No melody-channel detection or guide mode.
- The song sequencer runs in the render, a twin of the style sequencer;
  songs live in the same library index as styles.

Every other decision below is the builder's call, marked *(call)*, for the
maintainer to correct.

## What the reference collection holds

73 files in `~/MIDIS`: 21 of format 0, 52 of format 1, all `.mid`. 22
carry lyrics: 14 as lyric events (meta `05`), 8 as text events (meta `01`,
the karaoke convention). Seen in them:

- one event per syllable, at its own tick;
- line breaks as a trailing `\r`, `\r\n` or `\n`, or a leading `/` (new
  line) or `\` (new paragraph);
- `_` joining two syllables sung as one (`no_es`), shown as a space;
- karaoke headers starting with `@` (`@T` title, `@L` language, `@K`,
  `@V`, `@I`, …) and credits (sequencer names, web sites, copyright
  notices) before the song starts;
- text tracks holding only spaces;
- non-ASCII text in a single-byte encoding (`vuélveme`, `conocí`), and
  some UTF-8.

## Goals, non-goals, anti-goals

- **Goals:** every file of such a collection loads and plays with its
  tempo changes; tempo, transpose, per-channel mute and solo; lyrics
  highlighted syllable by syllable, in time; songs found, previewed,
  favourited, stored in registrations and walked in setlists like styles;
  every song action bindable to a pedal or a key.
- **Non-goals:** a lyrics window for others; editing songs or lyrics;
  recording (Phase 6); MIDI output of the song (Phase 6); playing a style
  and a song at the same time; chord recognition from the song; scores
  (Phase 7); format 2 files (rejected, §5.2).
- **Anti-goals:** a song that starts by itself after a load, a recall, a
  start or a crash (rule 10); a stuck note when stopping, pausing,
  seeking, muting or transposing; lyrics that run ahead of or behind the
  music; credits or `@` headers shown as sung lyrics; garbled accents.

## Plans

Three plans, in this order, each merged before the next:

| Plan | Content |
|---|---|
| 3.1 Song playback | the `Song` model in `fk-midi`, the song sequencer in the render, song transport, tempo, transpose, mute and solo, the song panel with a file dialog |
| 3.2 Lyrics | lyrics extraction and text decoding in `fk-midi`, the lyrics panel, lyrics on the stage screen |
| 3.3 Songs everywhere | songs in the library index, search, browser, preview and favourites; songs in registrations and setlists; song actions and their default keys |

## 3.1 Song playback

### The song (`fk-midi`)

- `Song::from_smf(&Smf) -> Song` *(call: in `fk-midi`, next to the reader,
  so the fuzz target covers it)*: every channel event of every track
  merged into one array sorted by tick (stable: track order breaks ties,
  and at one tick a note-off comes before a note-on of the same key),
  the tempo map (tick → µs per quarter, from every track's tempo
  events; 500 000 when none), the meter map (tick → time signature;
  4/4 when none), the length in ticks (the last event of any track,
  end-of-track included), and per channel whether it holds notes and the
  bank and program before its first note.
- An SMPTE division converts to ticks at a fixed rate
  (`fps × ticks_per_frame` per second) and ignores tempo events; the
  tempo ratio still applies. *(call)*
- SysEx events are dropped *(call: the synth already counts and ignores
  SysEx; system resets in songs would reset the keyboard's own
  channels)*. Meta events other than tempo and time signature stay with
  the lyrics (3.2).
- Bars and beats come from the meter map; the song's bar count is shown.

### The song sequencer (`fk-engine`)

- A `SongSequencer` beside the style `Sequencer`, in the render, plays
  the song group (`SONG`): it walks the event array at the tempo map ×
  the tempo ratio, allocation-free, with a sounding-notes table per
  channel (`tuning.sounding_notes_per_part` each) to release on stop,
  pause, seek, mute and panic.
- **Loading:** the loader thread reads the file (at most
  `limits.max_smf_bytes`, 16 MiB, the configuration's existing MIDI
  file limit), parses it and
  builds the `Song`; a file that fails is reported and nothing changes.
  The conductor resolves through the sound map every
  (bank, program, drum) the song uses, and sends `LoadSong` with the song
  and that table. **Program and bank changes take effect at their tick**:
  the render switches the channel's instrument from the table, with no
  round trip to the conductor. The table holds every instrument alive, so
  a switch only moves a reference; the table leaves through the garbage
  queue when the song is replaced. When the sources or the sound map
  change, the conductor resolves the table again and sends it
  (`SetSongSounds`); sounding channels take the new instrument for their
  next notes. Song fallbacks join the "sound substitutions" report as the
  style's do. Drum channels follow §4.3 (channel 10 and
  the drum banks). A song loads stopped, at its start (rule 10).
- **Transport** (`SongRequest`): `PlayPause`, `Stop` (back to the start),
  `Seek(bar)` (and its forms `BarBack`, `BarForward`), `SetTempoRatio`,
  `SetMute(ch, bool)`, `SetSolo(ch, bool)`. Pause and stop release the
  song's sounding notes and its pedals (CC64/66/67 off); play after a
  pause or a seek first restores, per channel, the controllers, pitch
  bend, bank and program in force at the new position ("chase"), then
  plays on. *(call: notes already sounding at the target are not
  restarted)* The chase is allocation-free; the plan may keep a chase
  state per bar computed at load. A seek while playing chases and plays
  on from the new bar; a seek while stopped or paused leaves the song
  paused at that bar (it never starts it, rule 10). States: stopped (at
  the start), playing, paused (at a position).
- **End:** after the song's last tick the song stops and returns to its
  start, cued *(call)*.
- **Tempo:** the ratio is a percentage, 25–400, default 100, steps of 1
  *(call)*; tempo events in the file are followed and scaled (§4.5).
  `TempoUp`/`TempoDown` change it while the song is in front (below).
  Tap tempo does not apply to songs.
- **Transpose:** the app's one transpose (the arranger's, ±12) applies to
  song notes on every channel but the drum channels. A change while
  playing leaves sounding notes at their pitch; their note-offs find them
  by the key they sounded at. *(call: one transpose for keyboard, style
  and song keeps the player in key)*
- **Mute and solo** per channel (`u16` each): muting a channel releases
  its sounding notes; with any solo on, only soloed channels sound. They
  reset when another song loads *(call)*, except when a registration
  carries them (3.3).
- **Style and song are exclusive:** starting the song stops the style at
  once (no ending), and starting the style pauses the song (it keeps its
  position, so the player can come back to it) *(call)*.
  **R34:** the style's stop for a starting song is immediate: no
  ending, even with `arranger.stop_with_ending`; the variation and sync
  start stay as they are (`Request::StopNow`). While a song plays, keys never start the
  style (sync start waits), so notes played over the song do not stop it. The keyboard
  parts keep playing over either.
- **In front:** the last of style and song to be loaded or started is "in
  front" *(call)*. `StartStop` (Space and the sostenuto pedal by default)
  acts on the one in front: on a song it is play/pause. `TempoUp` and
  `TempoDown` act on the front's tempo. Section actions (variations,
  fills, intros, endings) bring the style to the front only while no song
  is playing; while one plays they act on the style as usual (a stopped
  style just takes the variation) and the song stays in front *(call: the
  default soft-pedal binding is `NextVariation`, and a stray press must
  not hand the next `StartStop` to the style mid-song)*.
- **Panic** stops the song and releases everything (R27).
- The snapshot carries: the loaded song (file name, title, bars), state
  (stopped, playing, paused), position (bar, beat, tick, published by the
  render like the style position), tempo ratio and current BPM, mutes,
  solos, and per channel whether it holds notes and its sound's name;
  which of style and song is in front.

### The song panel (`fk-app`)

- *(call)* When a song is in front, the main screen's section area shows
  the song panel instead: title and file name, position `bar / bars` with
  a seek slider, buttons ⏮ (stop), ◀ (bar back), ▶/⏸, ▶ (bar forward),
  the tempo ratio, and a 16-channel strip (number, sound name, activity,
  mute, solo, and since the part mixer a volume fader, R69) for the
  channels that hold notes. The style comes back to
  the front with any section action or the style button.
- The header gets a "Song" button: in 3.1 it opens a file dialog (on the
  services thread) for `.mid`, `.midi`, `.kar`; in 3.3 it opens the
  library filtered to songs.

### As built (plan 3.1)

- Songs use the configuration's existing MIDI file limit,
  `limits.max_smf_bytes` (16 MiB), not a new field.
- The chase state is kept every 1024 events (`CHASE_STRIDE`), so a seek
  replays at most that many on the audio thread. A sound swap that finds
  the garbage queue full waits for the next pass.
- The song panel shows the file name (the title comes with the lyrics,
  3.2), the bar only, and no channel activity light; its buttons are
  ■ stop, ⏮ / ⏭ bar back and forward, ▶ / ⏸; **Back to the style**
  (`Command::ShowStyle`) only puts the style in front, changing nothing
  that plays. Opening a song ends a style preview. A seek first resets
  every channel to the song's start, then replays what the target has in
  force; muting or soloing lifts the silenced channels' pedals. A note
  started and ended at one tick keeps its order. The
  snapshot's `SongInfo` holds path, name, bars and channels; bar and beat
  come from the telemetry.
- Keys never start the style while a song plays (part of R34).

## 3.2 Lyrics

### Extraction and decoding (`fk-midi`)

- `Lyrics::from_smf(&Smf) -> Lyrics`, total *(call: in `fk-midi`, fuzzed)*:
  `Lyrics { lines: Vec<LyricLine>, credits: Vec<String>, title:
  Option<String>, artist: Option<String> }`, `LyricLine { syllables:
  Vec<Syllable>, paragraph: bool }`, `Syllable { tick: u64, text: String }`.
- **Source:** lyric events (meta `05`) when the file has any non-blank
  ones; else the text events (meta `01`) of the one track holding the most
  non-blank text events *(call)*. Other text kinds (copyright, cue,
  instrument, marker, track name) are never lyrics.
- **Text:** each event's bytes decode as UTF-8 when they are valid UTF-8,
  else as Windows-1252 *(call: a superset of Latin-1 for the printable
  range; the collection's accents read right)*. Control characters other
  than the line breaks are dropped.
- **Lines:** a leading `/` starts a new line, a leading `\` a new
  paragraph; a trailing `\r`, `\n` or `\r\n` ends the line (two in a row
  start a paragraph). `_` shows as a space. Empty syllables are dropped.
- **Not sung:** events starting with `@` are headers (`@T` gives the
  title, then the artist from a second `@T`; the rest are dropped); lines
  whose every syllable comes before the song's first note-on are credits;
  a source made only of spaces gives no lyrics.
- The corpus test (`FK_TEST_MIDI`) checks that every file gives lyrics or
  none without a panic, and prints per file the line count, the credits
  and the first lines, for the maintainer to read.

### Display (`fk-app`)

- The UI receives the `Lyrics` with the song (an `Arc` in the snapshot)
  and the render's song tick; it never waits for either.
- **Lyrics panel** on the main screen, under the song panel, when the song
  has lyrics: two lines, the current one with the syllables already
  reached in the accent colour, the next one dimmed under it. The current
  line is the last one whose first syllable has been reached; before the
  first, the first line shows dimmed. A paragraph start leaves a blank
  line before it on the screen *(call: two lines, no scrolling history)*.
  Credits and the title show in the song panel's tooltip, not in the
  lyrics.
- **Stage screen:** when a song is in front, the stage view shows the
  song title and position instead of the section buttons, and the two
  lyric lines large (`ui.lyrics_scale`, default 2.0, range 1.0–4.0
  *(call)*) across the screen's width.
- Highlight timing uses the song tick the render publishes every block;
  no prediction *(call: a block is about 3 ms, a frame 16 ms)*.

### As built (plan 3.2)

- Text events give lyrics only from a track with at least 8 non-blank
  ones; the collection had single text events (an instrument name, a
  code, a whole untimed lyric block) that would otherwise show.
- The source is one track (lyric or text events, whichever holds more
  sung events); lines past 48 characters split at a word boundary; at
  most 20 000 syllables per file.
- `@T` headers are read from every text and lyric event, not only the
  lyric source: files keep them in text events beside lyric events.
- No DOS code page detection: the one file with a DOS-encoded `é` mixes
  it with Windows-1252 ones.
- The stage view shows the song's transport and position row (plan 3.1)
  with the lyrics under it.
- The file's title replaces the file name on the song panel; the
  tooltip lists the artist, the credits and the file name. `SongInfo`
  gains `title` and `lyrics`.
- Before any syllable is reached the current line is dimmed
  (`NEUTRAL_500`); the next line is dimmer (`NEUTRAL_600`).

## 3.3 Songs everywhere

### Library (`fk-library`)

- *(call)* One folder list for both kinds: `library.style_folders` becomes
  `library.folders` (configuration schema 3 renames it; the old name is
  read). The scan takes the style extensions and `.mid`, `.midi`, `.kar`
  (case-insensitive).
- A table `midi_files` (path unique, root, folder, name, size, modified
  time, ok, error, title, bars, tempo, time signature, has lyrics, folded
  name, folder and title) *(call: `songs` already holds the styles'
  song titles)*; the index layout goes to version 2 (the cache rebuilds).
  The scan parses each file with `parse_smf`, `Song::from_smf` and
  `Lyrics::from_smf` for the title and the lyrics flag.
- Search covers both kinds by the same words rule; a MIDI file matches by
  name, folder or title. Results carry their kind.

### Browser (`fk-app`)

- A kind filter: All / Styles / Songs, next to All / Favourites; the
  "Song" button opens the browser on Songs, the style button on Styles.
- Song rows show an icon, the title, folder, bars, tempo and a lyrics
  mark. Enter loads the song (cued, in front); Space previews it from its
  start until Space again, another preview, a load or closing; preview
  is refused while the style or a song is playing, and the song that was
  loaded comes back after the preview, as for styles.
- Favourites hold song paths too.

### Registrations and setlists (`fk-model`, `fk-store`)

- `Registration` gains `song: Option<String>` (path), `song_tempo_ratio`
  and `song_mutes`/`song_solos` (and, since the part mixer, `song_volumes`, R71). Storing while a song is in front stores
  it (and the style, as now); storing while the style is in front stores
  no song. Recall *(call)*: with a song, the rest of the registration
  applies, then the song loads cued and comes to the front (rule 10:
  never plays); without one, a loaded song stays loaded and the style
  comes to the front, unless a song is playing (then nothing changes
  front, as for section actions). The "style" freeze group covers the
  song. Old registration files load with no song (lenient).
- `SetlistEntry` gains `song: Option<String>` *(call)*: an entry is either
  a registration (bank and slot, as now) or a song (`song` set, `bank`
  empty and ignored); a song entry loads that song cued and puts it in
  front, and keeps the keyboard sounds as they are. "This song with
  these sounds" is a registration that holds the song. The editor gets
  "Add the current song". The stage screen shows the entry's note, else
  the registration's name or the song's title. A song entry whose file is
  gone is greyed and skipped like a missing registration.

### Actions and keys (`fk-model`)

- New actions: `SongPlayPause`, `SongStop`, `SongBarBack`,
  `SongBarForward`, `SongTempoUp`, `SongTempoDown`, `OpenSongs` (the
  library on Songs). Bindable to MIDI and keys like every action.
- Default keys *(call)*: `Home` stop, `[` bar back, `]` bar forward, `M`
  open songs; the rest unbound (Space already plays the front). They have
  `shortcut_schema` 3, so files of schema 2 gain them when their key is
  free.

### As built (plan 3.3)

- The index keeps both kinds in one `files` table with a `kind` column
  (not a separate `midi_files` table): the scan, removal and favourites
  stay the same for both. Index layout 2.
- `library.style_folders` is renamed by a load-time migration in
  `fk-store` (the lenient loader merges by key, so a serde alias would
  not apply).
- Song preview from the browser is deferred: Space does nothing on a
  song row; Enter loads it cued. The `L` key opens the browser on
  styles, `M` on songs.
- Bar back and forward default to `J` and `K`, not `[` and `]`: on
  layouts such as the Spanish one the brackets need AltGr, and shortcuts
  ignore keys pressed with Alt or Ctrl.
- A recall without a song cancels a song still loading for an earlier
  recall; a song already loading is not asked for twice.
- Recalling a registration whose song is already loaded keeps that
  song's play state and applies its ratio, mutes and solos.
- A setlist song entry whose file is gone is skipped by navigation but
  not greyed: the UI may not touch the file system and the snapshot does
  not carry file existence. A song entry shows the song's file name
  (not its title, which only the library index knows).

## Configuration

New fields, each with its range in `Config::validate` and lenient
loading: `ui.lyrics_scale` (2.0, 1.0–4.0), `library.folders` (renamed). Schema
version 3.

## Testing

- `fk-midi`: `Song` and `Lyrics` unit tests built with the SMF writer
  helpers (tempo changes across tracks, SMPTE, meters, tie order, every
  lyric convention, encodings, credits, `@` headers); the `smf` fuzz
  target builds both; the corpus test reports both.
- `fk-engine`: Offline-backend tests driving time: tempo map timing to
  the frame, ratio, program change at its tick, pause/seek/stop leave no
  voice held, chase restores controllers, transpose while playing, mute
  and solo, exclusivity with the style, "in front" rules, end of song,
  rule 10 after load and recall; `assert_no_alloc` around the render.
- `fk-app`: kittest for the song panel, lyrics highlighting at given
  ticks, stage lyrics, browser kind filter and song preview.
- Listening: the maintainer plays the reference collection.

## What is left to the builder

Widget layout and styling, the chase-state layout, the exact text of
messages, and query plans; each plan pins its own values.
