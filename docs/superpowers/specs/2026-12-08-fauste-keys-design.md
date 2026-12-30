# Fauste Keys — Design Spec

- **Date:** 2026-12-08
- **Status:** Approved direction; this document is the binding design
- **Scope of this document:** the product vision, the global architecture for every phase, the roadmap, and the full detail of **Phase 1**. Later phases get their own spec → plan → implementation cycle; only their boundaries are fixed here.

---

## 1. Purpose

Fauste Keys turns a computer and **any MIDI keyboard** — including a plain digital piano with no accompaniment features at all — into an **arranger keyboard**: the left hand plays chords, an automatic accompaniment built from style files follows them, the right hand plays one or more layered sounds, and MIDI songs can be played along with. The sound must come as close as possible to high-end arranger instruments.

The reference user plays a weighted-key digital piano with three pedals (damper with half-pedal, sostenuto, soft), no panel buttons, no wheels, and an internal sound that is switched off (local control off) while the app plays. The app is **designed for live performance first** and also used at home.

### Goals

- Linux, Windows and macOS from one Rust codebase.
- **Play the existing style library**: every style file in the user's collection (both style format generations, all the extensions they come with: `.sty`, `.prs`, `.sst`, `.bcs`, `.pst`, `.pcs`, case-insensitive) loads or fails gracefully with a log line. The reference collection has about 28 000 style files in about 70 top-level folders; `.zip` archives, `.txt` notes and other extensions (`.fps`, `.scp`) in it are out of scope.
- **Low latency:** key to sound under 10 ms at the default settings on a normal desktop (128-frame buffer at 48 kHz plus device latency).
- **Good sound:** a built-in sampler (SF2 and SFZ) with per-part effects and a master chain, an editable **sound map** from what a style asks for to what the user's library holds, and (Phase 4) CLAP plugins for premium instruments.
- **Never fail on stage:** the audio keeps playing if the UI stalls or panics; bad files never crash the app; nothing starts playing by itself after a start or a crash.
- **Hands-free control:** pedals, any MIDI controller and the computer keyboard can drive every live function.

### Non-goals

- Vocal harmony (harmonizing a singer's voice from the chords). It is a field dense with patents; microphone effects are in scope (Phase 6), vocal harmony is not.
- Playing audio files, two players with a crossfade between them, and styles with recorded audio tracks: the accompaniment is MIDI.
- Being a DAW or a notation editor.
- Mobile platforms (revisit later if ever).
- Network features, telemetry.

### Anti-goals (a failure even if it technically works)

- **Looking or reading like a clone of a commercial instrument:** its screens, panel layout, trademarks or feature names. Fauste Keys has its own design and its own names (§1.3).
- A dropout, a stuck note or a frozen accompaniment during a performance because of the UI, a file scan, a sound loading or a plugin.
- A setup that needs the mouse during a song.

### 1.1 Language rule

All code, identifiers, comments, specs, plans and commit messages are in **English**. The maintainer is answered in the language they write in.

End-user UI strings are English by default and fully translatable with Fluent, as in Fauste Player: `locales/en-US/main.ftl` is the source, `es-ES` is written with every change, other locales are AI-translated in bulk and marked as such in About. A test fails if a locale lacks a key `en-US` defines or uses an unknown one. The language follows the OS locale and can be overridden in Settings.

### 1.2 Confidentiality rule

**Never mention any keyboard, instrument, synthesizer or music-software brand or product** (commercial or open source) anywhere: code, comments, docs, specs, plans, commit messages, UI. Describe behaviour in its own terms. Allowed, because they are format or protocol facts:

- MIDI standards and their names: SMF, General MIDI (GM, GM2), the bank-select conventions, RPN/NRPN, SysEx.
- File-format markers exactly as they appear in the bytes (`SFF1`, `SFF2`, `CASM`, `CSEG`, `Sdec`, `Ctab`, `Ctb2`, `Cntt`, `OTSc`, `MDB`, `FNRc`, …) and file extensions.
- Sound formats (SF2, SF3, SFZ) and plugin standards (CLAP, VST3) by their standard names.

The project ships a `guard-confidential-names.sh` hook like Fauste Player's: a local, never-committed list of forbidden names is checked before commits (§10.3).

### 1.3 Naming rule

Use established music and audio terms; never invent a term where one exists, and never adopt a vendor's marketing name. Where the closest well-known term is a vendor term, use the generic one from this glossary.

| Concept | Code term | UI term (en-US) | Notes |
|---|---|---|---|
| A style file: patterns + rules to follow chords | `Style` | Style | generic arranger term |
| A named part of a style (intro, main, fill, break, ending) | `Section`, `SectionKind` | Intro 1–3, Main A–D, Fill, Break, Ending 1–3 | style file markers name them `Intro A`, `Main A`, `Fill In AA`, `Fill In BA`, `Ending A` … |
| Main A–D | `Variation` | Main A–D | |
| The 8 accompaniment tracks | `AccPart`: `RhythmSub`, `RhythmMain`, `Bass`, `Chord1`, `Chord2`, `Pad`, `Phrase1`, `Phrase2` | Rhythm 1, Rhythm 2, Bass, Chord 1, Chord 2, Pad, Phrase 1, Phrase 2 | style-file channels 9–16 |
| Turning the accompaniment's chord following on | `accompaniment` (bool) | Accompaniment (ACMP) | |
| Start when the first chord is played | `sync_start` | Sync start | |
| Stop when the left hand lets go | `sync_stop` | Sync stop | |
| How chords are read from the keys | `ChordMode`: `SingleFinger`, `Fingered`, `FullKeyboard` | Single finger, Fingered, Full keyboard | |
| Lowest key of the right-hand zone | `split_point` | Split point | |
| A sound the player plays live | `KeyboardPart`: `Right1`, `Right2`, `Right3`, `Left` | Right 1/2/3, Left | |
| A playable sound in the library | `Instrument` (loaded), `Sound` (reference) | Sound | "voice" and "patch" are avoided: vendor and synth-programming jargon |
| A loaded SF2/SFZ file or plugin offering sounds | `SoundSource` | Sound library | |
| Mapping from style/song program requests to sounds | `SoundMap` | Sound map | |
| A snapshot of the whole live setup | `Registration` | Registration | established organ term; the Store button stores one |
| A bank of registrations | `Bank` (`fk_model::registration`) | Bank | |
| An ordered list for a gig | `Setlist` | Setlist | |
| A style's own suggested right-hand sounds | `StylePreset` | Style presets | stored in the file's `OTSc` chunk |
| Short tempo-synced phrases or one-shots on buttons | `PhrasePad` | Pads | |
| Velocity response | `VelocityCurve` | Touch response | |
| Stop all sound now | `panic` | Panic | MIDI practice ("all notes off" panic button) |

---

## 2. Architecture overview

Fauste Keys follows the architecture of Fauste Player: a Cargo workspace of small crates, pure behaviour in a model crate, a real-time path that never allocates, an engine "conductor" that owns state, and an egui UI that only reads snapshots and sends commands.

### 2.1 Cargo workspace

| Crate | Responsibility | `unsafe` | Phase |
|---|---|---|---|
| `fk-model` | Domain types, config, and the **pure, allocation-free** arranger logic: chord recognition, section state machine, note transposition rules, keyboard zone routing, velocity curves, registrations. No I/O, no threads. | `forbid` | 1 |
| `fk-midi` | Standard MIDI File reading (SMF 0/1, running status, meta and SysEx events, lyrics) into an immutable, tick-sorted event list; MIDI message types shared by every crate. | `forbid` | 1 |
| `fk-style` | Style file parsing (SMF part through `fk-midi`, the `CASM` chord-table chunk in both generations, `OTSc`, `MDB`) into an immutable `Style` with per-section, per-part pattern data and transposition tables. | `forbid` | 1 |
| `fk-synth` | The sampler: loaders for SF2/SF3 and SFZ into one internal instrument model, the voice engine, the 16-channel-per-group MIDI channel model, effects (reverb, chorus, master EQ, compressor/limiter). Its render path is real-time safe. | `forbid` | 1 |
| `fk-engine` | The audio graph and the conductor: the **render** (sequencers + synth + effects) that the backend calls, the command/event queues, the loader thread, telemetry. | `forbid` | 1 |
| `fk-backends` | `AudioCallback` trait (what a backend drives); cpal backend (ALSA/PulseAudio/PipeWire through cpal, WASAPI, Core Audio), `Null` and `Offline` (test) backends; real-time priority. | `forbid` (as long as no backend needs FFI; a backend that does gets an isolated module with an explicit exception, like Fauste Player's) | 1 |
| `fk-control` | MIDI input and output ports (`midir`), the MIDI input thread, timestamping, controller bindings ("learn"), pedal-as-switch handling, computer-keyboard shortcut map. | `forbid` | 1 |
| `fk-store` | Persistence: lenient config, registrations, setlists, sound maps, atomic writes, backups, schema migrations; the favourite styles (Phase 2). | `forbid` | 1 |
| `fk-library` | Scanning and indexing styles, MIDI songs and sound libraries on helper threads (Phase 2). | `forbid` | 2 |
| `fk-plugins` | CLAP plugin hosting (Phase 4), VST3 (Phase 7). The **only crate allowed `unsafe`**, each use with `#[allow(unsafe_code)]` and a `// SAFETY:` comment; a script checks no other crate uses `unsafe` and that only `fk-engine` depends on it. | isolated exception | 4 |
| `fk-app` | egui UI, services thread, session start-up, logging, crash reports, locales; produces the `fauste-keys` binary. | `forbid` | 1 |

Dependency direction: `fk-app → fk-engine → {fk-synth, fk-style, fk-midi, fk-backends, fk-model}`; `fk-app → {fk-store, fk-control, fk-library} → fk-model`; `fk-library → fk-style`; `fk-style → {fk-midi, fk-model}`; `fk-synth → {fk-midi, fk-model}`. `fk-model` depends on nothing internal. Rust stable, edition 2024, the same toolchain pin and lint set as Fauste Player.

### 2.2 Threads

1. **Audio callback (real time).** Created by the backend with real-time priority. It runs the whole **render** (§4.1): drains the input-event queue and the command queue, runs the arranger and song sequencers, renders the synth and the effects, writes the output, updates telemetry atomics. Never allocates, frees, locks, logs, does I/O or panics. The render is shared with the virtual clock (§4.7) as `Arc<Mutex<Render>>`: the callback only `try_lock`s it, never waits, and writes silence (counted) during a hand-over.
2. **MIDI input thread(s)** (`midir` callbacks). Every port's callback feeds one input hub (`fk-control`): it parses each message, and a message bound to an action (learn bindings, §4.6) goes to the conductor only; everything else is stamped with its arrival time and pushed into the lock-free SPSC queue (`rtrb`) to the audio callback. The hub serialises the ports with a short lock that only MIDI threads take, never the audio thread. A full queue drops the event and counts it.
3. **Conductor thread.** Owns the authoritative application state (`fk-model` state + engine bookkeeping). Consumes UI commands and control-surface commands, asks the loader for files, hands immutable assets to the render, publishes snapshots, requests persistence.
4. **Loader thread(s)** (normal priority, configurable count, default 1). Parse styles and MIDI songs, load sound libraries (decode samples), build instruments. A load that takes seconds never touches the audio: the previous asset keeps sounding until the new one is swapped in atomically at a block boundary.
5. **Services thread** (normal priority). Persistence writes, device enumeration, file dialogs, later the library scanner.
6. **UI thread** (egui main thread). Reads snapshots, sends commands, holds no lock any other thread waits on.

A thread-priority change the system refuses is logged once; the thread keeps running at normal priority and Settings shows it.

### 2.3 Communication rules

- UI → conductor: bounded `crossbeam-channel` of `Command`. On a full channel the UI drops the command and logs it.
- Conductor → UI: an immutable `Arc<AppSnapshot>` swapped through `arc-swap`; live telemetry (bar/beat, current chord, active keys, voice count, CPU load of the render, xruns, levels) through atomics.
- MIDI input → render: `rtrb` queue of `InputEvent { message, arrival: Instant }`.
- Conductor → render: `rtrb` queue of `RenderCommand` (play/stop, section requests, tempo, part settings, **asset handoffs**: `Arc<Style>`, `Arc<Song>`, `Arc<Instrument>` …). Render → conductor: `rtrb` queue of `RenderEvent` (section changed, style stopped, chord changed, song ended, voice-steal counters…).
- **Retired assets** leave the render through a garbage queue and are dropped on the conductor thread, never on the audio thread (Fauste Player's `Retired` pattern).
- The render owns pre-sized scratch buffers and voice pools sized from configuration when the render is built; a configuration change that alters capacities builds a new render off-thread and swaps it in (the old one retires through the garbage queue).

### 2.4 Configuration, limits and extensibility

**No hardcoded product limits.** Every value a user might change is a field in `Config` (`fk-model/src/config.rs`) with a documented default, a valid range enforced by `Config::validate` (out-of-range values clamp with a warning) and lenient loading (unknown fields ignored, missing fields defaulted). Groups:

Examples per group (the full list of fields with defaults and ranges is `docs/technical/persistence.md`; a field listed here that does not exist yet arrives with the phase that needs it):

| Group | Examples (default) | Edited in |
|---|---|---|
| `audio` | device, sample rate (48 000), buffer frames (128), output channels | Settings |
| `midi` | input ports (all), velocity curve (`Normal`), fixed velocity, transpose of the input (local echo to a MIDI out: Phase 6) | Settings |
| `arranger` | chord mode (`SingleFinger`), split point (key 54, F#3), sync start/stop, fill-on-variation-change (on), late-fill threshold (0.75 of a bar), tap-tempo taps (4), tempo hold (off), left hold (on), bass inversion (off) | Settings and the main screen |
| `sound` | sound sources, sound map file, max voices (256), master volume, reverb/chorus defaults | Settings |
| `ui` | language, stage mode, scale, status messages kept (20), the computer keyboard playing notes (off) | Settings, the switch in the status bar |
| `controls` | bindings (soft pedal → next variation, sostenuto → start/stop), computer-keyboard shortcuts, switch threshold (64), hysteresis (8) and debounce (40 ms) | Settings › Controls (bindings and shortcuts through learn, remove and reset; switch threshold, hysteresis, debounce) and the config file |
| `limits` | max style file bytes (8 MiB), max SMF bytes (16 MiB), max sample memory (4 GiB), max SFZ regions (100 000), backup count | config file only |
| `tuning` | render command batch, conductor tick, release tail limit, voice-steal fade ms, MIDI queue capacity, audio watchdog (500 ms), audio start grace (3000 ms), reconnect interval (2000 ms), loader threads (1), conductor queue capacity | config file only (advanced) |

Enums (`Command`, `RenderCommand`, `RenderEvent`) live in one place each so a feature adds variants and the compiler shows every place to update. Persisted formats carry `schema_version` and migrate forward.

---

## 3. Arranger behaviour (normative)

This section is the contract of `fk-model`. Every rule below gets at least one unit test named after it (`r3_variation_change_waits_for_bar`). The model functions are **pure and allocation-free** (fixed-size arrays, no `Vec` growth) because the render calls them on the audio thread.

### 3.1 State

The transport state (`fk-model::transport::Transport`) holds: the loaded style's section availability; `current: Option<Section>` (`None` while stopped, so `running` is `current.is_some()`); `pending: Option<Section>` (what starts at the next bar line); `after_fill: Option<Variation>` (the main a playing or pending fill leads to); `selected: Variation` (A–D); `armed_intro: Option<Variation>` and `selected_ending: Variation` (intros and endings 1–3 are the style's A/B/C; D is read when a style has it); `accompaniment`, `sync_start`, `sync_stop` (bool); `tempo` (BPM ×100, integer, 5–500 BPM); `transpose` (semitones, −12..=12); the accompaniment part mutes (8 bits). The chord (`Option<Chord>`) and the position (bar, beat, tick within the section) are kept by the render next to it.

`KeyboardState` holds the held keys (128-bit set), the damper/sostenuto/soft pedal state, the zone settings (`split_point`, which parts are on, octave per part), and the chord-zone key set.

### 3.2 Keyboard zones and parts

- **R1** Keys at or above `split_point` play the enabled right parts (`Right1`, plus `Right2` and `Right3` when on). Keys below `split_point` play `Left` when `Left` is on.
- **R2** When `accompaniment` is on, keys below `split_point` also feed chord recognition. When it is off, the whole keyboard plays the right parts unless `Left` is on (then the split applies).
- **R2b** While the style runs with `accompaniment` off, only the rhythm parts (`RhythmSub`, `RhythmMain`) play; the other six parts are silent and no chord is recognised. Turning accompaniment on while running lets the other parts in from the next chord played (they stay silent until a chord exists). Turning it off while running releases their sounding notes.
- **R3** Each keyboard part has its own sound, volume, pan, octave shift (−2..=+2), reverb and chorus send, and a channel of its own in the keyboard channel group (§4.2). Note-offs always go to the part that received the note-on, even if the split point or the parts changed in between (no stuck notes).
- **R4** The damper pedal (CC64, continuous, half-pedal aware) goes to every right part and to `Left`. Sostenuto (CC66) and soft (CC67) go to the parts by default, **unless they are bound to a command** (§4.6): a bound pedal is consumed as a switch and not forwarded.
- **R5** Touch response: the incoming velocity is mapped through the configured `VelocityCurve` (`Soft`, `Normal`, `Hard`, `Fixed(v)`, or a user 128-entry table) before any routing.

### 3.3 Chord recognition

- **R6** Chord recognition reads the chord-zone keys whenever a chord-zone key goes down (in `SingleFinger` and `FullKeyboard`, when the chord window after the last key-down ends, R8, R9; a full triad in `SingleFinger` at once, R81) and yields `Some(chord)` or "no change". In `Fingered`, a set of keys that matches no chord type keeps the previous chord. Lifting keys never changes the chord: lifting a chord finger by finger would otherwise walk through the chords the remaining keys form, ending on the last key's major; releasing them all is R11.
- **R7** `Fingered`: one key is a major chord; one pitch class in several octaves is 1+8. Otherwise the pitch-class set of the held keys is matched against the chord dictionary (§3.3.1), allowing the perfect fifth to be left out where a type marks it optional. An exact match on any root beats a match that needs the fifth left out (F-A-D is D minor, not F6 without its fifth; 7aug is not 7(b13) without its fifth); within each kind of match the lowest key's pitch class is preferred as root (C-E-G-A is C6, A-C-E-G is Am7), then the earliest type in dictionary order, then the lowest root.
- **R8** `SingleFinger` (the default, as on common arrangers): one key = major on that root; the root plus any key below it that is a white key = seventh; plus a black key below = minor; plus both a white and a black key below = minor seventh. Three keys forming a full major, minor, augmented or diminished triad are that chord (C-E-G is C, not G7); any other three-key set is a one-finger shape, so the seventh and minor-seventh shapes keep their meaning on every root (Bb-C-C# is C#m7). More than three keys are read as `Fingered`. A tap released before the window ends is still read from the keys it struck. The keys are read once a short window (`arranger.chord_window_ms`) has passed since the last key-down, so a chord struck over a few milliseconds never passes through one-finger shapes (F, then F-A read as A7, then F-A-C). A full triad is read at once (R81).
- **R9** `FullKeyboard` (Phase 5): chords are read from all held keys with a short recognition window; not in Phase 1. Its full rule is in the Phase 5 design (§5.1).
- **R10** Bass inversion (`bass_inversion` on, `Fingered` only): the lowest held key becomes the chord's bass note; parts whose transposition table says "bass" (§3.5) play it as their root.
- **R11** Left hold (on by default): releasing all chord-zone keys keeps the last chord. With `sync_stop` on, releasing all chord-zone keys stops the style instead (§3.4 R18), and left hold is ignored.
- **R12** Chord changes take effect at the next render block (≤ one buffer), not at a beat: the accompaniment follows the hand immediately, as players expect. Notes due while the chord is read, and those just attacked, follow R82 and R83.

#### 3.3.1 Chord dictionary

The chord types are the ones the style format's chord mute masks index, in the format's order: major, 6, maj7, maj7(#11), add9, maj7(9), 6(9), aug, minor, m6, m7, m7(b5), m(9), m7(9), m7(11), m(maj7), m(maj7)(9), dim, dim7, 7, 7sus4, 7(b5), 7(9), 7(#11), 7(13), 7(b9), 7(b13), 7(#9), maj7aug, 7aug, 1+8, 1+5, sus4, 1+2+5, and "cancel" (no chord, which is `None` rather than a chord type). `ChordType` has these 34 variants, each documented with its interval set; the mapping between them and the bit order of the format's chord mute masks is a table in `fk-style`, checked against the format documentation. Recognition tests cover every type in every root, in root position and in every inversion that the type admits.

### 3.4 Style sections and transport

- **R13** Loading a style while stopped sets the tempo to the style's tempo (unless `tempo_hold`) and selects Main A. Loading while running switches at the next bar line to the same section kind in the new style (falling back to Main A), keeping the tempo. A request already waiting for the bar line survives the load when the new style has its section (a pending main that the new style lacks falls back to Main A, a pending ending it lacks stops at the next bar line); a playing fill leads to its target main in the new style; an ending that is playing finishes as it is.
- **R14** **Start** while stopped starts the selected intro if one is armed, else the selected main variation, at bar 1, beat 1. **Start** while running stops at once (with a release of sounding notes, no tail cut) unless `stop_with_ending` is on, in which case it acts as R17.
- **R15** **Sync start** armed and stopped: the first chord-zone note (accompaniment on) or the first note anywhere (accompaniment off) starts the style exactly as R14, on the block in which the note arrives. With accompaniment on, the chord that note forms is the first chord; with it off, there is no chord (R2b).
- **R15b** The **Sync Start** button (a press: the panel button, a bound pedal or key, `Request::SyncStart`): while stopped it arms or disarms sync start; while running it stops the style at once (as R14's stop) and arms sync start, so the next chord-zone note (or note, accompaniment off) starts it again per R15. A registration recall sets sync start to its stored value (`Request::SetSyncStart`) and never stops the style.
- **R16** **Variation change** while running (A–D, `fill_on_change` on — the panel's AUTO FILL, off by default since the cockpit panel design): a fill is requested toward the target variation (R20) and the target becomes `pending`; the switch happens at the next bar line after the fill. With `fill_on_change` off, the switch happens at the next bar line with no fill. While stopped, it only selects. **NextVariation** steps to the next main variation the style has after the one playing or pending (A→B→C→D→A, skipping missing letters). During an intro or an ending a variation press only selects. While a fill plays or waits for the bar line, a variation press changes the main it leads to, without a second fill. A pending ending survives variation, fill, break and intro presses; only Start/Stop and Panic cancel it.
- **R73** **Fill to a variation** (cockpit panel design; the FILL A–D keys, `Request::FillTo(v)`): a variation change toward `v` that plays the fill of R20 for target `v` whatever `fill_on_change` says, then Main `v`; everything else as R16 (only selects while stopped or during an intro or an ending, retargets a fill that plays or waits, keeps a pending ending, switches with no fill when the style has none).
- **R17** **Ending** while running: the selected ending starts at the next bar line; when it ends the style stops and returns to the stopped state with `sync_start` as it was before starting. Pressing an ending while an ending plays ends at the next bar line instead (a quick stop). Start/Stop during an ending stops at once and also restores `sync_start` as it was before starting; a restart by sync stop (R18) keeps the value saved by the first start.
- **R18** **Sync stop** on, running: releasing every chord-zone key stops the style at once (like R14 stop); pressing a chord again restarts the current main variation at bar 1. Sync stop is only active while accompaniment is on.
- **R19** **Intro** ends → the selected variation starts on the next bar line. An intro requested while running plays at the next bar line and then returns to the selected variation.
- **R20** **Fill** request at position *p* (fraction of the current bar): if *p* < `late_fill_threshold`, the fill section starts now from the same beat position *p* inside the fill pattern and runs to the bar line; otherwise it starts at the next bar line and lasts the whole bar. After the fill, the pending variation (or the same one) starts. The fill used is the target variation's fill (`Fill In AA`…`DD`); when the style lacks it, the nearest available fill in the order of the target's letter, then A, B, C, D; when none exists, no fill. Fill and break requests during an intro or an ending are ignored.
- **R21** **Break** request: like a fill but uses the break section (`Fill In BA`) and then continues with the variation the style is heading for (the current one, or a pending variation change).
- **R22** A section the style lacks is skipped: requesting a missing intro starts the main; a missing ending stops at the next bar line; a missing main variation falls back to the nearest letter (B→A, C→B→A, D→C→B→A; when no lower letter exists, the nearest letter above, so a style without Main A still plays). The UI greys out missing sections (from the loaded style's availability).
- **R23** Main sections loop until something else is requested. All section changes happen exactly on bar lines (tick-accurate), except a fill per R20.
- **R24** **Tempo** changes take effect on the next render block and keep the musical position. **Tap tempo**: the tempo is the mean interval of the last `tap_taps` taps; while stopped, the style starts after `tap_taps` taps on the next beat if `tap_starts` is on. The tempo is kept between 5 and 500 BPM.
- **R25** **Transpose** shifts the keyboard parts' notes, the recognised chord's root and the song player by the same amount (the chord-zone keys are read untransposed, then the chord is transposed).
- **R26** **Accompaniment part mutes** silence a part's output (sounding notes released), they do not stop its sequencing.
- **R72** **Accompaniment part solos** (console panel design): while any part is soloed, only soloed parts sound; a muted part stays silent whether soloed or not; solos silence and restore parts as mutes do (R26). Setting the mutes (a registration recall) clears the solos, which registrations do not store.
- **R27** **Panic** stops the style and the song, sends all-notes-off and all-sound-off to every channel, resets the controllers and the pedals' state, and clears held-key tracking. It never changes settings.
- **R28** Nothing plays after start-up or a crash recovery until the user acts (Fauste Player rule 10): the style is loaded stopped, with sync start as configured.
- **R74** **The panel is remembered** ([design](2026-12-30-remember-panel-design.md); `panel.restore_at_start`, on by default): at start-up the panel returns as it was last: the style with its tempo, variation and part mutes, the MIDI song when one was in front, accompaniment, transpose, left-hand chords, each keyboard part's volume, octave, on/off, organ and arpeggiator, the group faders, the chord loop (switched off, R80) and the registration bank; everything stopped (R28). What cannot be found is told and the rest returns.
- **R75–R80** **Chord loop and section restart** ([design](2026-12-30-chord-loop-design.md)): the chords played over the style are recorded from bar line to bar line (R75), kept before the transpose and snapped to a grid (R76), and played round so the left hand is free (R77, R78); *Restart section* takes the playing section to its first beat at once (R79); registrations and the remembered panel keep the loop (R80).
- **R81–R83** **Chord changes in time** ([design](2026-12-30-chord-timing-design.md)): a full triad struck together in `SingleFinger` is read at once (R81); notes of the transposed parts due while a chord is read wait for it, two chord windows at most (R82); a note that attacked at most `arranger.late_chord_ms` before the hand's chord attacks again at its new pitch, whatever its retrigger rule (R83).

### 3.5 Note transposition (accompaniment)

For each accompaniment part in each section, the style's chord table (`Ctab` or `Ctb2`) gives: the source channel and destination part, the source chord (root and type the pattern was written in), the **note transposition rule** (NTR: root transposition, root fixed, guitar — SFF2 adds more), the **note transposition table** (NTT: bypass, melody, chord, bass, melodic minor, harmonic minor — SFF2 adds natural minor, dorian, and more, and a bass flag), the high key, the note low and high limits, the chord-root and chord-type **mute masks**, and the **retrigger rule** (RTR: stop, pitch shift, pitch shift to root, retrigger, retrigger to root, note generator). `Ctb2` has three of these settings blocks for the source notes below, inside and above a middle range given by two boundary notes (the guide's reading: the ranges split the pattern's notes, not the chord root). A style without `CASM`, or a section no `Sdec` names, plays source channels 9–16 on their own parts with each part role's usual rules, written in CM7 (guide §5.2.1). **Phase 1 implements `Ctb2` fully** (the three ranges and every NTR/NTT value the guide documents), because about a fifth of the reference collection is generation 2; the RTR "note generator" degrades to "retrigger" in Phase 1 and is recorded as such.

- **R29** A part whose mute masks exclude the current chord's root or type is silent while that chord holds.
- **R30** Each source note-on is converted by a pure function `transpose_note(source_note, source_chord, chord, rules) -> Option<u8>` that implements NTR × NTT: it maps the note's degree in the source chord/scale to the corresponding degree in the target chord/scale, shifts by the root interval according to NTR and the high key, and folds the result into [low limit, high limit] by octaves. The function is table-driven. The guide gives no note tables, only words and worked examples: the examples are tests, and a golden table of this implementation pins every NTR/NTT combination with the source chord CM7 and every target chord type in C, F# and B.
- **R31** On a chord change while a transposed note sounds, the retrigger rule decides: stop it, bend it to the new pitch (pitch shift variants), stop and re-strike it, or keep generating it per the note generator rule. The built-in synth moves the voice itself, without a new attack and without a channel pitch bend (notes of one part move by different intervals). A destination that only takes MIDI (Phase 4 plugins) needs the part's pitch-bend range to cover the interval; when it does not, the pitch-shift variants degrade to retrigger.
- **R32** Drum parts (NTT bypass, and rhythm parts) are never transposed.
- **R33** The style's setup events (the `SInt` bar: bank select, program change, volume, pan, effect sends, and the SysEx it carries) are applied to the accompaniment channels when the style loads and when it starts. SysEx messages the synth does not implement are ignored and counted (logged once per style at `debug` by the conductor, never on the audio thread).

The exact meaning of each NTR, NTT and RTR value and the `Ctb2` layout are **format facts**: the builder takes them from the community guide "Style Files — Introduction and Details" (P. Wierzba, M. P. Bedesem; v1.01, <https://wierzba.hier-im-netz.de/stylefiles_v101.pdf>, and its v2.1 of 2015, which adds `Ctb2`'s sub-structures, the guitar rule and the generation-2 NTT values), which documents the byte layout of `Ctab`, `Ctb2` and `Cntt` and the meaning of their values, and from the publicly available format documentation it cites, records each table in code with a comment, and backs it with the golden tests of R30. Any ambiguity found is recorded as a `Ruling:` in the plan's ledger with the test that pins the chosen reading. Phase 1 Plan 2b implements them; its ledger holds the rulings, and `docs/technical/arranger.md` (Note transposition) describes the reading.

### 3.6 Registrations (Phase 2; the model type exists in Phase 1)

A `Registration` captures: style (path) and its tempo, variation, accompaniment and sync settings, transpose, every keyboard part's sound and settings, the split point, chord mode, part mutes, the style's and the song's part volume overrides (R71, part mixer design), the chord loop when asked to (R80), and the master effects settings, and a freeze set, one setting for all registrations (`registration.freeze` in `Config`), names the groups recall leaves alone ("frozen"). Recalling a registration while running switches the style per R13 at the next bar line. Banks hold a configurable number of registrations (default 8 per bank); a setlist is an ordered list of (bank, slot) references with a free-text note.

---

## 4. Audio engine

### 4.1 The render

The backend calls `Render::process(out: &mut [f32], frames, channels)` once per block (in passes of at most the configured block size). In order:

1. Apply pending `RenderCommand`s (bounded count per block; asset swaps are pointer swaps; the replaced asset goes to the garbage queue, and a command that would replace an asset waits in its queue while the garbage queue is full).
2. Drain `InputEvent`s; each one is placed at the start of the current block (Phase 1). A config option `input_timing = block_start | offset` reserves the timestamp-offset mode for later; `offset` places the event at `arrival − block_start_time` frames, clamped to the block, smoothing jitter at the cost of up to one block of latency.
3. Route keyboard events (§3.2) to the keyboard channel group; update chord recognition (§3.3).
4. Advance the **style sequencer** through the block: it walks the current section's events by tick, converts ticks to frames with the current tempo, transposes notes (§3.5), applies the section transitions (§3.4) at their exact frame, and writes MIDI messages into the accompaniment channel group with frame offsets.
5. Advance the **song sequencer** (Phase 3) the same way into the song channel group.
6. Render the synth: for each event at its frame offset, render voices up to that offset, apply the event, continue (sample-accurate events).
7. Per-channel insert effects (Phase 4), per-channel reverb/chorus sends, the shared reverb and chorus, the group volumes, the master EQ and compressor/limiter, then write to the device buffer (with a final hard clip guard and denormal flushing).
8. Update telemetry atomics; push `RenderEvent`s.

`assert_no_alloc` wraps `Render::process` in tests; any allocation fails the test.

### 4.2 Channel groups

The synth exposes **channel groups** of 16 MIDI channels, each with the full controller state (bank, program, volume CC7, expression CC11, pan CC10, CC64/66/67, CC91 reverb send, CC93 chorus send, pitch bend and its RPN range, modulation, RPN fine and coarse tuning (NRPN data entry is ignored in Phase 1) and the controller resets):

| Group | Channels | Fed by |
|---|---|---|
| Keyboard | 1 = Right 1, 2 = Right 2, 3 = Right 3, 4 = Left (others reserved: pads, Phase 5) | live input |
| Accompaniment | 9–16 = the eight accompaniment parts | style sequencer |
| Song | 1–16 | song sequencer (Phase 3) |

Each group has its own volume (UI faders: Keyboard, Style, Song) and every channel can be muted. Every accompaniment and song channel also has a volume override from the part mixer: while set, it replaces the CC7 the file sends on that channel (R69, `docs/superpowers/specs/2026-12-16-part-mixer-design.md`).

### 4.3 Sound sources and the sound map

- A **sound source** is a loaded SF2/SF3/SFZ file (Phase 4: also a CLAP plugin instance). It offers a list of sounds identified by (bank MSB, bank LSB, program) for SF2, or by the file path for SFZ.
- The **sound map** is a user-editable file (`soundmap.json`, with a default shipped in the binary) that resolves a request `(msb, lsb, program, is_drum_channel)` to a `Sound { source, preset, transpose, volume_offset, velocity_zones, key_range }`. Resolution order: exact entry → entry with the same MSB and program → the General MIDI sound for the program (or the GM drum kit for the program on a drum channel or a drum bank, else kit 0) → the first sound of the first source. An entry whose target is not loaded is skipped. Transpose, volume offset, velocity zones and key range come from the most specific matching entry (an MSB-only entry matches every program of its bank), whatever level found the sound. The first zone holding a velocity decides; a velocity in no zone is unchanged. The file loads leniently: a bad entry is dropped with a warning, a damaged file is set aside and its newest usable backup used, and a file from a newer version is read but never overwritten. Every fallback is reported once per style in the snapshot ("sound substitutions"), so the user can see what to map.
- **Velocity zones**: some style banks use velocity ranges to switch articulations (open, muted, slides, noises) inside one sound. A sound-map entry can declare zones `{ lo, hi, action: Play | Remap(lo2, hi2) | Drop }` so that, when the mapped sound has no such articulations, noise zones are dropped and normal zones are rescaled. An entry can also declare a **key range** `{ lo, hi }`: notes on keys outside it (before the entry's transpose) are dropped, for sounds that keep noises on keys above their playing range. Phase 1 ships one documented default: for bank MSB 8, velocities 1–100 are rescaled to 1–127 and 101–127 are dropped, and only keys 0–95 play (keys 96 and up hold strums and fret noises: across the reference collection, notes on this bank thin out from key 85 and come back at 96). Two banks number their sounds their own way rather than by General MIDI program, so the default map names their programs: MSB 8 (guitars at 0–6, 12, 13, 89, 90, basses at 16–20, voices and solo instruments; keyboards, pedal steel, strings and solo instruments above LSB 31 by exact LSB; programs the collection does not use keep the General MIDI fallback) and MSB 49 (synth leads, pads and basses). The table was read from the reference collection by the part names its styles give each bank and program; every MSB 8 entry repeats the bank's velocity zones and key range, since the most specific entry's apply. Better zones per program come from listening sessions (§8) and are recorded in the plan ledger.
- Drum channels: channel 10 in the song group, and any channel (song or accompaniment) whose bank MSB is 127 (drum kits) or 126 (sound-effect kits), or 120 (the GM2 drum bank), plays a kit sound (percussion mapping, exclusive classes such as hi-hat choke). These bank values are configurable in `sound.drum_bank_msbs`.
- The shipped default sound map holds **numbers only**: bank/program triples mapped to GM programs or kits, plus velocity zones. It contains no vendor sound names (rule §1.2); the UI names a request by its numbers and by the GM family it falls back to.
- On Linux, the first start pre-fills the sound sources with a GM SoundFont found in the usual system locations (`/usr/share/sounds/sf2/*.sf2`, `/usr/share/soundfonts/*`); otherwise the start screen asks the user to add one. No sound library is bundled in Phase 1.

### 4.4 The sampler (`fk-synth`)

- **One internal instrument model** for every format: an `Instrument` is a list of `Region`s (key range, velocity range, sample reference, root key, fine/coarse tune, loop mode and points, volume, pan, amplitude envelope (delay, attack, hold, decay, sustain, release), velocity-to-amplitude tracking, a filter (low-pass 2-pole, cutoff, resonance, envelope and velocity tracking), vibrato LFO, round-robin group/position, random range, trigger (attack/release; first/legato and controller ranges, crossfades, amp key tracking, pitch velocity tracking, polyphony and note-off mode from Phase 4), exclusive group and "off by", key switch). Loaders translate SF2 generators/modulators and SFZ opcodes into it.
- **SF2/SF3**: presets, instruments, zones, generators and the default modulators of the SoundFont 2.04 specification that matter for playback (velocity→attenuation, velocity→filter cutoff, channel pressure, CC1→vibrato depth, CC7/CC11 volume, CC10 pan, CC91/93 sends, pitch wheel). SF3 (compressed samples) decodes with symphonia's Vorbis decoder at load time.
- **SF2 banks and bad data**: a preset's bank is its SF2 bank number · 128 (`MSB · 128 + LSB`), so the percussion bank 128 reads as 16384 and drum kits are found through the sound map's drum rules. A preset whose zones are malformed is dropped with a warning. A preset left with no playable region is dropped too; the warning is the sample's (sample outside the data, a compressed sample that does not decode, memory limit). Presets with an SF2 bank above 128 or a program above 127, and zones naming a sample that does not exist, are dropped without a warning. A file may make at most `limits.max_sfz_regions` regions (the limit covers every sound file format); a preset that would pass it is dropped with a warning, so a small crafted file cannot exhaust memory. The rest of the file loads.
- **SFZ** (Phase 1 subset): headers `<control>` (`default_path`, `#define`), `<global>`, `<master>`, `<group>`, `<region>`, `#include`; opcodes `sample`, `key`, `lokey`/`hikey`, `lovel`/`hivel`, `pitch_keycenter`, `pitch_keytrack`, `transpose`, `tune`, `volume`, `amp_veltrack`, `amp_velcurve_N`, `pan`, `ampeg_delay/attack/hold/decay/sustain/release`, `loop_mode`, `loop_start`/`loop_end`, `offset`, `trigger=attack|release`, `rt_decay`, `seq_length`/`seq_position`, `lorand`/`hirand`, `group`/`off_by`, `fil_type` (lpf_2p only), `cutoff`, `resonance`, `fil_veltrack`, `lokey`-based `sw_lokey`/`sw_hikey`/`sw_last`/`sw_default`; Phase 4 adds `trigger=first|legato`, `loccN`/`hiccN`, the `xfin_*`/`xfout_*` crossfades with `xf_keycurve`/`xf_velcurve`, `amp_keytrack`/`amp_keycenter`, `pitch_veltrack`, `polyphony`/`note_polyphony` and `off_mode`/`off_time`, and release regions that wait for the damper. Unknown opcodes are ignored and counted per file; values this version cannot use are reported once each. Release regions start on note-off with the note-on velocity, quieter by `rt_decay` dB per second held, and play out like one-shots; round robin counts note-ons per channel; one random value per note-on picks among `lorand`/`hirand` ranges. Includes nest at most 16 deep, and the text read is limited by `limits.max_sfz_text_bytes`. Samples: WAV, FLAC, OGG, through symphonia, decoded once per file; decoding stops at the memory left.
- **Memory**: samples are decoded into memory as `f32` (or `i16` with the config switch `sound.sample_storage = F32 | I16`) at load; the total is limited by `limits.max_sample_memory_bytes`. A library above the limit loads as much as fits and reports the rest as unavailable. Phase 4 streams large PCM WAV samples from disk: only a preload stays in memory (see the Phase 4 spec §4.2).
- **Voices**: a pool of `max_voices` voices allocated when the synth is built. Interpolation: 4-point cubic (Hermite). Voice stealing when the pool is full: the oldest released voice, else the quietest voice (a voice still in its delay, attack or hold counts at its peak, and the other layers of the note being started are taken last), else the oldest; a stolen voice moves to one of `max_voices` fade slots and fades out over `voice_steal_fade_ms` (default 2 ms) instead of cutting. With every fade slot busy, the slot closest to the end of its fade is reused. A released voice (not one held by a pedal) still sounding after `tuning.release_tail_limit_ms` fades out the same way.
- **Effects (Phase 1)**: a stereo algorithmic reverb (an 8-line feedback-delay network; type presets Room, Hall, Stage, Plate), a stereo chorus (and a flanger variant), both as shared send effects fed by CC91/CC93; on the master, a 3-band EQ (gains `sound.eq_low_db`, `sound.eq_mid_db`, `sound.eq_high_db`) and a compressor/limiter with a brick-wall ceiling at `sound.limiter_ceiling_db` (default −0.3 dBFS). The reverb and chorus types are `sound.reverb_type` and `sound.chorus_type`. Phase 4 adds an insert effect per keyboard part (rotary speaker, amp simulation, delay, distortion, phaser; `sound.inserts`, kept by registrations).
- Sample rate: the synth renders at the device rate; samples of another rate are played with the pitch ratio folded in (no separate resampling step).

### 4.5 Style and song sequencers

- A `Style` holds, per section, per part, a tick-sorted array of events relative to the section start, the section length in ticks and its time signature, and the part's chord table entry. Loading converts everything ahead of time so the render only walks arrays.
- Tick → frame conversion uses the current tempo and the file's division; tempo events inside a style section are ignored (the style tempo is the user's tempo), tempo events in a song are followed and scaled by the user's tempo ratio (Phase 3).
- Section lengths in real files are sometimes a few ticks off a whole number of bars (mostly fills and endings); the parser keeps the length as written and warns, and the sequencer rounds a section to the nearest whole number of bars (at least one) when it plays it.
- The sequencer keeps a fixed-size table of sounding notes per part (to release on stop, mute, section change and R31), sized from config.

### 4.6 Control input (`fk-control`)

- All MIDI input ports are opened at start (configurable list), hot-plug is polled by the services thread every `midi.rescan_ms` (default 2000), and a reconnected port reopens on its own.
- **Bindings**: any incoming CC, note, or program change from any port can be bound to a `ControlAction` (start/stop, sync start, variation A–D, fill, break, intro 1–3, ending 1–3, tap tempo, tempo ±, transpose ±, accompaniment, part mutes, next/previous registration bank, registration 1–16, store mode, next/previous setlist song, setlist song 1–16, stage mode, panic, …). A CC used as a switch triggers on crossing a threshold (default 64) with hysteresis; this is how the sostenuto and soft pedals of a plain digital piano become switches. A CC can also drive a continuous target from its value: the organ drawbars, and the part mixer's faders (each keyboard part's volume, each style part's and song channel's volume override). **Learn**: select an action, press the control, done (Fauste Player's learn pattern).
- Default bindings for the reference user (editable): soft pedal (CC67) → `NextVariation` (A→B→C→D→A, with the fill of R16 when AUTO FILL is on), sostenuto pedal (CC66) → `StartStop`. Phase 1 ships these two bindings, both stored in config and changeable through Learn.
- **Computer keyboard shortcuts** for every `ControlAction`, with defaults (space = start/stop, F1–F4 = Main A–D, …), remappable (Phase 2; Phase 1 ships the defaults). While the computer keyboard plays notes (`ui.computer_keyboard_notes`), the shortcuts on its note and octave keys rest.
- Local echo (Phase 6, with MIDI output): optionally the keyboard input can be forwarded to a MIDI output port, off by default.

### 4.7 Device loss and errors

- If the audio device disappears (it reports a loss, or asks for no block for `tuning.watchdog_ms`, or for its first block within `tuning.audio_start_grace_ms`), the render keeps advancing on a virtual clock, a thread the conductor starts and stops (Fauste Player's pattern), so the style position stays coherent, and the device is retried every `tuning.reconnect_interval_ms`. A device that comes back at another sample rate is refused before it plays and stays lost until audio is restarted; a restart keeps the render's rate, so a device that only plays at another rate needs that rate chosen in the settings and the app restarted. The UI shows the state.
- MIDI port loss is shown in the status bar and reconnects on replug; held notes, pedals and pitch bend from that port are released, and releases the render's queue refuses are sent again later.
- Xruns are counted and shown.

---

## 5. Files

### 5.1 Style files (`fk-style`)

- A style file is an SMF (format 0) followed by chunks. The SMF part holds marker meta events naming sections (`SFF1`/`SFF2` generation marker, `SInt`, then `Main A`… etc.), the tempo, time signature, and channel events on channels 9–16 (and sometimes others, remapped by the chord table). After the SMF track come `CASM` (one or more `CSEG`, each with `Sdec` — the comma-separated section names it applies to — and `Ctab` entries (generation 1) or `Ctb2` entries (generation 2), plus optional `Cntt`), then optionally `OTSc` (style presets: four SMF-encoded keyboard setups), `FNRc`, and `MDB ` (a song database).
- The parser is **total**: any byte sequence returns either a `Style` or a typed error; it never panics and never allocates more than `limits.max_style_file_bytes` worth of data. A fuzz target covers it.
- Real files do not always declare the track's length exactly (in the reference collection about 4 % put the following chunks one byte later than declared, a few others up to 6 bytes away): when the bytes at the declared end are not a known chunk tag, the parser looks for `CASM` in a small window around that point and records a warning. Chord-table records measured in the reference collection are 27 bytes (`Ctab`, some 29–37) and 47 bytes (`Ctb2`, some 51–57); `Cntt` is 2 bytes and follows the record it extends.
- Unknown chunks are skipped. A section listed in `Sdec` but missing in the track, or a track section without a `Ctab`, gets the default chord table (NTR root transposition, NTT bypass for drums / melody otherwise) and a parse warning.
- `OTSc` is parsed in Phase 5 (style presets). The song titles (search by song title, Phase 2) are in the `FNRc` chunk of `FNRP` records (`parse_mdb`); Phase 1 only skips both.

### 5.2 MIDI songs (`fk-midi`)

SMF formats 0 and 1, `.mid`/`.midi`/`.kar`, running status, all meta events (tempo, time signature, key signature, markers, lyrics, text, track names), SysEx (F0 and F7 forms). Malformed files return typed errors; truncated tracks keep what parsed. Format 2 is rejected with a clear message.

### 5.3 App data (`fk-store`)

In the platform data dir (`directories`), overridable with `FAUSTE_KEYS_HOME`: `config.json`, `soundmap.json`, `registrations/*.json` (Phase 2), `setlists/*.json` (Phase 2), `library.sqlite` (Phase 2, the library's index (styles, and MIDI songs from Phase 3) in `fk-library`, a rebuildable cache), `favourites.json` (Phase 2), `mixes.json` (the part mixer's volume overrides per style and song file, R70), `panel.json` (the panel as last left, R74), `logs/`. Atomic writes (temp + rename), rotating backups, lenient loading, `schema_version` migrations — the Fauste Player store patterns.

---

## 6. User interface (`fk-app`)

### 6.1 Framework and look

egui/eframe like Fauste Player, with its dark theme as the starting point (the same theme constants module, colours adapted where the keyboard UI needs them); the visual design is refined per phase. Every screen works with mouse, touch and keyboard. Phosphor icons. Inter font.

### 6.2 Main screen (Phase 1)

The main screen is laid out as a **cockpit**; the full design is
[`2026-12-20-cockpit-panel-design.md`](2026-12-20-cockpit-panel-design.md).

```
┌──────────────────┬───────────────────────────────────────┬──────────────────┐
│ [♫ Pop Ballad ▾][Song…]│ ♫ Pop Ballad 4/4   Reg 2 · Ballad ● MIDI ● Audio│ [REC][MIC] ✎ ⚙ ⓘ │
│ INTRO [1][2][3] ENDING [1][2][3]│ CHORD                 │ RIGHT 1  ♪ Piano ◀▶│ REGISTRATIONS Bank│
│ MAIN  [A][B][C][D]│ Cmaj7                 │ OCT −0+ FX ARP     │ [1]…[4]          │
│ FILL  [A][B][C][D]│ 9 · 2  ▬▬▭▭           │ RIGHT 2  ♪ Strings │ [5]…[8]          │
│ [BREAK][AUTO FILL]│ TEMPO 76  TRANSPOSE 0 │ LEFT     ♪ Bass    │ ◀ ▶ + STORE FREEZE│
│ PRESET [1]–[4]   │ SECTION Main B  I1 A B C │                 │ PAD [1]–[4][■]   │
│                  │ SETLIST Friday · 2. …        Bank: Friday │ SETLIST ◀ ▶ [Setlists…]│
├──────────────────┴──┬────────────────────────────────────────────────────────┤
│ [ACMP][SYNC START]  │ KEYBOARD       STYLE PARTS                    VOLUME │
│ [SYNC STOP][HARMONY]│ R1 R2 L        Rh1 Rh2 Bass … Ph2             KBD STYLE MAIN│
│ [▶■] [−][TAP][+]    │ faders, a strip display under each (name, value)  │
│      [−][+] TRANSP. │    ON ON       [M][S] under each                    │
│ [REC CHORDS][CHORD LOOP][SECTION] (a row of the transport block)     │
├─────────────────────┴──────────────────────────────────────────────────────┤
│  pitch wheel ▕▏▏▕▏▏▏▕▏▏▕▏▏▏ (88 keys, held keys lit, chord zone tinted)  │
│              ▲ split point (drag)                                         │
├───────────────────────────────────────────────────────────────────────────┤
│ [Computer keyboard][Live staff] Voices 34/256 · CPU 12% · Latency 5.3 ms · Xruns 0 [PANIC] │
└───────────────────────────────────────────────────────────────────────────┘
```

- **Layout.** The style wing (left) and the performance wing (right)
  frame the display; the transport block and the fader bank sit under
  them; the staves, when shown, and the on-screen keyboard run along the
  bottom. The top block takes the height the others leave, so the
  window is used whole; when room is short the faders shorten first,
  then the top block (to what its wings need), then the keyboard, and
  last the staves are cut. No two controls ever overlap.
- **Display.** A glass screen in a bezel gathers the keyboard's state:
  the style and its meter, the registration last recalled and the MIDI
  and audio dots on top; the chord (large), the bar and beat with one
  light per beat of the style's meter (the first in the accent colour),
  the tempo, the transpose, and the section playing and the one waiting
  with a cell per section the style has on the left; a tile per keyboard
  part on the right; the setlist entry and the bank along the bottom.
  Digits are drawn in fixed-width cells, so nothing moves when a value
  changes. With a song in front, it shows the song's name, bar, beat and
  tempo and its lyrics.
- **Keys.** Panel buttons are drawn as keys with a rim and a sculpted
  cap. Only keys that show a state have a light window along the top
  (sections, switches, pads, registrations): unlit, lit, dim (the main
  chosen while stopped), blinking with the beat (pending, waiting),
  flashing on the beat (Start/Stop), red (muted) or blue (soloed).
  Action keys (presets, steppers, arrows, Tap, Reset, Panic, the
  settings' and the setlist editor's actions) have no window. A
  key given a width shrinks its text to fit. Play, pause and stop icons
  are filled.
- **Part tiles.** Right 1, Right 2 and Left each have a tile on the
  display: the sound's family icon and colour, its name and its place in
  its family ("Piano · 2 / 8"), for a part's default sound as for a
  chosen one (beside the part's name when the tile is low); a click opens the picker (or the organ
  panel); ◀ and ▶ step to the previous and next preset across families,
  so a sound can be found while playing; OCT −/+, FX (View for a
  plugin) and ARP (not on Left). A part that is off is dimmed.
- **Fader bank.** Every column has the same width and fader length, with
  a strip display of its name and value under the fader: Right 1, Right
  2 and Left (ON under Right 2 and Left; keyboard parts have no mute or
  solo keys, ON is their mute), each style part with M and S under it (a
  solo plays only the soloed parts, R72), and the keyboard, style and
  master volumes in dB. With a song in front, the song's channels take
  the style parts' place (narrower past eight, paged with ◀ ▶ when a
  narrow window cannot show them all).

- Section buttons show availability (greyed when the style lacks it), the current section (lit), the pending one (blinking) and the fill in progress. Blinking lamps follow the beat, as an arranger's do: on for the first half of each beat of the playing style, or at the style's tempo while stopped. **Sync Start** armed while stopped blinks the same way (waiting for the first chord); **Start/Stop** flashes on every beat while the style runs, in the accent colour on the first beat of the bar.
- The style button opened a file dialog in Phase 1 (on the services thread); since Phase 2 it opens the library browser, whose **Open file…** keeps the dialog.
- A part tile opens a sound picker listing the sound sources' sounds by category (GM program families) with search. With no sound library loaded the picker also adds one (a file dialog on the services thread); otherwise libraries are added in the settings.
- A pitch wheel stands at the on-screen keyboard's left, as on a keyboard: a rubber wheel in its slot, rolled up or down with the mouse to bend the keyboard's pitch (a pointer travel of 40 % of its height bends fully; it sends pitch bend on the input, as the mouse-played keys do), springing back to the centre when let go, and showing the bend the input last sent (a MIDI keyboard's own wheel) while the mouse does not hold it; its ridges and its accent centre mark roll with the bend.
- The on-screen keyboard is drawn as a piano: ivory and ebony keys with depth and shadow, a felt strip under the fallboard, the black keys of each group spread apart as on a piano, a held key sinking as on a piano, always to the keybed (a piano key must reach it for the hammer to fly) and as fast as it was struck: about 12 ms for the hardest note-on velocity, 120 ms for the softest; it rises in 80 ms when let go, and pressure (polyphonic or channel aftertouch, the stronger) presses a held key up to 15 % further into the felt (its front tilts away, so its face shortens and the gap shows the case beneath, and the keys beside a white key shade its sides, its left more deeply as the light comes from the upper left; the black keys beside it cast a longer, darker soft shadow on it the lower it stands, and a black key going down casts a tighter, fainter one) and keeping its ivory or ebony blended with the accent colour, and white keys about five and a half times as long as they are wide (60–200 points, within the room left). Every view keeps a margin from the window's edges (wider on the stage view), and windows open centred.
- The on-screen keyboard plays: the mouse presses a key (lower on the key is louder) and drags to glide, and a switch in the status bar makes the computer keyboard a piano (home row white keys from middle C, the row above black keys, Z and X for the octave). These notes are live input like a MIDI keyboard's, through the input hub's `play`, and are let go when the window loses the focus or the board is hidden (stage mode, settings).
- Chord names and tempo are written in plain characters the interface font has (`Bb`, `F#m7b5`, `120 BPM`).
- The status bar shows sound substitutions ("3 sounds substituted ▸") with a list.

### 6.3 Settings (Phase 1)

Laid out as cards that fill the window: [`2026-12-30-wide-settings-editor-design.md`](2026-12-30-wide-settings-editor-design.md).

Audio (backend/host, device, sample rate, buffer size, measured output latency, real-time priority state), MIDI (input ports, touch response with a curve preview; local echo comes with MIDI output in Phase 6), Controls (Phase 2: switch threshold, hysteresis, debounce; every bindable action's MIDI control and computer key, with learn, remove and reset; Restore all defaults), Arranger (chord mode, split point, sync stop, fill on change, late-fill threshold, tempo hold, left hold, bass inversion, tap tempo), Sound (sound sources: add/remove SF2/SF3/SFZ files, memory used; sound map: view substitutions, edit an entry by picking a sound; max voices; reverb and chorus type), Interface (language, scale).

### 6.4 Panic isolation

As in Fauste Player: the UI runs inside a panic boundary; a UI panic writes a crash report, keeps the audio running and shows a recovery screen. The render never panics (lints + `get` instead of indexing).

---

## 7. Errors and logging

`tracing` with a rotating file log in the data dir. Never logs on the audio thread: the render counts and the conductor reports. Every untrusted input (style files, SMF, SoundFonts, SFZ, samples, state files) degrades to "not available" with one log line and a visible message, never a crash.

---

## 8. Testing strategy

- **`fk-model`:** one test per rule in §3 (named `rN_…`); chord recognition over every type × root × inversion; `transpose_note` golden tables (R30); `proptest` properties: no note-on without its note-off after any sequence of zone/part/split changes, section transitions always land on bar lines.
- **`fk-midi` / `fk-style`:** generated fixtures (writer helpers in a test-support module build SMFs and `CASM` chunks byte by byte); fuzz targets for both parsers; an `#[ignore]` corpus test that parses every file under `FK_TEST_STYLES` (default `test-data/styles`) and `FK_TEST_MIDI` and reports failures by error kind, never panicking — run locally against the reference collection (about 28 000 files).
- **`fk-synth`:** offline renders of synthetic instruments (sine samples, known envelopes) checking pitch (FFT or zero-crossings), envelope timing to the sample, loop continuity, velocity curves, voice stealing without clicks (a click detector over the buffer), SF2 generator mapping on a tiny SF2 written by a test helper, SFZ parsing of every opcode in the subset.
- **`fk-engine` with the `Offline` backend:** end-to-end "style + chord sequence → MIDI event log" tests (the render can emit the event stream it sends to the synth, frame-stamped) for every section rule; time driven explicitly, no sleeps; `assert_no_alloc` around `process`; a stress test with random commands and input for hours of simulated time.
- **`fk-store`:** round-trip, migration, corrupt-file fallback, atomic-write crash simulation.
- **i18n and config:** the Fauste Player tests (keys match across locales; defaults validate; clamping warns).
- **UI:** `egui_kittest` for the main screen state (buttons reflect the snapshot, commands sent on click), with a recording fake controller.
- **Listening sessions (the reference for playback fidelity).** No recordings from commercial instruments are available, so the golden tests only pin the builder's reading of the format. At the end of Phase 1 the builder prepares a listening script: about 20 styles chosen across the reference collection's folders and both generations, each with a chord sequence that exercises every chord type family, inversions, the key-range blocks of generation 2, and every section transition. An example (`fk-engine/examples/listen.rs`) renders each to a WAV through the real sound map. The maintainer listens and reports faults; each fault becomes a failing test before its fix. Velocity-zone tuning (§4.3) is done in the same sessions.
- **Real devices (manual, per phase):** latency measured with a loopback, the reference piano's pedals bound and working, a one-hour play session with no xruns at 128 frames.

---

## 9. Dependencies (initial set)

`midir` (MIDI I/O), `cpal` (audio), `symphonia` (sample decoding), `rtrb`, `crossbeam-channel`, `arc-swap`, `serde`/`serde_json`, `directories`, `thiserror`, `tracing` (+ subscriber, appender), `eframe`/`egui`/`egui_extras`, `egui-phosphor`, `rfd`, `fluent-bundle`, `unic-langid`, `sys-locale`, `thread-priority`. Dev: `proptest`, `assert_no_alloc`, `egui_kittest`, `tempfile`, `hound` (writing test WAVs). Phase 2 adds `rusqlite`; Phase 4 adds `clack-host` (CLAP). Versions are pinned in each plan after checking crates.io; the Fauste Player workspace versions are the starting point. A crate that parses SF2 or SMF may be adopted only if it never panics on bad input and has no `unsafe`, else the parser is written in-house (the default assumption: in-house parsers, which are small and fuzzable).

---

## 10. Workflow and repository

### 10.1 Process

The same as Fauste Player (`CLAUDE.md` of this repository is the canonical guide): superpowers skills (brainstorming → spec, writing-plans → plans in `docs/superpowers/plans/YYYY-MM-DD-phaseN-planM-<topic>.md`, executing-plans, TDD with every new test failing first, systematic debugging, verification before completion, code review at the end of each plan), progress ledgers in `.superpowers/sdd/<plan>/progress.md` with `Ruling:` lines.

### 10.2 Branches and commits

- Conventional Commits (`type(scope): summary`, scopes = crate names without the `fk-` prefix, plus `deps`, `ci`, `docs`), SemVer, Keep a Changelog via release-please once a remote exists.
- Every change on a branch from an up-to-date `master` (`feat/…`, `fix/…`, `docs/…`, `chore/…`, `ci/…`), committed only with fmt, clippy and the whole test suite green.
- **Until a remote exists**, a branch is merged locally with `git merge --no-ff` after the plan's review is done and the suite is green — standing in for the pull request. When the remote is created, the GitHub PR flow of Fauste Player takes over (CI on all three OSes, `gh pr merge --merge --delete-branch`).

### 10.3 Repository files

`CLAUDE.md` (canonical agent guide) and `AGENTS.md` (pointer), `README.md`, `LICENSE` (GPL-3.0-or-later) and `NOTICE` (the section 7(b) attribution term for Fauste Keys: the About window keeps showing "Fauste Keys by Marc Sánchez Fauste" with its link), `.githooks/commit-msg`, `.claude/` hooks (rustfmt on edit, protected files, confidential names with a local list in `~/.config/fauste-keys/forbidden-names.txt`) and review agents (`rt-safety-reviewer`, `docs-sync-checker`), `deny.toml`, CI workflows (written in Phase 1, run once a remote exists), `docs/user` and `docs/technical`.

---

## 11. Roadmap

Priorities run from Phase 1 (highest) to Phase 7. Each phase has its own spec (this document for Phase 1) and one or more plans.

| Phase | Goal | Content (feature list numbers from the brainstorming, in priority order) | Exit criteria |
|---|---|---|---|
| **1. Play with accompaniment** | Press a chord and the style plays | Platforms and audio setup (36, 37); sampler SF2/SF3/SFZ (17); sound map (18); reverb, chorus, master EQ and limiter (19); Right 1/2 and Left parts with split, octave, volume (10); touch response (12); pedals (13); every style file generation and extension (1); sections (2); sync start/stop, tap tempo, auto fill (3); single-finger and fingered chords with bass inversion (4); part mutes, tempo, transpose (6); panic and audio surviving UI failures (28); style opened from a file dialog | On Linux (Windows and macOS build and are checked once a remote with CI exists): a style from each top-level folder of the reference collection plays and follows chords from a MIDI keyboard; every rule of §3 (Phase 1 subset) has its test; key-to-sound latency below 10 ms at 128 frames on Linux (measured with a loopback cable when available, else the device's reported latency plus the buffer); the two default pedal bindings work on the reference piano; the corpus test over the whole reference collection parses with no panic; the maintainer's listening session (§8) finds no blocking fault; all tests green. |
| **2. Stage ready** | A full gig without touching the mouse | Library browser with index, search, favourites, preview, search by song title from `MDB` (7); registrations and banks (24); setlists (25); full bindings editor and remappable shortcuts (26); stage mode: full screen, large touch targets, setlist view (27); designed in [`2026-12-09-phase2-stage-ready-design.md`](2026-12-09-phase2-stage-ready-design.md) | A 10-song setlist played start to end using pedals and a cheap MIDI controller only. |
| **3. MIDI song player** | Play along with MIDI files | Song player with tempo, transpose, per-channel mute/solo, play-along (31); karaoke lyrics (32); songs in setlists; designed in [`2026-12-10-phase3-song-player-design.md`](2026-12-10-phase3-song-player-design.md); done (plans 3.1–3.3) | `~/MIDIS`-style collections play; lyrics follow in time. |
| **4. Better sound** | Close to the high end | CLAP plugins for keyboard parts (and optionally for accompaniment parts) through `fk-plugins` (21); insert effects: rotary speaker, amp simulation, delay, distortion, phaser (20); articulations: release samples, key switches, legato and slide handling from SFZ (15); guided download of recommended free libraries (23); SFZ disk streaming for large libraries; designed in [`2026-12-10-phase4-better-sound-design.md`](2026-12-10-phase4-better-sound-design.md) | A grand-piano SFZ of several GB plays without loading fully; a CLAP instrument on Right 1 with no added latency; a crashed plugin does not stop the audio (out-of-process hosting decided in the Phase 4 spec). |
| **5. Musicality** | The luxury functions | Full-keyboard chord mode (5); style presets from `OTSc` (8); Right 3 (11); harmony and echo for the right hand (14); phrase pads (29); per-song text in stage mode (30); designed in [`2026-12-10-phase5-musicality-design.md`](2026-12-10-phase5-musicality-design.md) | |
| **6. Record and connect** | Record, microphone, external modules | Audio (WAV) and MIDI recording of the performance (34); microphone input with effects, **without vocal harmony** (35); MIDI output of any channel group to external modules, and local echo of the keyboard (38) | |
| **7. Advanced** | When everything else is solid | VST3 hosting (22); score display (33); arpeggiator and drawbar organ (16); style editor/creator (9) | |

---

## 12. Open risks

- **Style playback fidelity** depends on reading the transposition rules exactly; the golden tests (R30) and listening against the reference collection are the guard. Generation-2 details are less documented than generation 1.
- **Sound fidelity** depends on the user's libraries and the sound map; styles written for vendor-specific sounds will be approximations. The substitution report makes this visible instead of silent.
- **Large SFZ libraries** exceed RAM until Phase 4 streaming; the memory limit and the partial-load report keep the app usable.
- **Real-time priority on Linux** needs rtkit or `CAP_SYS_NICE`; without it latency rises and Settings says why.
- **CLAP/VST3 hosting** needs `unsafe` and can crash the process; isolated in `fk-plugins`, with out-of-process hosting evaluated in the Phase 4 spec.
- **Patents:** arranger behaviour described here (chord recognition, pattern transposition, sections) is decades-old public practice; vocal harmony is excluded. Any new feature whose mechanism resembles a recent, distinctive vendor feature is reviewed in its phase spec before it is built.
