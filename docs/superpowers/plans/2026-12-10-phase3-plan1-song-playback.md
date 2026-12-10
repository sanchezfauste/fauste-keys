# Phase 3 Plan 3.1: Song playback Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Standard MIDI File opened from a dialog plays through the app's sounds on the song channel group, with tempo ratio, transpose, per-channel mute and solo, pause, stop and bar seek, exclusive with the style, never starting by itself.

**Architecture:** `fk-midi` turns a parsed `Smf` into a `Song` (one tick-sorted array of channel events, a tempo map, a meter map, per-channel facts) and a `Chase` state. `fk-engine` gets a `SongSequencer` in the render beside the style `Sequencer`, fed by `RenderCommand::LoadSong` with the song and a sound table the conductor resolved, so program changes switch instruments at their tick. The conductor loads songs on the loader thread, keeps the "in front" rule and publishes song state; the UI shows a song panel in place of the section buttons when the song is in front.

**Tech Stack:** Rust 2024 workspace, rtrb queues, egui/eframe 0.34 with egui_kittest, Fluent locales.

**Spec:** `docs/superpowers/specs/2026-12-10-phase3-song-player-design.md` (§3.1), under `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` (§4.2, §4.5, §5.2, rules 1–11 of `CLAUDE.md`).

> **As built:** see the spec's "As built (plan 3.1)" notes and the
> ledger rulings: no `limits.max_song_file_bytes` (songs use
> `limits.max_smf_bytes`, so Task 4's config test was dropped), seeks
> start from chase checkpoints every 1024 events, sound swaps wait for
> garbage room, and the panel adds the strings `song-group`, `song-seek`,
> `song-tempo-down` and `song-tempo-up`.

## Global Constraints

- English everywhere in code and docs; every new UI string in `crates/fk-app/locales/en-US/main.ftl` and `es-ES/main.ftl` (the only two locale files today).
- No brand or product names anywhere (rule 2).
- Every user-changeable value is a `Config` field with a default, a range in `Config::validate` and lenient loading (rule 4): `limits.max_song_file_bytes`, default 8 MiB, range 1 KiB–64 MiB.
- The render never allocates, frees, locks, logs or panics (rule 5): `Arc::clone` and moving `Arc`s into the garbage queue only; `assert_no_alloc` wraps render tests.
- `unwrap`/`expect`/`panic` denied outside tests; `clippy::indexing_slicing` denied in `fk-midi`'s neighbours (`fk-model`, `fk-engine`…): use `get`.
- Parsers are total (rule 9): `Song::from_smf` never panics on any `Smf`; the `smf` fuzz target builds it.
- Nothing plays by itself (rule 10): a loaded song is stopped at its start.
- Tempo ratio: percent, 25–400, default 100, step 1.
- Commit only with `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` green; Conventional Commits with scopes `midi`, `engine`, `model`, `app`, `docs`.

## Review Focus

1. **A file whose tracks interleave tempo changes with notes** (format 1, tempo in track 0, notes in track 3): notes land at the frame the tempo map gives, not at a constant tempo — test `tempo_change_in_another_track_moves_later_notes` (Task 1) and `song_notes_follow_the_tempo_map` (Task 3).
2. **Pause, stop, seek or mute in the middle of held notes and a held damper pedal:** no voice stays held afterwards — `pause_and_seek_leave_no_voice_held` (Task 3).
3. **A song whose program change comes one tick before a note:** the note plays the new instrument — `program_change_switches_instrument_at_its_tick` (Task 3).
4. **Transpose changed while notes sound:** each note ends at the key it started on; drum channels never move — `transpose_while_playing_ends_notes_where_they_started` (Task 3).
5. **A song loaded or recalled while the style plays, and Space pressed with the song in front:** the style keeps playing until the song is started; Space then pauses the song and does not touch the style — `start_stop_acts_on_the_front` (Task 4).

---

### Task 1: The song model (`fk-midi`)

**Files:**
- Create: `crates/fk-midi/src/song.rs`
- Modify: `crates/fk-midi/src/lib.rs` (module and re-exports), `fuzz/fuzz_targets/smf.rs` (build a `Song` from every parsed file), `crates/fk-midi/tests/it/corpus.rs` (build a `Song` per file, print bars and channels used)
- Test: `crates/fk-midi/tests/it/song.rs` (+ `mod song;` in `tests/it/main.rs`)

**Interfaces:**
- Produces:
  - `pub struct SongEvent { pub tick: u64, pub msg: MidiMessage }`
  - `pub struct TempoChange { pub tick: u64, pub us_per_quarter: u32 }`
  - `pub struct MeterChange { pub tick: u64, pub bar: u32 /* bar index from 0 where it starts */, pub num: u8, pub den: u8 }`
  - `pub struct ChannelInfo { pub has_notes: bool, pub bank: u16 /* MSB·128+LSB before the first note */, pub program: u8 }`
  - `pub enum Timebase { Quarter(u16) /* ticks per quarter */, Seconds(u32) /* SMPTE ticks per second */ }`
  - `pub struct Song { pub timebase: Timebase, pub events: Vec<SongEvent>, pub tempos: Vec<TempoChange> /* non-empty, first at tick 0 */, pub meters: Vec<MeterChange> /* non-empty, first at tick 0 */, pub length: u64, pub channels: [ChannelInfo; 16] }`
  - `impl Song { pub fn from_smf(smf: &Smf) -> Song; pub fn bars(&self) -> u32; pub fn bar_start(&self, bar: u32 /* from 0 */) -> u64; pub fn position(&self, tick: u64) -> (u32, u32) /* bar and beat, from 1 */; pub fn programs(&self) -> Vec<(u8, u16, u8)> /* distinct (channel, bank, program) any program change or first state names, sorted */ }`
  - `pub struct Chase` (fixed size, `Default`): `fn apply(&mut self, msg: &MidiMessage)`, `fn replay(&self, ch: u8, out: &mut impl FnMut(MidiMessage))` — per channel the last value of every controller 0–119 seen (bank select CC0/CC32 first, in that order), then the program, then pitch bend, then channel pressure; nothing for a channel never touched.
- Rules: events sorted by tick, stable; ties: track order, and within one tick a note-off (or note-on velocity 0) of a key sorts before a note-on of the same key and channel. SysEx and meta events are not in `events`. Tempo events from every track merge into `tempos`; none gives `[TempoChange { tick: 0, us_per_quarter: 500_000 }]`; a tempo of 0 is ignored. Meters: none gives 4/4; a time signature not on a bar line starts its bar at the next bar line (*ruling allowed if the corpus shows otherwise*); `den = 2^denom_pow2`, a power above 6 is ignored. `length` = the largest tick of any track event, end-of-track included. SMPTE: `Seconds(fps.unsigned_abs() as u32 * ticks_per_frame as u32)` (at least 1), tempo events still recorded but unused. `bars()` is at least 1.

- [ ] **Step 1: Write the failing tests** in `tests/it/song.rs`, with `fk_midi::testing::SmfWriter`:

```rust
#[test] fn events_from_every_track_merge_in_tick_order()          // format 1, two tracks; ticks ascending, track 0 first at equal ticks
#[test] fn note_off_sorts_before_note_on_of_the_same_key()        // off and on of key 60 ch 0 at tick 480 in two tracks
#[test] fn tempo_change_in_another_track_moves_later_notes()      // tempos == [(0,500_000),(960,250_000)] from track 0 while notes are in track 1
#[test] fn no_tempo_means_120_bpm_and_no_meter_means_four_four() // tempos == [(0,500_000)], meters == [(0,0,4,4)]
#[test] fn meters_count_bars()                                    // 4/4 for 2 bars then 3/4: bar_start(2) == 2*1920, bar_start(3) == 2*1920+1440, position(2*1920+480) == (3,2)
#[test] fn length_is_the_last_event_and_bars_round_up()           // end-of-track at 1920*2+1 → bars() == 3
#[test] fn channel_info_names_first_bank_and_program()            // ch 3: CC0=8, CC32=0, PC 24 then note → (has_notes, 1024, 24); ch 5 no notes → has_notes false
#[test] fn programs_lists_every_program_change_once()             // two PCs on ch 0 (0 and 48) and ch 9 → [(0,0,0),(0,0,48),(9,0,0)]
#[test] fn smpte_division_counts_ticks_per_second()               // Division::Smpte{fps:-25,ticks_per_frame:40} → Timebase::Seconds(1000)
#[test] fn sysex_and_meta_events_are_left_out()
#[test] fn chase_replays_last_values_in_order()                   // apply CC7=100, CC7=80, CC0=1, PC 5, bend 9000 on ch 2 → replay: CC0=1, CC7=80, PC 5, bend 9000
#[test] fn chase_ignores_notes_and_mode_messages()                // notes and CC 120–127 leave replay empty
```

- [ ] **Step 2: Run and see them fail**

Run: `cargo test -p fk-midi --test it song::`
Expected: compile error, `Song` not found.

- [ ] **Step 3: Implement `crates/fk-midi/src/song.rs`** with the interfaces above; `position` uses the meter in force (beat = `4 · tpq / den` ticks; for `Seconds` timebase treat 480 ticks as a quarter for bars and beats only). Add the fuzz target line and the corpus lines.

- [ ] **Step 4: Run** `cargo test -p fk-midi --test it song::` → PASS; `cargo +nightly fuzz build --fuzz-dir fuzz smf` builds (skip with a ledger note if nightly is missing; CI builds it).

- [ ] **Step 5: Commit** `feat(midi): song model with tempo and meter maps and chase state`

### Task 2: Immediate style stop (`fk-model`)

**Files:**
- Modify: `crates/fk-model/src/transport.rs` (`Request::StopNow`), `docs/superpowers/specs/2026-12-10-phase3-song-player-design.md` (R34 text under 3.1 "Style and song are exclusive")
- Test: tests module of `transport.rs`

**Interfaces:**
- Produces: `Request::StopNow` — stops at once with `Action::Stop` whatever plays (ending or not, `stop_with_ending` ignored), leaving sync start as it is (R34: a song starting stops the style at once). Stopped already: `Action::None`.

- [ ] **Step 1: Failing tests** `r34_stop_now_stops_without_ending` (running with `stop_with_ending = true`: `request(StopNow)` gives `Action::Stop`, `running()` false) and `r34_stop_now_when_stopped_does_nothing`.
- [ ] **Step 2:** `cargo test -p fk-model r34_` → FAIL (no variant).
- [ ] **Step 3:** implement with `halt()`; any exhaustive `match` on `Request` elsewhere (engine, app) gets the arm the compiler names.
- [ ] **Step 4:** `cargo test -p fk-model r34_` → PASS.
- [ ] **Step 5: Commit** `feat(model): immediate style stop for a starting song (R34)`

### Task 3: The song sequencer in the render (`fk-engine`)

**Files:**
- Create: `crates/fk-engine/src/song.rs` (`SongSequencer`, `SongSounds`, the sounding table)
- Modify: `crates/fk-engine/src/command.rs` (commands, garbage), `render.rs` (own and advance the song sequencer, exclusivity, panic, publish), `telemetry.rs` (song fields), `lib.rs`
- Test: `crates/fk-engine/tests/it/song.rs` (+ `mod song;`), helpers in `tests/it/support.rs`

**Interfaces:**
- Consumes: `Song`, `Chase`, `Timebase` (Task 1); `Request::StopNow` (Task 2).
- Produces:
  - `pub struct SongSound { pub drum: bool, pub bank: u16, pub program: u8, pub instrument: Option<Arc<Instrument>>, pub adjust: SoundAdjust }` and `pub struct SongSounds { pub sounds: Vec<SongSound> }` with `fn find(&self, ch: u8, bank: u16, program: u8) -> Option<&SongSound>` (drum = `ch == 9`, or a sound whose `drum` flag the conductor set from `sound.drum_bank_msbs` — match on `bank, program` with `drum == (ch == 9 || entry.drum)`, first match; *the conductor builds one entry per (channel-is-drum, bank, program) it resolved*).
  - `RenderCommand::LoadSong { song: Arc<Song>, sounds: Arc<SongSounds> }`, `RenderCommand::SetSongSounds(Arc<SongSounds>)`, `RenderCommand::Song(SongRequest)`.
  - `pub enum SongRequest { PlayPause, Stop, Seek(u32 /* bar from 1 */), BarBack, BarForward, SetTempoRatio(u16 /* percent */), SetMute(u8, bool), SetSolo(u8, bool), Unload }`.
  - `Garbage::Song(Arc<Song>)`, `Garbage::SongSounds(Arc<SongSounds>)`.
  - `pub enum SongState { None = 0, Stopped = 1, Playing = 2, Paused = 3 }` with `from_u32`.
  - Telemetry: `song_state: AtomicU32`, `song_tick: AtomicU64`, `song_bar: AtomicU32`, `song_beat: AtomicU32`, `song_tempo: AtomicU32` (BPM × 100 at the position, ratio applied).
  - `Render::song_position(&self) -> Option<(u32, u32)>` for tests.
  - `pub const SONG_RATIO_MIN: u16 = 25; pub const SONG_RATIO_MAX: u16 = 400;` (the render clamps too).
- Behaviour (spec §3.1):
  - Load: the old song and table go to the garbage queue (the command waits, like `LoadStyle`, while there is no room for two items); state Stopped at tick 0; every song channel gets CC121, CC123 and the instrument of its `ChannelInfo` (bank, program) from the table (channel 9 the drum entry), ratio 100, mutes and solos cleared. `SetSongSounds` replaces the table (old one to garbage) and re-installs each channel's current (bank, program).
  - Advance: walk events from `next` to the block's end tick; ticks per frame from the tempo in force × ratio / 100 (`Quarter(tpq)`: `tpq · 1e6 / us_per_quarter / rate`; `Seconds(tps)`: `tps / rate`), splitting the block at tempo changes; each event at its frame (`ceil` like the style). Note-on (vel > 0): dropped on a muted channel (mute, or any solo and not soloed); else played at `key + transpose` (not on drum channels), recorded in the sounding table (16 channels × `sounding_notes_per_part`, oldest released when full). Note-off: ends the oldest sounding entry of that channel and source key, at the key it played. CC0/CC32: remembered per channel and forwarded. Program change: the table's sound for (channel, bank, program) is installed with `Output::set_instrument` (an `Arc::clone`; the old reference goes to garbage) and the message is not forwarded to the synth. Other messages: forwarded on `SONG` and applied to the `Chase`.
  - `PlayPause` from Stopped or Paused: if the style runs, the render applies `Request::StopNow` first; replay the `Chase` at the position for every channel; state Playing. From Playing: Paused (release sounding notes; CC64, CC66, CC67 = 0 on all 16 channels).
  - `Stop`: release as for pause; position 0; `Chase` reset; state Stopped. End of song (tick ≥ `length`): the same, at the frame it happens.
  - `Seek(bar)` (clamped to 1..=bars), `BarBack` (bar − 1, at least 1, from the current bar), `BarForward` (bar + 1, ignored past the last): release as for pause; rebuild the `Chase` from tick 0 to the target (allocation-free scan of `events`); if Playing, replay it and play on; if Stopped or Paused, state Paused at the target.
  - A style start (`Transport` request leaving the transport running when it was not) while Playing pauses the song.
  - `Panic`: song state Stopped at tick 0 (the existing panic resets every group).
  - `SetMute`/`SetSolo`: change the bits, then release sounding notes of every channel that no longer sounds.
  - Publish: state, tick, bar and beat (`Song::position`), tempo.

- [ ] **Step 1: Helpers in `support.rs`:** `song_file(events: &[(u32, Vec<u8>)]) -> Vec<u8>` (format 0, 480 tpq), `song(events) -> Arc<Song>`, `sounds(n_programs) -> Arc<SongSounds>` with a distinct `sine()` per program, and `song_note_frames(r: &Render, key: u8) -> Vec<u64>` (group `SONG`).
- [ ] **Step 2: Failing tests** in `tests/it/song.rs`, each driving the `Offline` render:

```rust
#[test] fn a_loaded_song_waits_stopped()                          // LoadSong, run 1 s: no note-on on SONG; song_state == Stopped
#[test] fn song_notes_follow_the_tempo_map()                      // notes at ticks 0, 960, 1440; tempo 120→60 BPM at 960 → frames 0, 48_000, 96_000 (±1)
#[test] fn tempo_ratio_scales_time()                              // SetTempoRatio(200): note at 960 lands at 24_000
#[test] fn program_change_switches_instrument_at_its_tick()       // PC at 479, note at 480: the synth's instrument on that channel when the note starts is the table's second sound (pointer-equal)
#[test] fn pause_and_seek_leave_no_voice_held()                   // held notes + CC64=127, then PlayPause, Seek(2), Stop each: voices_held() has no SONG voice
#[test] fn play_after_seek_restores_controllers()                 // CC7=40 at tick 0, Seek(3) while stopped → Paused at bar 3; PlayPause logs CC7=40 on SONG before the bar's first note
#[test] fn transpose_while_playing_ends_notes_where_they_started() // note on 60, transpose +2, note off → note-off logged for 60; next note-on 62; channel 9 notes unmoved
#[test] fn mute_and_solo_silence_channels()                       // mute ch 1 releases its note; solo ch 2 drops ch 0 and ch 1 notes
#[test] fn starting_the_song_stops_the_style_and_starting_the_style_pauses_the_song()
#[test] fn the_song_ends_stopped_at_its_start()                   // after length: Stopped, song_tick == 0, no voice held
#[test] fn panic_stops_the_song()
#[test] fn the_song_render_does_not_allocate()                    // assert_no_alloc around play, seek, program change, pause
```

- [ ] **Step 3:** `cargo test -p fk-engine --test it song::` → FAIL (types missing).
- [ ] **Step 4: Implement** `song.rs`, the commands, telemetry fields and the render wiring. `rt-safety-reviewer` agent on the diff before committing.
- [ ] **Step 5:** `cargo test -p fk-engine --test it song::` → PASS, then the whole `fk-engine` suite.
- [ ] **Step 6: Commit** `feat(engine): song sequencer in the render`

### Task 4: Loading, sounds and "in front" in the conductor (`fk-engine`, `fk-model`)

**Files:**
- Modify: `crates/fk-model/src/config.rs` (`limits.max_song_file_bytes`), `crates/fk-engine/src/loader.rs` (`Job::Song`, `Loaded::Song`, `load_song_file`), `conductor.rs`, `snapshot.rs`
- Test: `crates/fk-engine/tests/it/song.rs` (conductor tests using the `Rig` of `conductor.rs`, made `pub(crate)` already), config test in `fk-model`

**Interfaces:**
- Consumes: Task 3's commands and telemetry; `Song::programs`, `Song::channels`.
- Produces:
  - `Config.limits.max_song_file_bytes: u64` (8 MiB; validate 1 KiB..=64 MiB).
  - `pub fn load_song_file(path: &Path, max_bytes: u64) -> Result<Arc<Song>, LoadError>`; format 2 and parse errors are `LoadError::Invalid`.
  - `Command::OpenSong(PathBuf)`, `Command::Song(SongRequest)`.
  - `pub enum Front { Style, Song }` (snapshot), and in `AppSnapshot`: `song: Option<SongInfo>`, `song_ratio: u16`, `song_mutes: u16`, `song_solos: u16`, `front: Front`.
  - `pub struct SongInfo { pub name: String /* file stem */, pub path: PathBuf, pub bars: u32, pub channels: Vec<SongChannel> /* 16 */ }`, `pub struct SongChannel { pub has_notes: bool, pub sound: Option<String> /* the resolved name of its first program */ }`.
- Behaviour:
  - `OpenSong` submits `Job::Song`; on success the conductor resolves every `Song::programs()` entry plus each channel's `ChannelInfo` program through the sound map (`drum` = channel 9 or bank MSB in `sound.drum_bank_msbs`), records substitutions as for styles, sends `LoadSong`, sets `front = Song`, ratio 100, mutes and solos 0. A failure pushes a notice and changes nothing. A later `OpenSong` wins over an earlier one still loading (as `wanted_style`).
  - `resolve_all` (sources or sound map changed) also rebuilds the song table and sends `SetSongSounds`.
  - `render_event` ignores `ProgramChange` from the `SONG` group.
  - `Command::Song(r)`: forwarded; `SetTempoRatio` clamped to 25..=400 and kept; mutes and solos kept for the snapshot; `PlayPause` sets `front = Song`.
  - Front: `OpenStyle`, `Command::Transport(_)` and the library preview set `front = Style`. `ControlAction::StartStop` with `front == Song` sends `Song(PlayPause)`; `TempoUp`/`TempoDown` with `front == Song` change the ratio by ±1. Section actions (`Variation`, `NextVariation`, `Fill`, `Break`, `Intro`, `Ending`) set `front = Style` only when the song is not Playing (telemetry), and act on the style either way.

- [ ] **Step 1: Failing tests:**

```rust
#[test] fn max_song_file_bytes_is_validated()                   // fk-model: 0 → 1 KiB with a warning; 1 GiB → 64 MiB
#[test] fn open_song_loads_it_stopped_and_in_front()            // snapshot.song name, bars; front == Song; no SONG note-on after 1 s of ticks
#[test] fn a_song_that_fails_to_load_changes_nothing()          // format-2 file → notice, song None, front unchanged
#[test] fn start_stop_acts_on_the_front()                       // style running, OpenSong → style still running; Control(StartStop) → song Playing, style stopped (R34); again → Paused, style still stopped
#[test] fn section_actions_bring_the_style_back_unless_the_song_plays() // song Paused: Variation(B) → front Style; song Playing: NextVariation → front Song
#[test] fn tempo_keys_change_the_song_ratio_when_in_front()     // TempoUp ×3 → song_ratio 103; style tempo unchanged
#[test] fn adding_a_source_resends_the_song_table()             // a second SoundFont added → a SetSongSounds reaches the render (the channel's instrument pointer changes)
```

- [ ] **Step 2:** run `cargo test -p fk-engine --test it song::` and `cargo test -p fk-model max_song` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** both runs PASS; whole workspace suite.
- [ ] **Step 5: Commit** `feat(engine): open songs, resolve their sounds and keep the front`

### Task 5: The song panel (`fk-app`)

**Files:**
- Create: `crates/fk-app/src/ui/song.rs`
- Modify: `crates/fk-app/src/ui/app.rs` (song panel instead of `sections::show` when `front == Song`), `header.rs` ("Song" button), `crates/fk-app/src/services.rs` (`ServiceRequest::OpenSong` → file dialog filtered to `mid`, `midi`, `kar` → `Command::OpenSong`), `ui/stage.rs` (title and position instead of section buttons when the song is in front; lyrics come in 3.2), `crates/fk-app/src/ui.rs` (module), locales `en-US/main.ftl` and `es-ES/main.ftl`
- Test: `crates/fk-app/tests/it/ui_song.rs` (+ `mod ui_song;`), fakes in `tests/it/fake.rs` as the other UI tests use

**Interfaces:**
- Consumes: Task 4's snapshot fields and commands; telemetry `song_state`, `song_bar`, `song_beat`, `song_tempo`.
- Produces: `pub fn show(ui: &mut Ui, f: &Frame<'_>)` in `ui/song.rs`.
- Layout *(spec call)*: one row with the song's name, `bar / bars`, a seek slider (released → `Seek(bar)`), buttons Stop, Bar back, Play/Pause (icon follows the state), Bar forward, the ratio as `NN %` with − and +; under it a strip, one cell per channel with notes: channel number, sound name (or "—"), M and S toggles. Strings (en-US / es-ES):
  - `header-song` = `Song: { $name }` / `Canción: { $name }`; `header-song-none` = `Song…` / `Canción…`
  - `song-play` = `Play` / `Reproducir`; `song-pause` = `Pause` / `Pausa`; `song-stop` = `Stop` / `Parar`; `song-bar-back` = `Previous bar` / `Compás anterior`; `song-bar-forward` = `Next bar` / `Compás siguiente`
  - `song-position` = `Bar { $bar } / { $bars }` / `Compás { $bar } / { $bars }`
  - `song-tempo` = `Tempo { $ratio } %` / `Tempo { $ratio } %`
  - `song-mute` = `Mute channel { $ch }` / `Silenciar canal { $ch }`; `song-solo` = `Solo channel { $ch }` / `Solo canal { $ch }`
  - `song-style` = `Back to the style` / `Volver al estilo`: a button sending `Command::Control(ControlAction::Variation(<the transport's current variation>))`, so it follows the section-action rule (nothing while the song plays)
  - `dialog-song-filter` = `MIDI songs` / `Canciones MIDI`

- [ ] **Step 1: Failing kittest tests:**

```rust
#[test] fn song_panel_replaces_the_sections_when_the_song_is_in_front() // fake snapshot front Song: "Bar 1 / 12" shown, no "Main A" button
#[test] fn play_button_sends_play_pause()                               // click "Play" → Command::Song(SongRequest::PlayPause)
#[test] fn channel_strip_shows_only_channels_with_notes_and_mutes()      // channels 1 and 10 have notes → two cells; click "Mute channel 10" → SetMute(9, true)
#[test] fn tempo_buttons_send_the_ratio()                               // ratio 100, click + → SetTempoRatio(101)
#[test] fn header_song_button_asks_for_a_file()                         // click "Song…" → ServiceRequest::OpenSong
#[test] fn stage_shows_the_song_position_when_in_front()
```

- [ ] **Step 2:** `cargo test -p fk-app --test it ui_song::` → FAIL.
- [ ] **Step 3: Implement**; locales in both files.
- [ ] **Step 4:** PASS; whole suite.
- [ ] **Step 5: Commit** `feat(app): song panel and song file dialog`

### Task 6: Documentation

**Files:**
- Create: `docs/user/songs.md` (open a song, the panel, tempo, transpose, mute/solo, what Space and the pedals do while a song is in front, exclusivity with the style)
- Modify: `docs/user/README.md` (link), `docs/user/getting-started.md` (one line), `docs/user/settings.md` (the new limit if Settings shows limits; else none), `docs/technical/architecture.md` (song sequencer, `LoadSong`/`SetSongSounds`, the front rule, telemetry fields), `docs/technical/testing.md` (corpus prints songs), `README.md` (Phase 3 in progress), the spec's 3.1 "As built" notes for any ruling.

- [ ] **Step 1:** write the docs; run the `docs-sync-checker` agent on the branch.
- [ ] **Step 2: Commit** `docs: song playback`
