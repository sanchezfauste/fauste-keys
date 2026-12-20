# Architecture

Fauste Keys is a Cargo workspace (spec §2.1). Implemented so far:

| Crate | Status | Content |
|---|---|---|
| `fk-model` | partial | `config` (every user value with default and range), `mixer` (the part mixer: `ChannelMix`, the override rule R69; `MixMemory`, the memory per file R70; `MixTarget`), `control` (`ControlAction`, with `FillTo` and `AutoFill`, bindings, `Switch`, default shortcuts, the assignment rules `bind_control`/`bind_key`, `control_owner`/`key_owner`, `default_control`/`default_key`), `note` (`KeySet`, `PitchClass`), `chord` (the 34-type chord dictionary, `Chord`), `recognize` (fingered, single-finger and full-keyboard chord recognition, R6–R10, and the full-keyboard `ChordWindow`), `touch` (`VelocityCurve`, R5), `zones` (`KeyboardRouter`, R1–R3), `section` (`Section`, `SectionSet` with the R20/R22 fallbacks), `transport` (the section state machine, R13–R28 and R73), `tap` (`TapTempo`, R24), `transpose` (`transpose_note`, `ChannelRules`, `retrigger`, R29–R31), `soundmap` (`SoundMap`, request resolution, velocity zones), `insert` (`InsertKind`, `InsertSettings`), `pads` (`pad_key`, R38; the render's `Pads` in `fk-engine` plays four `Phrase`s, read by the loader's `Job::Pad` from the first channel with notes of a MIDI file, on keyboard channels 5–8, started on the sequencer's next beat (`frames_to_beat`), stopped at the end of the bar, with the style, on Panic and `PadsStop`, R39; replaced phrases leave through the garbage queue; telemetry `pads` bits), `harmony` (`HarmonyType`, `EchoValue`, `harmony_notes`, `harmony_velocity`, `echo_velocity`, `echo_frames`, R35–R36; the render's `Keyboard` keeps each held Right 1 key's harmony keys and echo in fixed arrays, ends them with the key, on Panic and on a repeated press, R37, and plays echo repeats in `tick`), `registration` (`Registration`, `PartSettings` with its `insert`, `organ` and `arp`, `Bank`, `FreezeGroup`), `organ` (`OrganSettings`, `drawbar_gain`, R59), `arpeggio` (`ArpSettings`, `Arp`, R60; see [Organ and arpeggiator](#organ-and-arpeggiator)), `setlist` (`Setlist`, `SetlistEntry`), `score` (`engrave`, `estimate_key`, `melody_channel`; see [Score](#score)) |
| `fk-midi` | done for Phase 1; Phase 3: songs and lyrics | `MidiMessage` (live input parsing, wire bytes), `parse_smf` (format 0 and 1, total, with warnings for damaged tracks), `trailing_chunks` (the chunks after the tracks, used for style files), `Song` (merged events, tempo, meter and key maps (`KeyChange`), `Chase` with checkpoints), `Lyrics` (with `melody`, the channel the lyrics' track plays; `LyricLine`, `Syllable`, `decode_text`); `testing::SmfWriter` behind the `testing` feature |
| `fk-library` | Phase 2; Phase 3: songs | `FileKind`, `ScanLimits`, `Index` (SQLite, never fails to open: rebuilt when damaged or of another layout, in memory as the last resort), `scan` (incremental, cancellable, with progress), `search` and `folders`, `fold`; the `fk-library` thread (`spawn_library`, `LibraryRequest`, `LibraryView`) |
| `fk-store` | partial | `AppPaths` (`FAUSTE_KEYS_HOME`), `write_atomic` with backups, `load_config`/`save_config` (lenient, quarantine, newer-version protection), `load_sound_map`/`save_sound_map`, `load_favourites`/`save_favourites`, `load_mixes`/`save_mixes`, `load_banks`/`save_bank`/`bank_file_name`, `load_setlists`/`save_setlist` (both on `named_files`: listing, backups, set-aside, names kept apart), `AppPaths::favourites_file`, `mixes_file`, `library_file`, `plugins_file`, `registrations_dir` and `setlists_dir` |
| `fk-style` | done for Phase 1; Phase 2: song titles | `parse_mdb` (total): the song records of the `FNRc` chunk (`SongEntry`: title, genre, keywords, tempo, meter, Latin-1 text). `parse_style` (total): the track split into sections, the setup events, tempo, time signature, generation, the `CASM` chord-table records (`RawChordTable`, `decode` into `ChannelRules`) and each section's routing per source channel (`SectionData::channels`, `default_channels`); Phase 5: `parse_presets` (total), the `OTSc` chunk's keyboard presets (`Style::presets`, `StylePreset`, `PresetPart`: per keyboard part the bank, program, volume, pan, reverb and chorus sends, from channels 0–3 of up to four `MTrk` tracks; system exclusive skipped). The conductor keeps them with the loaded style and applies one on `ControlAction::StylePreset(n)` (`apply_preset`: each part's sound through the sound map, replacing a plugin, unless it resolves to nothing, and its volume; the accompaniment on; which parts are on is left alone; nothing during a style preview); a track without sounds keeps its preset number; the snapshot's `StyleInfo::presets` counts them; Phase 7: `write_style` (the writer, see [Style editor](#style-editor)), `Style::extra_chunks`, `RawChordTable::encode`, and `edit` (the style editor's edits) |
| `fk-synth` | partial | the instrument model (`Instrument`, `Region`, `Sample` in `f32` or `i16`), DSP units (`dsp`: envelope, low-pass filter, LFO), `Crossfade`, `OffMode`, `stream` (`WavLayout`, `decode_pcm`, `StreamSource`, `Rings`, `serve`), `Voice`, `ChannelState` (with `controller`), `Synth` (voice pool, channel groups, pedals, stealing, retire list), `sf2` (`read_sf2` raw records, total; `load_sf2` into a `SoundBank`, SF3 included), `decode` (WAV, FLAC, Ogg Vorbis), `sfz` (`parse_sfz`, `load_sfz` through a `FileSource`), `fx` (reverb, chorus, master EQ, compressor, limiter, the `Effects` rack, the keyboard parts' `Insert`; `Synth::set_insert`, `set_rotary_fast`), `organ` (`Organ`; `Synth::set_organ`), `LoadOptions`; `testing::{Sf2Writer, WavWriter, MemFiles}` behind the `testing` feature |
| `fk-engine` | done for Phases 1 and 2: the part mixer (`Command::SetMixVolume`, `ResetMix`, `SetMixes`; `RenderCommand::SetMixVolume`; the snapshot's `style_overrides`, `song_overrides`, `mixes`, `mixes_revision`; telemetry `style_volumes`, `song_volumes_low`/`_high` read by `style_volume()`/`song_volume()`), preview, registrations (banks, capture and recall, `SetBanks`, `StoreRegistration`, `AddBank`), setlists (`SetSetlists`, `AddSetlist`, `SelectSetlist`, the edits by file, navigation), stage mode, the bindings editor's `SetShortcuts`, `ConfirmLearn` and `learn_offer` | the render (`Render`, `RenderSettings`, `RenderHandle`, `RenderLink`): the command, input, event and garbage queues (`RenderCommand`, `InputEvent`, `RenderEvent`, `Garbage`), sound-map adjustments per channel (`SoundAdjust`), the keyboard path, the style sequencer with the parts' sounding-note tables and the chord tables' routing, transposition and retrigger rules, Panic, `Telemetry`, the event log; `audio` (`AudioOut` with `restart`, `Device` with `configure`, `DeviceCallback`, `CpalDevice`, the virtual clock); `loader` (`Loader`, `LoadError` with the plugin notices, `SongFile` with its `score`), `score` (`SongScore::from_song`, carried in `SongInfo::score`); `song` (`SongSequencer`, `SongSounds`, `SongRequest`, `SongState`); `sounds` (`Sources`, `resolve_sound`); `editor` (`EditorEdit`, `RecordTarget`, `EditorView`; the conductor's handling is `conductor/editing.rs`, see [Style editor](#style-editor)); `conductor` (`Conductor`, `ConductorHandle`, `Command`, with `SetInsert`, the `RotarySpeed` toggle, `SetPluginWindow`, `SetOrgan`, `SetArp` and the drawbar `ControlEvent::Value`); `stream` (`StreamReader`); `snapshot` (`AppSnapshot` with `rotary_fast`, `keyboard_plugin_windows`, `organs` and `arps`, `Notice`, `AudioHost`, `SongInfo`, `Front`); the `testing` feature re-exports the telemetry setters (`telemetry_set`) for interface tests |
| `fk-plugins` | Phases 4 and 7 | the one crate allowed `unsafe`: `link` (`Link`, `RawEvent`: the shared-memory block protocol), `plugin` (`Instrument`, `Processor`, `scan_file`: either format, by path), `vst3` (`is_vst3`, `scan_file`, `Instance`, `Processor`; `vst3/module.rs` the bundle's library, entry and factory; `vst3/com.rs` the host's objects), `clap` (`scan_file`, `Instance` for main-thread calls and its `Processor` for the audio thread, `WindowParent`, `WindowKind`, `WindowNews`, `PluginInfo`, `PluginError`; `clap/host.rs` holds the host services: the CLAP host side, used only by the helper), `client` (`HostProcess`, `HostStatus`, `WindowNews`, `PluginEntry`, `scan`, `find_plugin_files`, `system_folders`, `read_list`/`write_list`), the `fauste-keys-plugin-host` binary (with its `window` module); `testing::{build_test_artifacts, vst3_bundle}` behind the `testing` feature; `test-sine/` is the Test Sine plugin (CLAP, and VST3 through `test-sine/src/vst3.rs`) |
| `fk-backends` | done for Phase 1 | `AudioCallback`, `Offline` (renders into memory, for tests), `Null` (a thread that keeps time without a device), `CpalBackend` (`hosts`, `output_devices`, `plan`, `start`), `CpalStream` (errors, xruns, loss, real-time refusal), `classify` |
| `fk-control` | done for Phase 1 | `InputHub` (bindings, switches, learn, `ControlEvent::Value` for continuous actions (drawbars, the part and channel volumes), held notes, pedals and pitch bend per port, released on port loss; `retry_pending`; `play` and `release_local` for the app's own keyboards), `Ports` (open, rescan, reconnect) over a `MidiSystem`, `MidirSystem` |
| `fk-app` | done for Phases 1 and 2 | `cli`, `session` (`Session`, `Devices`, `Dialogs`, `AudioList`, `ServiceRequest`, the services thread), `first_start`, `start_app`, `logging` (`RotatingFile`), `crash` (`Reports`, the panic hook), `i18n` (Fluent, `notice_text`), `dialogs` (`RfdDialogs`), `ui` (`Controller`, `Shell`, `AppUi`, the cockpit (`ui/wings.rs` with the style and performance wings and the transport block, the central display `ui/display.rs`), the panel keys (`ui/key.rs`: a sculpted cap with a light window whose `Look` sets its lamp), sections, the fader bank (`ui/parts.rs`) with the parts' FX panel, `ui/tone.rs` (the drawbar organ and arpeggiator panels; the sound picker offers the organ), the style editor (`ui/editor.rs`, `View::Editor`, with the note grid `ui/grid.rs` and the rules panel `ui/rules.rs`), the mixing-desk fader (`ui/fader.rs`, every volume), the pitch wheel (`ui/wheel.rs`), on-screen keyboard, status bar, sound picker, shortcuts, About, the library browser (`ui/library.rs`), the registrations (`ui/registrations.rs`), the setlist keys and editor (`ui/setlists.rs`), the stage screen (`ui/stage.rs`), the song's wing and channels (`ui/song.rs`), lyrics (`ui/lyrics.rs`), the score and the live staff (`ui/score.rs`, with the `fonts::music()` family), `settings` with its seven tabs); the session loads the registration banks, setlists and part mixes and the services thread saves them |

Dependency direction: `fk-app → every other crate but fk-plugins`; `fk-engine → fk-synth, fk-style, fk-midi, fk-model,
fk-backends, fk-plugins`; `fk-plugins` depends on nothing internal (only `fk-engine` may depend on it); `fk-backends → fk-model`; `fk-control → fk-midi, fk-model`; `fk-store → fk-model`;
`fk-library → fk-style, fk-midi, fk-model`;
`fk-style → fk-midi, fk-model`;
`fk-synth → fk-midi, fk-model`;
`fk-midi` depends on nothing internal; `fk-model` depends on nothing internal.

## Library

`fk-library` keeps a cache of every style file and MIDI song under
`library.folders` in `library.sqlite` (`PRAGMA user_version` 2; an
index of layout 1 is rebuilt).
Losing it loses nothing: it is deleted and rebuilt when it does not open,
is not a database, or has another layout.

- **Tables.** `files` (path, root, first-level folder, name, size,
  modified time, parsed or not with the error, tempo, meter, the folded
  name and folder, and `kind`: 0 a style, 1 a MIDI song, with a song's
  title, bars, lyrics flag and folded title) and `songs` (the `FNRc`
  records of each style: title, genre, tempo, and the folded title,
  genre and keywords). One table for both kinds keeps the scan, the
  removal of rows and the favourites the same.
- **Scan.** Walks the roots (symbolic links not followed) for the style
  and song extensions (`STYLE_EXTENSIONS`, `SONG_EXTENSIONS`: `mid`,
  `midi`, `kar`; case-insensitive), each read up to its limit
  (`ScanLimits::from_config`: `limits.max_style_file_bytes`,
  `limits.max_smf_bytes`; a song is parsed with `parse_smf`,
  `Song::from_smf` and `Lyrics::from_smf`), and parses only files
  whose size or modified time changed, 500 per transaction, reporting
  progress every 100 entries, while walking too (`done` 0, so a search
  is answered and a cancel is seen during a long walk). Rows under a root
  no longer listed go; rows under a root that cannot be read, or one of
  whose folders cannot be read, stay (an unplugged disk keeps its
  styles; logged once per root). A file that cannot be read (as opposed
  to parsed) is not written and is tried again next scan. A cancelled
  scan removes nothing.
- **Search.** The query is folded (`fold`: lowercase, Latin accents to
  ASCII, other characters to one space) and split into words; every word
  must appear (`instr`, so `%`, `_` and quotes are plain text) in the
  name, the folder or a MIDI song's title, or else in one of a style's
  songs. Order: names starting with
  the first word, then names holding every word, then folder matches,
  then song matches (with the song shown), by name within each; at most
  `library.max_results`. An empty query lists by name. Filters: the kind
  (`Query::kind`: styles, songs, or both), one first-level folder, or a list of favourite paths; a favourite the index
  does not hold (file or folder gone) is listed after the others, failed,
  when its file name matches.
- **Thread.** `spawn_library` starts `fk-library`, which owns the index
  and takes `LibraryRequest`s (`Rescan`, `Search { seq, .. }`,
  `Shutdown`). Waiting requests are merged: the last search, the last
  rescan, and shutdown wins. Every 100 files a scan answers the newest
  search from the rows written so far, and a newer rescan or shutdown
  cancels it. The UI reads one `LibraryView` (`ArcSwap`): scan progress,
  counts, folders, the results and the `seq` they answer, and the last
  finished scan.

## Real-time functions

The [render](#the-render) runs on the audio thread, and with it
`recognize`, `VelocityCurve::apply`, `KeyboardRouter`, `KeySet`,
`Transport` (`TapTempo` runs on the conductor) and `fk_model::transpose`
(`transpose_note`, `ChannelRules::plays` and `rules_for`, `retrigger`),
and `fk-synth`'s `Synth::handle`, `shift_note`,
`set_instrument`, `render`, `retire_into` and `keep`, `Voice`, `ChannelState` and the `dsp` units
(see [Synth](#synth)). They use fixed-size data (`KeySet` is two `u64`s, the
router a 128-entry array) and never allocate; tests check this with
`assert_no_alloc`. `VelocityCurve::Table` holds a `Vec` built off the audio
thread and only read there.

## Chord recognition

The fingered algorithm reads the pitch classes of the held chord-zone keys:
one key is a major chord, one pitch class in several octaves is 1+8.
Otherwise an exact match of a chord type's intervals always beats a match
that needs the optional perfect fifth left out, so F-A-D reads as D minor
(not F6 without its fifth) and 7aug is not read as 7(b13) without its
fifth. Within each kind of match the lowest key's pitch class is preferred
as root, then the earliest type in dictionary order, then the lowest root.
Single finger (the default) takes the highest key as root, unless three
keys form a full triad (C-E-G is C, not G7; only exact major, minor,
augmented or diminished triads, so the one-finger seventh shapes keep
their meaning); with more than three keys
it reads the chord as fingered. It reads the keys when the window below
ends, so a chord struck key by key never passes through one-finger shapes.
Full keyboard (R9) reads every held key, the split ignored while the
accompaniment is on, as fingered, when a window
(`arranger.chord_window_ms`) has passed since the last key-down
and the keys that went down in it make three or more pitch classes
(`recognize_full`), so melody notes over a held chord keep it.
`ChordWindow`, counted in frames, gathers those keys; the keyboard feeds
it and the render advances it after the input of each pass. The chord
zone's press is held back until the window ends, so sync start begins
with the chord. Fingered reads at once. In single finger, releasing every
key before the window ends reads the keys the tap struck.

## Section transport

`Transport` is a value the render will own. The player's requests
(`Request`: start/stop, variations, fills, `FillTo`, break, intros, endings, sync
start and stop, tempo, transpose, part mutes, panic) and the chord zone's
events change it and return an `Action` for the sequencer (`Start`, `Stop`,
or `Enter` a fill part-way through a bar). The sequencer reports every bar
line of the playing section with `bar_line(section_ended)`, and the
transport answers `Continue`, `Switch(section)` or `Stop`. Every change
except an early fill happens on a bar line (R23). Sections a style lacks
are skipped through `SectionSet::main_for` and `fill_toward` (R20, R22).
Part solos (`ToggleSolo`, R72) sit beside the mutes: `silenced()` is
the mutes plus, while any part is soloed, every part not soloed. The
render plays `silenced()`, releases the notes of parts it newly
silences, and `TransportView` carries the solos for the UI. `SetMutes`
(a registration's recall) clears the solos.

Later presses and pending requests follow one rule set: a pending ending
is cancelled only by Start/Stop or Panic; a variation press while a fill
plays or waits retargets that fill; a variation press plays the fill
toward its main only when `fill_on_change` (AUTO FILL, off by default)
is set, else it switches at the bar line; `FillTo(v)` (R73) always
plays the fill toward `v` and then Main `v` (the playing main's own fill
when `v` plays), retargets a fill already playing, only selects `v`
while stopped, switches at the bar when the style has no fills, and
keeps a pending ending; `NextVariation` steps to the next main
the style has; loading a style while running keeps what is pending when
the new style has it (R13).

## Style files

`parse_style` reads the first track with `parse_smf`. Each section runs
from its marker (`Main A`, `Fill In BA`, …) to the next marker or the end
of the track. Events before the first section go to `setup` (R33). Unknown
markers (`Triplet`, `Break AA`) and repeated ones drop their events with a
warning. Meta events inside sections are dropped; the first tempo and time
signature of the track are kept. After the track, the top-level chunks are
walked by their declared lengths. In about 4 % of real files the track's
declared length is off by a few bytes, so when the bytes at the declared
end are not a known chunk tag, `CASM` is searched for 8 bytes before to
16 bytes after that point. Inside `CASM`, every `CSEG` holds an `Sdec`
(the comma-separated sections it applies to) and the `Ctab` (generation 1)
or `Ctb2` (generation 2) records, each optionally followed by a 2-byte
`Cntt` (all of a group's `Cntt` records follow its last table; each belongs to the table of its source channel). Records keep their source channel (byte 0) and part name
(bytes 1–8) and their whole body.

`RawChordTable::decode` turns a record into `ChannelRules` (byte layout
from the community style-format guide, §4.6.3):

- **Shared part.** The destination part (byte 9; outside 9–16 the
  channel is dropped with `ChordTableDestination`), the note mute (bytes
  11–12, bit *i* = root pitch class *i*), the chord mute (bytes 13–17
  big-endian, bit *i* = `ChordType::ALL[i]`, the format's order), and the
  source chord (bytes 18–19).
- **`Ctab` (generation 1).** One set of NTR, NTT, high key, limits and
  RTR (bytes 20–25), used for every source note. NTT 3 ("bass") reads as
  melody with `bass_on`. A following `Cntt` replaces the NTT, in the
  generation-2 encoding.
- **`Ctb2` (generation 2).** The middle range's lowest and highest
  source note (bytes 20–21) and three sets, for the source notes below,
  inside and above it (bytes 22–39). Bit 7 of each NTT byte is "bass on",
  and NTR 2 is the guitar rule. Bytes 40–46 are unknown and ignored.
- **Fallbacks.** A value the guide does not define gets one: NTR becomes
  root transposition; NTT becomes melody, or bypass on the rhythm parts;
  RTR becomes pitch shift; a source type becomes CM7; pitch classes wrap
  mod 12. Each fallback warns once per style (`ChordTableValue`).
- **Routing.** Each section's `channels[source channel]` holds the first
  table of the groups whose `Sdec` names it. A channel those groups do
  not route is not played. A section no group names, or a style without
  `CASM`, uses `default_channels()`: channels 9–16 on their own parts,
  written in CM7, with each part role's usual rules.

On the reference collection, 1,606,805 of 1,612,543 records decode
without a fallback.

## Note transposition

`fk_model::transpose` holds the rules (spec §3.5); the render calls them,
so they are pure and allocation-free. The style-format guide describes
each value in words and gives a few worked examples, but no note tables;
the tables here are this program's reading of those words:

- **Chord scales and voice slots.** Every chord type has a seven-note
  scale (`SCALES`, for melodic lines) and a row of seven chord functions,
  [root, third, fifth, seventh, ninth, eleventh, thirteenth] (`VOICES`).
  A function the type lacks gets a tone it has.
- **NTT.**
  - Bypass returns the note.
  - Melody maps the note's scale degree in the source chord to the same
    degree in the played chord.
  - Chord maps chord functions; a note outside the chord falls back to
    the scale.
  - The minor tables move only the third, and depending on the table the
    sixth, the seventh and the fifth, between major and minor.
  - With `bass_on`, the source root plays the chord's bass note.
- **NTR.**
  - Root transposition moves the whole voicing by the root interval. Roots
    above the high key sit an octave down.
  - Root fixed with the chord table puts each note at the nearest pitch of
    its target class; with any other table the root makes one nearest move
    and the line keeps its shape. With the chord table, the source's three most important tones map onto the
    played chord's in the rotation that moves them least (the guide's C → F
    example: C3 E3 G3 → C3 F3 A3).
  - The guitar rule maps source notes to strings. B, A, G, F, E and D pick
    the strings from high to low, C plays the root and C# the fifth. The
    note's octave picks the fret position, and each string plays its lowest
    chord tone in that position.
- **Limits.** The result folds into the low and high limits by octaves. A
  range narrower than an octave can drop a note (`None`).
- **Mutes (R29).** `ChannelRules::plays` checks the chord's root and type
  against the masks.
- **Retrigger (R31).** `retrigger` says what a sounding note does on a
  chord change:
  - `Keep` when its key does not change.
  - `Release` for stop, or when no octave fits.
  - `Shift` for the pitch-shift rules: the synth moves the voice without a
    new attack.
  - `Restrike` for the retrigger rules, and for the note generator, which
    is not implemented.
  - The "to root" variants aim at the new root nearest to the sounding key.
  - `Sounding::retune` applies a part's decisions together: every note-off
    first (releases and the keys restrikes leave), then all shifts in one
    `Output::shift`, then the restrikes' note-ons.
- **Shared keys.** Two source notes of a part can land on one key (root
  fixed folds B and C onto C under C major). The key is released only when
  the last of them ends: `Sounding` sends no note-off (on a note-off, a
  steal or a chord-change release) while another note of the part still
  holds that key.

The guide's worked examples are tests (`r30_…`), and
`tests/it/golden/transpose_cm7.txt` pins every (NTR, NTT) pair × chord type
× root C, F#, B for the notes of one octave over CM7.

## Synth

`Synth::new` allocates everything the render uses: `max_voices` voices,
`max_voices` fade slots, `groups × 16` channels, a retire list
with room for every voice, every fade slot and every channel's
instrument, and, when `SynthSettings::stream_buffer_frames` > 0, one
streaming ring per voice (`Synth::rings`, see Disk streaming). After that, `handle`, `shift_note`, `set_instrument` and
`render` never allocate (checked with `assert_no_alloc`).

- **Voices.** A `Voice` plays one region of one instrument: 4-point
  Hermite interpolation with loops wrapped inside the interpolation (a
  loop point never clicks), the amplitude envelope, an optional 2-pole
  low-pass filter with its own envelope, vibrato, constant-power pan, and
  sends to the reverb and chorus buses. Pitch and filter are updated every
  16 frames. Loop points outside the sample, or a loop end before its
  start, play as no loop. Send level = the region's send + the channel's
  CC91/CC93, clamped to 1.
- **Envelopes.** Linear attack; decay and release fall 96 dB over their
  time (linear in dB). Times in seconds; sustain is an amplitude 0–1.
- **Channels.** `ChannelState` keeps General MIDI defaults (volume 100,
  expression 127, pan 64, reverb 40, bend range 2 semitones), bank select,
  and the registered parameters 0 (bend range), 1 (fine tuning) and 2
  (coarse tuning); CC6 alone sets whole semitones. CC121 resets
  modulation, pressure, expression, bend, the pedals and the parameter
  selection; CC120 silences the channel (with the steal fade); CC123–127
  release its notes. Gain is `(volume/127)² · (expression/127)²`.
- **Pedals (R4).** With the damper at 64 or more, released notes are held
  until it goes below 64; a half pedal lengthens the release by
  `1 + 8 · damper/64`. Sostenuto holds only the keys down when it was
  pressed. The soft pedal lowers new notes by 3 dB. Held notes release
  even after their channel's instrument was swapped.
- **Groups and "off by".** A region has a `group` and an `off_by` (0 =
  none). A starting region of group G chokes the same channel's voices
  whose region is off by G (hi-hat choke), but not the other layers of
  the same note (a stereo pair), as their `off_mode`/`off_time` say (see
  Polyphony and note-off modes). An SF2 exclusive class c is group c, off
  by c.
- **Per-key state.** Each channel keeps, from `Synth::new`, every key's
  note-on velocity and time, the velocity and key-up time of a release
  waiting for the damper, a round-robin counter and its last key switch.
- **Shift (R31).** `shift_notes(group, ch, pairs)` (and `shift_note` for
  one pair) moves every voice of
  the channel playing a `from` to its `to` without a new attack, all
  pairs at once by each voice's key before the move (so chains and swaps
  keep their notes apart). The sample,
  envelopes and position go on, and the pitch moves by the region's key
  tracking. The key's record moves too, so a note-off of `to` releases
  the voice and one of `from` does nothing.
- **Key index and layers.** `Instrument::new` (and both loaders) list
  each key's regions, so a note-on looks only at those; an instrument
  built without it scans every region. One note starts at most
  `max_voices` layers.
- **Release triggers.** Release regions start on the key's note-off,
  only after a note-on, once per note-on, with the note-on velocity, at
  gain `10^(−rt_decay · t / 20)` (t = seconds the key was held, from
  note-on to note-off). A key released while the damper is down waits:
  its release regions start when the damper lifts (or controllers are
  reset), and a new strike of the key meanwhile drops the earlier one's.
  Release regions gated on the damper itself (`loccN`/`hiccN` with
  N = 64) never wait: they are judged and started at key-up, since such a
  library handles the pedal on its own.
  They play out like a one-shot, since no note-off will end them. CC120,
  CC123–127 and setting a different instrument forget the held and
  waiting keys, so no release sample plays for a note another sound
  started.
- **Trigger and controller conditions.** `First` regions play only with
  no other key of the channel down, `Legato` regions only with one (keys
  held by a pedal alone do not count). A region's `cc_ranges` must all
  hold for the channel's controller values (`ChannelState::controller`)
  when it starts: at note-on, or when its release fires.
- **Gain and pitch terms.** At start a voice's gain takes the region's
  crossfades (`Crossfade::gain`: in/out ramps over keys and velocities,
  equal-power `sqrt` or linear) and `(key − amp_keycenter) ·
  amp_keytrack` dB; its pitch takes `pitch_veltrack · vel / 127` cents.
- **Polyphony and note-off modes.** Before a region starts, the oldest
  voices of its `group` on the channel (of its key, for
  `note_polyphony`), released or not, fade with the steal fade until
  fewer than `polyphony` (`note_polyphony`) remain. Regions without a
  `group` share group 0, so a limit on one of them counts them all. A voice choked by
  `off_by` stops over `off_time` when its region gives one (its release
  scaled to it while it is not yet released; a fade of at least the
  steal fade when it has no release, is already releasing or
  `off_time` is 0), else with its own
  release (`off_mode=normal`, one-shots included) or the steal fade
  (`fast`).
- **Round robin and random.** A region with `seq = (n, p)`, n > 1, plays
  when `counter % n + 1 == p`; the counter counts the channel's note-ons.
  One value r in [0, 1) per note-on (xorshift32, seeded 0x9E3779B9 when
  the synth is built) picks the regions with `lo ≤ r < hi` (hi = 1
  includes 1).
- **Key switches.** Notes in the instrument's `keyswitch` range set the
  channel's switch (and play only regions that cover them); a region with
  `sw_last = Some(k)` plays only while the switch is k. Setting an
  instrument resets the switch to its default.
- **One-shot.** `LoopMode::OneShot` plays to the sample's end; note-off
  and the damper do not release it (all-sound-off and stealing still fade
  it).
- **Stealing.** With the pool full, the victim is the oldest released (or
  fading) voice, else the quietest, else the oldest. A voice in its delay,
  attack or hold counts at its peak level, so a note that just started is
  not taken for the quietest, and the other layers of the note being
  started are taken only when nothing else is left. The victim moves to a
  fade slot (one per voice, so a whole pool stolen at once still fades)
  and fades over `tuning.voice_steal_fade_ms`; if every fade slot is busy,
  the one closest to the end of its fade is reused, and with a fade of 0
  the victim is cut. A released voice (time held by a pedal does not
  count) still sounding after `tuning.release_tail_limit_ms` fades the
  same way.
- **Instruments in and out.** `set_instrument` returns the previous
  instrument for the caller to drop off the audio thread. Voices hold an
  `Arc<Instrument>`; when a voice ends its instrument goes to the retire
  list (once: an instrument already listed only has its count lowered).
  The render hands the list to its garbage queue after every batch of
  commands and input and after every render (`retire_into`, which stops
  when the queue is full and keeps the rest for the next block); `keep`
  puts an instrument the caller cannot drop into the list. If the list
  were ever full, the `Arc` would be dropped in place (freeing it on the
  audio thread if it was the last reference) and `retire_overflows`
  counts it.
- **Program changes.** `handle` returns `SynthEvent::ProgramChange` with
  the bank (`MSB · 128 + LSB`) and program; resolving that to a sound is
  the sound map's work (Plan 4).

## SoundFont loading

`read_sf2` reads the RIFF structure into raw records: the header lists
drop their terminal records (`EOP`, `EOI`, `EOS`), bags and generators
keep theirs (the terminal bag closes the last zone). A `pdta` chunk that is
not a whole number of records is an error; a RIFF size past the end of the
file reads what is there. `load_sf2` turns each preset into one
`Instrument`:

- The first zone of a preset or instrument without its link generator
  (instrument or sample) is the global zone, the default of the others.
  Preset generators are added to the instrument's; key and velocity
  ranges intersect (an empty intersection makes no region). Generators
  that only make sense in instruments (address offsets, sample modes,
  exclusive class, root key, fixed key and velocity) are ignored on
  presets.
- Units: timecents `2^(t/1200)` seconds; attenuation centibels → `−cB/10`
  dB; volume sustain centibels → `10^(−cB/200)`; modulation sustain in
  0.1 %; absolute cents → `8.176 · 2^(c/1200)` Hz; pan and sends in 0.1 %.
  The filter is off at 13500 cents or more (unless the modulation envelope
  lowers it). The default modulators are fixed: velocity → gain on the
  concave 96 dB curve (gain `(v/127)²`, so velocity 64 is about −12 dB), velocity → cutoff −2400 cents, CC1 and channel
  pressure → vibrato depth (50 cents at full), CC7/CC11/CC10/CC91/CC93 and
  the pitch wheel through the channel.
- Reported, not applied: the modulation LFO, modulation envelope to
  pitch, key-number envelope scaling, fixed key and velocity (one
  `IgnoredGenerator` per operator) and modulators beyond the defaults
  (`IgnoredModulators`).
- Samples are mono, loaded once per file and shared by the instruments
  that use them, counted against `limits.max_sample_memory_bytes`; past
  it, their regions are dropped (`MemoryLimit`). A sample past the sample
  data or in ROM (`SamplePastData`) drops its regions. An SF3 sample (kind
  bit `0x10`) holds Ogg Vorbis bytes at byte offsets `start..end` and is
  decoded at load; its loop points count from the decoded sample's start.
  One that does not decode is `CompressedSample` and drops its regions.
- A preset whose bags or generators run backwards or past their lists is
  dropped (`BadZone`); since a range ends at the next record's index, a
  lying index can take the preset before it too. A preset with no
  playable region is dropped without a warning of its own, as are presets
  with an SF2 bank above 128 or a program above 127 and zones naming a
  sample that does not exist.
- A file makes at most `limits.max_sfz_regions` regions (the limit covers
  every sound file format). A preset that would pass it is dropped and
  counted in one `RegionLimit` warning, so a small file whose zones
  multiply cannot exhaust memory.
- `Preset::bank` is the SF2 bank · 128, so General MIDI banks read as
  `MSB · 128` and the percussion bank 128 as 16384.

## Sample decoding

`decode_audio(bytes, ext, max_bytes)` decodes WAV (PCM 8–32 bit and
float), FLAC and Ogg Vorbis through symphonia, with only those formats
enabled. It returns interleaved `f32` values, the rate, one or two
channels (more keep the first two) and a WAV `smpl` chunk's first loop as
`(start, end_exclusive)`. Non-finite values become 0. Decoding stops with
`TooLarge` once the decoded values pass `max_bytes`, so a header
announcing a huge length cannot exhaust memory. Any bytes give samples or
an error (`Unsupported`, `Corrupt`, `Empty`, `TooLarge`).

## Disk streaming

A PCM WAV sample (16-, 24-, 32-bit integer or 32-bit float, mono or
stereo) whose decoded size passes `sound.stream_threshold_bytes` (0
never streams) keeps only its first `sound.stream_preload_frames` frames
in memory, counted against `limits.max_sample_memory_bytes`; FLAC, Ogg
and SoundFont samples always load fully.

- **Loading.** `stream::wav_layout` walks the RIFF chunks through
  `FileSource::read_range` (`DiskFiles` seeks) without reading the data;
  `decode_pcm` turns the preload's bytes into values. The sample's
  `stream` (`StreamSource`: path, layout, preload) is registered under a
  process-wide id (`register`, `lookup`; the entry stops answering when
  the last sample holding it drops, and is pruned when the next source
  registers: never in a drop, which may run on the render). `Sample::frames` counts the whole file,
  `resident_frames` the preload. A region that loops (continuous or
  until release) past the preload loads its sample fully instead, so a
  loop never waits on the disk.
- **Rings.** With `sound.stream_buffer_frames` > 0 the synth builds one
  ring per voice slot (`Rings`, `max_voices` × buffer × 2 values of 4
  bytes). A voice starting a streamed sample takes a ring no other
  active or fading voice holds and asks for frames from
  `max(preload, start − 2)` to the end, with a new generation (`Ring::ask`,
  all atomics: the request is published last with Release). Frames
  before the preload come from memory; later ones from the ring, only
  when the reader serves that generation and has written them (Acquire);
  anything else is silence and one underrun per block, except after the
  reader failed that request (the file is gone or short): then it is
  the end of the sample, not an underrun. A WAV whose data size runs
  past the file is clamped to the file. The rings are reserved with
  `try_reserve` (none when memory is short) and limited by the config to
  256 MiB together. After each block
  the voice releases the frames it no longer needs. With no ring free a
  voice plays its preload, then silence.
- **Reader.** `stream::serve(rings, files, failed)` is one pass: each
  ring with a request gets up to 4 096 frames, never more than the
  buffer ahead of the voice; a request that changed restarts from
  nothing; a short or failed read stops that request and reports the path
  once per request. `fk-engine`'s `StreamReader` runs it on the `fk-stream` thread
  (sleeping 1 ms when a pass reads nothing), logs each failed path once, and
  publishes `stream_frames` and `stream_underruns` in the telemetry. The
  render starts it with the synth (`RenderHandle::stream`, kept in the
  conductor's link) and it is joined on drop.

## SFZ loading

`parse_sfz(root, include, max_bytes)` turns text into one opcode list per
region:

- Comments `//` to the end of the line and `/* … */` (across lines);
  headers `<control> <global> <master> <group> <region>`; any other header
  is reported (`UnknownHeader`) and its opcodes ignored. A value runs to
  the next `name=`, header or the end of the line, so paths may hold
  spaces. Text that is neither is a `BadLine` (the first 64 reported).
- `#define $NAME value` replaces the whole identifier `$NAME` in later
  lines; an undefined `$X` stays as written. `#include "path"` reads
  through the caller's function, in place, at most 16 levels deep
  (`IncludeTooDeep`, which also stops a cycle). An include that cannot be
  read, or that `load_sfz` finds larger than the text limit, is reported
  as `IncludeMissing` and skipped.
- A region's opcodes are control ← global ← master ← group ← region, each
  name once at its most specific value. A new `<global>` resets the
  master and group values, a new `<master>` the group values.
- Bounds: all text read counts against `limits.max_sfz_text_bytes`; the
  bytes inheritance copies into regions and `$` substitution adds count
  against four times it (`TooLarge`; the rest is not read). Repeated
  warnings are reported once, in linear time.

`load_sfz(path, files, opts)` reads the file and its includes through a
`FileSource` (`DiskFiles`, or `MemFiles` in tests) and makes one preset
(bank 0, program 0, named after the file stem):

- Units: `volume` dB; `pan` −100..100 → −1..1; `ampeg_*` seconds,
  `ampeg_sustain` % → /100; `pitch_keytrack` cents per key; `transpose`
  semitones plus `tune` cents; `cutoff` Hz; `resonance` dB; `fil_veltrack`
  cents at velocity 127 (the cutoff is raised by it and lowered back as
  velocity falls); `loop_end` inclusive; `offset` → start. Keys are
  numbers or note names (`c4` = 60, `#` sharp, `b` flat, octave −1..9).
- Articulations (Phase 4): `trigger=first|legato`; `loccN`/`hiccN`
  (N and value 0–127; one range per controller, lo 0 and hi 127 by
  default); `xfin_lokey`/`xfin_hikey`, `xfout_lokey`/`xfout_hikey` (keys),
  `xfin_lovel`/`xfin_hivel`, `xfout_lovel`/`xfout_hivel`, `xf_keycurve`
  and `xf_velcurve` (`power` by default, or `gain`); `amp_keytrack` dB per
  key (±96) around `amp_keycenter` (default 60); `pitch_veltrack` cents
  (±9600); `polyphony` and `note_polyphony` (1–256); `off_mode`
  (`fast` by default, `normal`) and `off_time` (0–100 s).
- Defaults: keys 0–127, `pitch_keycenter` 60, `pitch_keytrack` 100,
  `amp_veltrack` 100; `loop_mode` is `loop_continuous` when the sample
  file declares a loop, else `no_loop`. `amp_velcurve_N` points make a
  velocity table, interpolated linearly, with 0 → 0 and 127 → 1 where the
  file gives none.
- Samples: backslashes become slashes; paths resolve from the `.sfz`
  file's folder plus `default_path`. Each file is decoded once and shared
  by its regions, counted against `limits.max_sample_memory_bytes`
  (regions past it are counted in one `MemoryLimit`). A file that cannot
  be read (`MissingSample`) or decoded (`UndecodableSample`) is reported
  once and its regions dropped.
- Reported: unknown opcodes once per name with how many regions used them
  (`UnknownOpcode`), values this version cannot use once each
  (`UnsupportedValue`: `fil_type` other than `lpf_2p`, which leaves the
  region unfiltered; generated samples such as `*sine` and
  `on_locc*`/`on_hicc*` controller triggers, whose regions are dropped).
  `release_key` plays as release.
  A region with `key=-1` or `hikey=-1` (kept off the keyboard) is dropped
  without a warning before its sample loads; `lokey=-1` reads as 0.
  Regions past `limits.max_sfz_regions` are dropped (`TooManyRegions`).
- Errors: the file cannot be read or is larger than the text limit
  (`Unreadable`), or no region is left (`NoRegions`).

## Effects

The `Effects` rack takes the synth's three buses and writes the output:
dry + reverb return + chorus return, times the master volume, then the
master EQ, the compressor and the limiter. Every unit is allocation-free
in `process` and `set_*`, sized at construction for its largest setting,
and flushes recursive state below 1e-20. Non-finite input values become 0
at the rack's input.

- **Reverb.** An 8-line feedback-delay network: a Householder feedback
  matrix, a one-pole damping low-pass in each line, a pre-delay, and
  decorrelated stereo input and output taps (Hadamard rows). Line lengths
  are `[29.7, 37.1, 41.1, 43.7, 47.3, 53.9, 59.3, 67.1]` ms × size, line
  gain `10^(−3 · len / T60)`. Types (T60 s, damping Hz, pre-delay ms,
  size): Room (0.6, 6000, 5, 0.45), Hall (2.2, 5000, 20, 1.0), Stage (1.5,
  7000, 12, 0.75), Plate (1.8, 9000, 0, 0.55). A new type glides the line
  lengths there over about 0.1 s (fractional reads), so it never clicks;
  a type set before any audio applies at once. Once the lines stay below
  −120 dB with silent input for a whole buffer length, they are cleared:
  the tail ends in exact zeros and silence costs nothing.
- **Chorus.** One modulated delay line per side, sine LFOs 90° apart,
  linear interpolation. Chorus: base 12 ms, depth 2 ms, 0.5 Hz, no
  feedback (at most about 11 cents of detune: a deeper or faster sweep
  sounds out of tune). Flanger: base 2 ms, depth 1.5 ms, 0.25 Hz, feedback 0.5. A
  new type glides the delay there.
- **Master EQ.** A 200 Hz low shelf, a 1 kHz peak (Q 0.7) and a 5 kHz
  high shelf, in the standard biquad cookbook forms, gains
  `sound.eq_*_db`; skipped when flat.
- **Compressor.** Threshold −12 dBFS, ratio 3:1, attack 10 ms, release
  100 ms, stereo-linked peak detector.
- **Limiter.** 1.5 ms look-ahead, 50 ms release; the output never passes
  `sound.limiter_ceiling_db`. The window's minimum gain is a monotonic
  deque in a ring: O(1) per frame whatever the sample rate.

The dynamics constants are engine tuning, not user settings.
`EffectSettings::from_config` gathers the user's values.

### Insert effects

`fx::Insert` is one keyboard part's insert (`fk_model::insert`:
`InsertKind`, `InsertSettings { kind, params: [f32; 4], mix }`). `new`
allocates every kind's state (2 s delay lines, 4 ms Doppler lines, 8
all-pass stages per side); `set` clears the new kind's state when the
kind changes (in constant time: a `DelayLine` reads silence past the
values written since its clear) and crossfades from the old kind to the
new over 10 ms, running both; it never allocates. `process(l, r, fast)`
writes `dry·(1−mix) + wet·mix` in place, flushing denormals and
non-finite values. `silence` (all sound off, CC 120 on the part's
channel, so Panic too) fades the output out over 10 ms and then forgets
the tail.

- **Rotary.** A drive stage (`tanh`), an 800 Hz one-pole crossover, then
  the horn (highs) and the drum (lows) each modulate amplitude and a
  short Doppler delay; slow/fast 0.8/6.7 Hz (horn) and 0.7/5.8 Hz (drum),
  easing over time constants of 1 s and 3 s; the right side is a quarter
  turn later. Parameters: drive, horn/drum balance, depth.
- **Amp.** Bass shelf (200 Hz) and treble shelf (3 kHz), ±12 dB, then a
  1–40× gain into `tanh`, a 5 kHz cabinet low-pass and an output level up
  to 1.5×.
- **Delay.** 10–2000 ms (linear; a new time glides there like tape, at
  most ±50 % in pitch), feedback up to 0.95 through a soft
  clipper, a one-pole tone low-pass (1–12 kHz) in the loop, optional
  ping-pong.
- **Distortion.** 1–100× drive into `tanh`, or a hard clip at ±1, a
  one-pole tone low-pass (1–12 kHz) and a level.
- **Phaser.** 4 or 8 first-order all-pass stages swept between 200 Hz
  and 4 kHz by a 0.05–5 Hz LFO (right side a quarter turn later),
  feedback up to 0.9 through a soft clipper; the mix adds the swept copy
  to the input.

**Routing.** `SynthSettings::insert_channels` (4 from the config) gives
group 0's first channels an `InsertSlot`: the insert and stereo dry,
reverb and chorus buffers of `max_block`. In `render`, a voice on a
channel whose slot is active renders into the slot's buffers; after
every voice, each active slot runs its insert (fast when
`set_rotary_fast` is on or the channel's CC 1 is 64 or above) and adds
the result to the dry bus and, at the channel's CC 91/CC 93 levels, to
the reverb and chorus buses (the voices' own sends on that channel are
dropped). A channel without an insert renders exactly as before.
`Synth::set_insert(channel, settings)` and `set_rotary_fast` change
them; the render applies `RenderCommand::SetInsert { part, settings }`
and `SetRotaryFast` and starts with `RenderSettings::inserts`.

### Organ and arpeggiator

The drawbar organ (R59) is `fk_synth::organ::Organ`, one per insert
channel of group 0, made with the synth: per key nine phase
accumulators at the drawbar footages (a pitch above 5.9 kHz folds down
by octaves), a 3 ms linear ramp at key down and up, a decaying noise
burst for the key click, a percussion sine struck when no other key is
down (one shared envelope, 0.3 s or 1.5 s to −60 dB), and a delay line
of 4 ms swept at 6.9 Hz for vibrato or chorus. `Synth::set_organ`
switches a channel to it: its notes, CC 123 and CC 120 go to the organ,
which renders after the voices into the channel's insert buffer when
the insert is on, else into the dry, reverb and chorus buses at the
channel's volume, expression, pan and sends.

The arpeggiator (R60) is `fk_model::arpeggio::Arp`: a held set in the
order pressed (its capacity is `arpeggiator.max_notes`), a bitset of
keys down for latch, a time in steps and the pattern's origin, so the
first step sounds at the first press. `advance(settings, steps, out)`
emits each note-on and note-off with its offset in steps; swing moves
odd steps late, the gate ends each note at its share of the time to the
next step. The render's `Keyboard` owns one per right-hand part (see
[The render](#the-render)).

### Style editor

`fk_style::write_style` writes a `Style` back as a style file: format 0,
the tempo and time signature, the generation marker, the setup from tick
0 under `SInt` (a later `SInt` restarts it when a setup event goes back
in time), each section after its marker on a bar line, events up to and
including its last tick, then the `CASM` chunk (one `CSEG` per group of
sections sharing chord tables, each record as read) and the other chunks
of the file (`Style::extra_chunks`: presets, song records, unknown ones).
Parsing what it writes gives the same `Style` but its warnings; the
style corpus round trip and the style fuzz target check it.

`fk_style::edit` holds the edits, pure functions on an owned `Style`:
`new_style` (default chord tables, source chord C major seventh, and a
default setup: drum kits on the rhythm parts), `record` (replace or add,
notes ended inside the section, a note-off before a note-on at one
tick), `set_source_chord`, `copy_part`, `copy_section`, `delete_part`,
`delete_section`, `set_bars` (a shorter section drops what lay past its
end and ends the notes still sounding there), `part_setup` and
`set_part_setup` (bank, program, volume, pan, reverb, chorus at setup
tick 0), `part_notes` and `quantise`. A section whose chord table
changes gets a chord-table group of its own (`own_group`), and every
edit routes the sections again from the tables, so what plays is what
is saved.

In the engine, `editor::Editor` (owned by the conductor) keeps the
edited style, an optional source style and the recording; the snapshot
carries an `EditorView` rebuilt after each change. Every edit sends the
whole edited style to the render as a `LoadStyle`. Recording builds a
loop style (the target section alone as Main A, with a click on every
beat on Rhythm 2, or Rhythm 1 while Rhythm 2 records, and the count-in
as Intro A), holds the part's source chord, and sends
`RenderCommand::SetEditorTap(Some(part))`: the render then sends every
input note to that accompaniment part's channel instead of the keyboard
parts, and reports it as `RenderEvent::EditorNote { tick, msg }` with
the tick reached in the Main section and the number of times it came
round (`Sequencer::tick`; none during the count-in). `editor::Recording`
places them on an absolute timeline (lap × length + tick), snaps starts
and ends to `editor.quantise` there (a start snapped to the loop's end
is the next lap's downbeat), and ends a note held over the loop's end
with the section. A key-up the part does not hold (pressed before the
tap) goes to the keyboard parts. Stopping sends `SetEditorTap(None)`;
the render answers `RenderEvent::EditorTapEnded` with where playing
stopped, where held keys end, and the conductor then writes the notes
with `edit::record` and loads the edited style again. `copy_part` and
`copy_section` scale ticks to the edited style's division. While the
editor is open, `open_style` and previews are refused and a library
load already on its way arrives stale; no song opens while recording. Saving (`Command::EditorSave`) writes beside the target
and renames into place; a failure is the notice
`LoadError::StyleNotSaved`. The interface asks for the file on the
services thread (`ServiceRequest::EditorSaveAs`, `EditorOpenSource`).

Plan 7.5 adds `edit::set_part_notes`, `part_rules` and `set_rules`
(R66, R67) and `EditorEdit::{SetNotes, SetRules}`. `Editor` keeps the
style before each change in a bounded history (`editor.undo_steps`,
oldest dropped first; a new change clears the redo list; a recording is
one change; each step is kept as the bytes `write_style` gives, so it
takes about what the file takes), walked by `Command::EditorUndo` and
`EditorRedo` (R68). A stop that does not come from the editor (Start/Stop,
a pedal, a song) ends Play and loads the whole edited style again.
`Command::EditorPlay(Some(section))` loops the section as the loop
style without click or tap, with the C major seventh preview chord until
the player plays one; while it plays, every change reaches the render as
`RenderCommand::ReplaceStyle`: `Sequencer::replace` ends the sounding
notes, takes the new style at once (the old one to the garbage queue),
finds the playing section again, keeps the position and resumes from
the first event at or after it, and sends the setup again. The app's
note grid is `ui/grid.rs` (one `SetNotes` per gesture) and the rules
panel `ui/rules.rs`; the editor screen consumes Ctrl/Cmd+Z (undo),
Ctrl/Cmd+Shift+Z and Ctrl/Cmd+Y (redo) when no text field has the
keyboard.

### The voice chain

`fx::VoiceChain` is the microphone's (Phase 6): input gain, a
second-order Butterworth low cut, a peak compressor (5 ms attack, 150 ms
release), an echo whose 2 s line is allocated in `new`, then the voice
added to both sides of the dry bus and, at its send levels, to the reverb
and chorus buses. A non-finite input sample is taken as silence.
`set(&VoiceSettings)` (a `Copy` view of `MicConfig`) and `reset()`
(forgets the repeats, the envelope and the filter) never allocate.

## Sound map

`fk_model::soundmap` resolves a `SoundRequest { msb, lsb, program, drum }`
through a `SoundCatalog` (spec §4.3). A request is a drum request when
`drum` is set or its MSB is in `sound.drum_bank_msbs`. Order: (1) an
entry with equal MSB, LSB and program whose target is loaded (`Exact`);
(2) an entry with equal MSB and program and no LSB whose target is
loaded (`SameMsbProgram`); (3) General MIDI: a drum request finds bank
16384 at the program, else program 0 of that bank; otherwise bank 0 at
the program (`GeneralMidi`); (4) the first sound of the first source
(`FirstSound`); else `Nothing`. Transpose, volume offset, velocity
zones and key range come from the most specific matching entry (program counts more
than LSB; an MSB-only entry matches every program), whatever level found
the sound. `apply_zones` (allocation-free) lets the first zone holding
the velocity decide: `Play`, `Drop`, or `Remap` linearly with rounding;
no zone leaves it unchanged. The default map (numbers only) remaps MSB 8
velocities 1–100 onto 1–127, drops 101–127 and keys 96 and up (its strum and
fret-noise keys), and names the General MIDI
program of the MSB 8 and MSB 49 programs the reference collection uses, banks that do not number their
sounds by General MIDI (a bass at MSB 8 program 17 would otherwise play an
organ). Each MSB 8 entry repeats the bank's zones and key range, because the most
specific entry's apply. `SoundAdjust::keys` carries the key range to the
render, where `Output::adjust` drops a note-on out of range (and its
note-off) like one a velocity zone drops. `fk-store` reads and
writes it as `soundmap.json` (see [persistence](persistence.md)).

## The render

`fk_engine::Render` is what the audio backend calls (`AudioCallback`).
`Render::new` builds it with every buffer and queue sized from the
configuration and returns the other ends of its queues in a
`RenderHandle`: `commands` (`RenderCommand`, capacity
`tuning.render_queue_capacity`), `input` (`InputEvent`, capacity
`tuning.midi_queue_capacity`), `events` (`RenderEvent`) and `garbage`
(`Garbage`), plus the shared `Telemetry`. A new render is silent and
stopped, with no style and no instrument (rule 10).

`process(out, frames, channels)` renders in passes of at most
`max_block` frames (the device buffer may be larger) and writes left and
right; a mono device gets their mean and channels past the second get
silence. Each pass:

1. hands retired instruments to the garbage queue (before commands can
   take its free slots);
2. applies up to `tuning.max_commands_per_block` commands;
3. plays the input events waiting when the pass began, at its start (a
   flooding port cannot hold the pass past its deadline), and hands off
   again;
4. advances the style sequencer and the song sequencer through the pass;
5. renders the synth to the end of the pass and hands off again;
6. runs the effects rack into the output.

Every message reaches the synth through one function that first renders
the synth up to the message's frame, so style events are sample-accurate.

- **Synth groups.** `KEYBOARD` (0): Right 1–3 and Left on channels 1–4.
  `ACCOMPANIMENT` (1): the eight style parts on channels 9–16. `SONG` (2):
  the song player, 16 channels.
- **Garbage.** Nothing the render lets go of is freed on the audio thread.
  A command that replaces something (`SetInstrument`, `SetTouch`, a
  `LoadStyle` that replaces a style) is held back while the garbage queue
  is full; while it waits only transport commands pass it (Panic never
  waits) and the rest keep their order behind it. An instrument for a
  group or channel that does not exist leaves through the garbage queue
  unused; a style replaced at a bar line waits in a spare
  slot, and further loads wait until it leaves. A stalled conductor
  therefore delays sound changes but never makes the audio thread free
  memory.
- **Keyboard.** The touch curve, then `midi.input_transpose`, then the
  zones (`KeyboardRouter`) decide the parts; each part adds its octave and
  the transport's transpose. A table of the key each part plays for each
  held key sends the note-off to the right part and key whatever changed
  in between. Pedals (CC64/66/67) go to the four keyboard channels; every
  other message goes to Right 1's channel. Chords are recognised when a
  chord-zone key goes down (never on release; in full-keyboard mode when
  the window after the last key-down ends); with `left_hold` off,
  releasing every chord-zone key clears the chord.
- **Arpeggiators (R60).** A key on Right 1–3 with its arpeggiator on
  (`RenderCommand::SetArp`) goes to that part's `Arp` instead of
  sounding, and a bit set per part sends its release there too, whatever
  was switched in between; an arpeggiated Right 1 takes no harmony. The
  arpeggiators step after the echo in each pass, by the pass's length
  over a step's frames (`quarter_frames`: the song's tempo while it
  plays, else the transport's), and play at the pass's first frame; a
  note-off falling in the pass its note-on started in waits, in a list
  sized from `arpeggiator.max_notes`, for the next pass. Switching an
  arpeggiator off, Panic, and the part leaving the zones end its notes
  and the note-offs it left waiting. `RenderCommand::SetOrgan` calls
  `Synth::set_organ` on the part's channel (R59) and marks it in
  `Output`, so the sound map's adjustments of the part's sampler sound
  (transpose, key range, velocity zones) do not apply to the organ.
- **Panic (R27).** Reset-controllers, all-notes-off and all-sound-off on
  every channel of every group; the keyboard and the accompaniment
  release what sounds; the held keys and the chord are forgotten;
  settings stay.
- **Telemetry.** Voices, blocks, load (‰ of the block's duration), tempo,
  bar, beat, section (`Section::index`, `u32::MAX` when stopped), the
  pending section (from `Transport::next`, `u32::MAX` for none), chord
  (root · 64 + type + 1, 0 for none), the held input keys (`keys`, two
  `u64` bit sets), and counters: commands deferred past
  a block, events dropped, garbage waiting, retire overflows, style SysEx
  ignored, style events on foreign channels; and the song's state
  (`SongState`), tick, bar, beat and tempo (BPM × 100, ratio applied);
  the input's last pitch bend (`input_bend`, centred again by a panic),
  which turns the on-screen pitch wheel (`ui::wheel`);
  each held input key's note-on velocity and pressure (`key_velocity`,
  `key_pressure`, 0 for a key that is up; the pressure is the stronger of
  its polyphonic and the channel aftertouch), which move the on-screen
  keyboard's keys (`ui::keyboard::key_depth`);
  the volume each part mixer fader shows, a byte per channel
  (`style_volumes`, `song_volumes_low`, `song_volumes_high`);
  and, from the streaming reader, `stream_frames` and
  `stream_underruns`.
  Queue drops are counted by
  the producers (a full queue refuses the push). A new `Telemetry` reads
  as stopped (section and pending at `u32::MAX`) until the first block.
- **Event log.** `RenderSettings::event_log` pre-allocates a log of the
  messages sent to the synth (`LoggedEvent`: frame since the first frame,
  group, message, and `shifted_to` for a note moved without a new attack,
  R31), kept while it has room. Tests read it with
  `event_log()`.

### The microphone

`fk_engine::mic` holds `MicInput` (the `rtrb` queue of mono samples the
input stream fills), and the `MicDevice`/`MicStream` traits the conductor
opens it through (`CpalMic` over `CpalBackend::start_input`, which takes
`f32` or `i16` input at the output's rate, by `input_preference`). The
render takes the queue with `RenderCommand::SetMicInput` (the one it
replaces leaves as `Garbage::Mic`), switches the voice with `SetMicOn`
(resetting the chain when it comes on) and its settings with `SetVoice`,
and starts with `RenderSettings::voice`. Each pass, `mic_pass` reads
`len` samples before the master effects: it starts once half the queue
is filled, trims by the queue's lowest fill over a window of its length
(so bursty input is not mistaken for drift), and on a late input gives
silence, counts `mic_underruns` and waits for half again. `mic_level` is
the pass's input peak (‰), read whether the voice is on or not.

The conductor's `follow_mic` opens, reopens and closes the microphone as
`mic.*` and the audio host change, mutes the voice whenever a device is
changed or lost (rule 10), retries a refused or lost device every three
seconds, and ignores `ControlAction::Mic` while none is open.

## Lyrics

`fk_midi::Lyrics::from_smf` reads a file's lyrics, off the audio thread
(the loader builds them with the song; the snapshot's `SongInfo` carries
them in an `Arc` with the title):

- **Source:** one track: the one whose lyric events (meta `05`) hold the
  most sung (non-blank, non-`@`) events, unless a track's text events
  (meta `01`) hold more, with at least 8 (`MIN_TEXT_EVENTS`: fewer are an
  instrument name, a code or untimed text). One track only, so lyrics
  copied to a second track do not show twice.
- **Decoding** (`decode_text`): UTF-8 when valid, else Windows-1252 (its
  five undefined bytes dropped); control characters other than `\r` and
  `\n` dropped.
- **Lines:** `\r`, `\n` and `\r\n` end a line (two in a row: the next is
  a paragraph), a leading `/` starts a line and a leading `\` a
  paragraph; `_` is a space; empty syllables and blank lines are dropped.
  A line that never breaks is split at a word boundary past 48
  characters (anywhere past 96); at most 20 000 syllables are kept.
- **Headers and credits:** `@` events are never sung; the first two `@T`
  headers, from any text or lyric event, are the title and the artist.
  Lines sung entirely before the first note-on are credits.
- **Display:** `line_at(tick)` (the last line whose first syllable is
  reached) and `LyricLine::reached(tick)` drive the UI from the render's
  published song tick.
- **Melody:** `Lyrics::melody` is the channel the lyrics' own track plays
  most note-ons on; the score opens on it.

## Score

Notation is a pure function, `fk_model::score::engrave`, from timed
notes (ticks), meters, keys and a quantum to `Score { staves, bars }`:
each `Bar` holds its symbols per staff (`Symbol { at, value, heads, tie,
beam }`, a rest without heads). Time is counted in units, 24 to the
quarter, so every written value is whole; staff positions are diatonic
steps above the bottom line.

- **Quantising:** per quarter-long window of a bar, the notes' starts
  and ends there are snapped to the straight grid or the triplet grid of
  the quantum, whichever moves them less (ties go to the straight grid).
- **Staves:** treble when no note is under A3 (key 57), bass when none
  is over E4 (key 64), else grand, split at middle C; the live staff
  forces grand.
- **Voice:** one per staff: notes starting together form a chord, and a
  chord ends where the next starts.
- **Values:** each note or rest between two points is split greedily
  into written values: a value starts on a multiple of itself (a dotted
  one, of twice its undotted value); one shorter than the beat stays in
  its beat; a longer one starts and ends on beats. Pieces of one note are
  tied, and a note crossing the bar line is tied into the next bar. An
  empty bar is one whole-bar rest.
- **Spelling:** in the bar's key, a pitch outside it is written as a
  sharp in sharp keys and C, a flat in flat keys; an accidental is
  written when the bar's state for that line and octave differs, and
  holds to the bar's end. A key is estimated from the notes when the song
  has none (the key whose scale covers the most sounding time).
- **Beams:** runs of two or more flagged notes within one beat (three
  eighths in compound meters).

`fk_engine::score::SongScore::from_song` gathers each channel's notes
(note-on to note-off, a repeated key ending the note before it, notes
left sounding ending with the song), the meters, the keys and the melody
channel (`melody_channel`: the lyrics' channel, else the highest average
pitch among non-drum channels with notes in a quarter of the bars) on
the loader thread; `SongInfo::score` carries it, `None` in SMPTE time.
The UI (`ui/score.rs`) engraves the chosen channel once per channel and
quantum, packs bars into lines for the width, and draws with shapes and
the bundled Noto Music font (SIL OFL), whose staff space is a quarter of
its em. The live staff keeps its own list of held keys from the
telemetry and engraves the last `score.live_bars` bars each frame.

## Song sequencer

`fk_midi::Song::from_smf` merges every track's channel events into one
array sorted by tick (track order breaks ties; at one tick a note-off
that ends a note from an earlier tick comes first, and a note started
and ended at one tick keeps its order), with the tempo map (500 000 µs per quarter when the file
names none), the meter map (a time signature off a bar line starts at
the next one; 4/4 when none), the length (the last event of any track)
and per channel whether it plays notes and its bank and program at its
first note, and the key map (`keys`: key signatures within −7..=7, in
tick order). SMPTE files count a fixed number of ticks per second. SysEx
and other meta events are left out. A `Chase` records per channel the last
value of controllers 0–119, the registered parameters 0–2 (bend range,
fine and coarse tuning), the program, pitch bend and pressure; the song
keeps one every `CHASE_STRIDE` (1024) events.

`SongSequencer` (in the render, beside the style sequencer) plays the
song on the `SONG` group:

- **Load** (`RenderCommand::LoadSong { song, sounds }`): the song and the
  table of sounds the conductor resolved replace the old ones, which
  leave through the garbage queue; every song channel is reset (CC121,
  CC123) and given the sound of its first note; ratio 100, no mute or
  solo, stopped at the start (rule 10). `SetSongSounds` replaces the
  table (sources or sound map changed) and installs each channel's
  sound again.
- **Timing.** Ticks per frame are `tpq · 10⁶ / µs_per_quarter /
  sample_rate · ratio / 100`, recomputed at each tempo change inside a
  pass; an event sounds at the first frame whose position reaches it.
- **Notes.** A sounding table per channel (`tuning.sounding_notes_per_part`
  notes, the oldest released when full) records the key the song wrote
  and the key that plays (transposed by the transport's transpose,
  except on drum sounds), so note-offs, pause, stop, seek, mute and solo
  end the right keys.
- **Program changes** install the table's sound for (percussion channel,
  bank, program) at their tick; they are not forwarded to the synth and
  the conductor ignores the song group's program-change events. When the
  garbage queue has no room the swap waits (the channel's bit in
  `pending`) and is retried at the start of the next pass, so no
  instrument is ever dropped on the audio thread.
- **Transport** (`RenderCommand::Song(SongRequest)`): `PlayPause` replays
  the chase state and plays from the position, or pauses (notes released,
  CC64/66/67 lifted on every channel); `Stop` releases, resets the
  channels and goes back to the start; `Seek(bar)`, `BarBack` and
  `BarForward` release, reset every channel to the song's start (CC121,
  the sound of its first note), rebuild the chase state from the
  checkpoint before the target (at most 1024 events), and play on if playing, else
  leave the song paused there; `SetTempoRatio` (25–400), `SetMute`,
  `SetSolo` (releasing what no longer sounds and lifting its pedals). At its end the song stops
  at its start.
- **With the style (R34).** A song starting while the style runs sends
  the transport `Request::StopNow` (stop at once, no ending); a transport
  request that starts the style pauses the song; while the song plays,
  input keys do not reach the transport, so sync start cannot start the
  style. Panic stops the song at its start.

## Style sequencer

The sequencer walks the playing section's events at
`tempo / 6000 · ticks_per_quarter / sample_rate` ticks per frame; an event
at tick *t* sounds at the first frame whose position reaches *t*. A bar
is `ticks_per_quarter · 4 · numerator / denominator` ticks, and a section
plays its written length rounded to whole bars, at least one; events past
that length are not played. Tempo changes keep the tick position (R24).

At each bar line the transport decides (`Transport::bar_line`): continue,
switch to another section (sounding notes are released and the new
section starts at tick 0 on that frame), or stop. A transport action
from a command or a key applies at once: `Start` plays from tick 0,
`Enter` (an early fill, R20) starts at the bar fraction and skips the
events before it, `Stop` releases everything. A style loaded while
running is queued and takes over at the next bar-line section change or
stop (an early fill still plays from the style that is playing). A
transpose change moves the chord the accompaniment follows (R25).

Each accompaniment part keeps a table of `tuning.sounding_notes_per_part`
sounding notes, each with its source channel, the key the style wrote, the
key that plays and the velocity. A full table releases its oldest note.
Stop, section changes, a part's mute (R26) and accompaniment off (R2b)
release from it. A style note-off releases the note of the same source
channel and key, at the key it plays.

- **Routing.** An event on source channel *c* follows the playing
  section's `channels[c]`. Its notes play on that table's part, and its
  other messages go to that part's channel. An unrouted channel counts as
  a foreign channel event.
- **Rhythm parts** (destination channels 9 and 10) play as written and
  without a chord. The other parts play only with accompaniment on and a
  chord, at `transpose_note`'s key; a `None` drops the note. A note-on
  whose chord table mutes the current chord does not play (R29).
- **Chord changes (R29, R31).** The render calls `Sequencer::chord_changed`
  whenever it reports a new chord. Every sounding note is then released,
  kept, shifted or struck again as its table's mutes and `retrigger` say.
  A shift goes through `Output::shift`, which maps both keys through the
  channel's sound-map transpose, moves the synth voice
  (`Synth::shift_note`) and logs a note-off of the old key with
  `shifted_to` set.
- **Setup (R33).** The style's setup bar (controllers, banks and programs)
  reaches the accompaniment channels when the style loads (or takes over)
  and at every start. Each source channel goes to the part of the first
  section that routes it (channels 9–16 without one keep their part).
  Notes in the setup bar are skipped; SysEx is counted, not applied.

## Backends

`fk_backends::AudioCallback::process(out, frames, channels)` fills an
interleaved buffer. `Offline` calls it block by block into memory, with
time advanced by the caller (every engine test runs on it); `Null` calls
it from a thread at the device's pace and discards the sound (the
virtual clock of spec §4.7 is `fk_engine::audio`'s own thread instead). `CpalBackend` plays on a device in two
steps: `plan` settles the rate (the configured one when the device has
it, else its default), the buffer (`audio.buffer_frames` when the device
allows it, else its default), the channels and the sample format, so the
render is built for them; `start` plays the callback. Devices that refuse
`f32` get a scratch buffer, allocated when the stream is built, converted
to `i16`, `i32` or `u16`. Stream errors are counted (`CpalStream::errors`).
The cpal backend asks for real-time priority for its callback thread
(cpal's `realtime` feature); a refusal arrives as a stream error and is
reported by `CpalStream::realtime_denied`. Stream errors are classified:
a vanished device, an invalidated stream or a lost host is a loss, an
xrun is counted, a rerouted default device is neither.

## The audio device and the virtual clock

`fk_engine::audio::AudioOut` plays a shared render (`Arc<Mutex<Render>>`)
on a `Device` (`CpalDevice` in the app). The device's `DeviceCallback`
only `try_lock`s the render: on contention, a hand-over in progress, it
writes silence and counts it, so the audio thread never waits. The
conductor steps `AudioOut`: a stream that reports a loss, or that asks
for no block for `tuning.watchdog_ms` (`tuning.audio_start_grace_ms`
before its first block, as a device may take a while to wake), is
dropped, and a virtual-clock
thread (at the highest priority the system allows) renders the same
render at real-time pace, so the style keeps its place; the device is
retried every `tuning.reconnect_interval_ms`; the clock keeps playing
while the device opens and until it asks for its first block. A device that would play at another rate is
refused before it plays a block and not retried until audio is
restarted, and the status says why; a restart reopens at the render's
rate, so a device that only plays at another rate needs that rate chosen
in Settings › Audio and the app restarted. A render that panicked (a poisoned
lock) plays silence. `AudioOut` lets go of the stream before the render,
so the render is never freed on the audio thread; only the device
callback and the virtual clock ever lock it. `ClockMode::Manual` lets tests advance the clock themselves.
The status is logged on change only: one line when a stream starts
playing, one warning per distinct loss reason, and the refusal of
real-time priority once per process.

## Sound-map adjustments

`RenderCommand::SetInstrument` carries a `SoundAdjust`: the sound map's
transpose, its volume offset as a channel gain (`Synth::set_channel_gain`)
and a 128-entry velocity map built from the velocity zones (0 drops the
note). `Output::emit` applies it to every note-on of the channel and
records the key it played, so the note-off ends that key even after the
sound changes; a key sounding twice is ended at the current transpose.

## The part mixer

The faders on the style parts and the song channels (R69–R71,
`docs/superpowers/specs/2026-12-16-part-mixer-design.md`) work on CC7.
`Output` keeps a `fk_model::mixer::ChannelMix` per channel group: every
CC7 the style or song sends through `Output::emit` is recorded as that
channel's file volume, and replaced by the override while one is set
(`ChannelMix::file_volume`). `RenderCommand::SetMixVolume` sets or
clears an override (`Output::set_mix`) and plays the volume it gives at
once; the MIDI output gets the same mixed volume, so a group routed
only out follows its faders.
`Render::publish` packs the volume each fader shows into telemetry, one
byte per channel (`style_volumes`, `song_volumes_low`, `song_volumes_high`),
so a fader follows the file without the snapshot. The keyboard group
keeps its own CC7 path (`SetPartVolume`).

The conductor holds the overrides of the loaded style and song
(`style_overrides`, `song_overrides` in the snapshot) and the
`MixMemory` of every file (R70). A style or song that loads gets its
remembered overrides, or none, sent for every channel, so a preview and
its end, a registration's style and a library pick all go through the
same path. A change remembers the file's overrides at once; once the faders have
rested for `tuning.mix_save_delay_ms` (or at `Command::Shutdown` with
one still moving) the conductor publishes the memory in the snapshot
and bumps `mixes_revision`, so a controller moving a fader writes
`mixes.json` once and a large memory is not copied on every move; the
services thread saves on that revision. Nothing is published before
`SetMixes` has brought the memory read at start, and lowering
`mixer.remembered_files` trims the memory (`MixMemory::set_limit`). A registration's
`style_volumes` and `song_volumes` (`None` in files stored before the
mixer) become the remembered mix of its files on recall (R71). The
continuous actions `PartVolume`, `StyleVolume` and `SongVolume` come in
as `ControlEvent::Value` like the drawbars.

## The loader and the sound sources

`fk_engine::loader::Loader` runs `tuning.loader_threads` threads for
sound sources and one for styles, so a style never waits behind a
library (or runs inline on `poll`, in tests). Dropping it skips the
jobs still queued and does not join its threads, so a load in progress is
not waited for (quitting never waits for a large library). A style is read up to
`limits.max_style_file_bytes` and parsed; a sound file is an SF2/SF3
(read up to the sample budget plus the SFZ text limit) or an SFZ, loaded
within the memory left of `limits.max_sample_memory_bytes`. Errors, files
over their limit and parser panics come back as a typed `LoadError`: too
large, over the sample memory limit, not found, no permission, not a
sound file, unreadable, invalid, or (for state files) damaged.
`fk_engine::sounds::Sources` holds the loaded files in priority order and
is the sound map's `SoundCatalog`; sources are named by file name, case
ignored. The conductor loads sources one at a time, in the configured
order, each within the memory the ones before it left.
`resolve_sound` turns a request into an instrument, its
`SoundAdjust` and the fallback level.

## CLAP instruments

A keyboard part can play a CLAP instrument instead of its sampler
sound (`sound.keyboard_plugins`, `PartSettings::plugin`; the sampler
sound stays as the fallback). Each plugin runs in a
`fauste-keys-plugin-host` process, so a crash or a stall costs only its
part.

- **The link** (`fk_plugins::link`). One mapped file per plugin of
  32-bit words, every one accessed atomically: a header (magic, version,
  `max_block`, `max_events`, the `request` and `done` sequence numbers,
  frames, event count, stop), the block's events (frame; status, data
  and length packed), and two channels of `max_block` `f32` bits. The
  app side (`is_idle`, `begin`, `push_event`, `request`, `wait`,
  `read_audio`, `stop`) never allocates or takes a user-space lock;
  `wait` spins until a deadline, and `request` makes one non-blocking
  system call, the host's wake-up (`wake`): a futex wake on the shared
  `request` word on Linux (no sleeping lock), a named semaphore on
  Windows (the link header carries its process id and number), and on
  macOS a named pipe beside the link file written with `O_NONBLOCK`
  (the kernel briefly serialises it with the helper's read; the
  address-based waits that avoid this are recent or private there). The host spins 50 µs, then
  waits on the wake-up in the kernel (checking for a stop every 20 ms),
  as sleeping in short steps wakes milliseconds late on a busy system;
  without a wake-up it falls back to yielding, then 100 µs sleeps. The
  helper's audio thread asks for real-time priority
  (`audio_thread_priority`, best effort).
- **The helper.** `scan <file>…` prints one JSON line per instrument
  (`clap::scan_file`); `run --link --plugin --id --rate --block` loads
  the plugin (`clap::Instance`: entry, factory, `init`, `activate`),
  prints `ready` or `error <text>`, and runs two threads, as CLAP's
  thread rules ask. The audio thread serves the link through a
  `clap::Processor` (`start_processing` on its first block,
  `stop_processing` when it ends; notes as CLAP note events, other
  channel messages as MIDI events; the first output port's first two
  channels). The main thread answers stdin's `state`, `load <base64>`,
  `show` and `hide`, and runs the host services a plugin asks for
  (`clap/host.rs`: thread check, timers, file descriptors to watch on
  Unix through `poll`, main-thread callbacks, window requests) every
  5 ms or sooner. It ends on `quit` or when the link is stopped, and
  500 ms after stdin closes (the app is gone) even if the plugin hangs;
  a scanning helper watches its stdin the same way. A failed `init` or
  `activate` undoes only the steps that succeeded.
- **The window** (the helper's `window` module). `show` creates the
  plugin's view for the system's window API (X11, Win32, Cocoa) and
  puts it in a winit window of the helper's, titled with the plugin's
  name, sized by the plugin (pixels; logical points on macOS) and
  resizable when it says so; the event loop is made on the first
  embedded window (X11 forced on Linux, so a Wayland desktop uses
  XWayland) and pumped by the main loop. A plugin with only a floating
  window opens that. Resizes go both ways (`adjust_size`, `set_size`;
  the plugin's `request_resize`; a fixed-size view and a minimised
  window's zero size are left alone). On Windows and macOS a floating
  window gets the event loop too, whose pump dispatches its messages.
  The close button, `hide` and the
  plugin's own `closed` all end in `window closed` (view destroyed
  before its window); `window shown` and `window error <text>` answer
  `show`. The client keeps `window …` lines apart from the state and
  load answers (`HostProcess::take_window_news`).
- **The render** (`plugin_out`). `Output::emit` sends a plugin part's
  notes to its `PluginSlot` instead of the synth; CC 0, 7, 10, 11, 32,
  91, 93 and program changes stay with the synth channel, whose state
  gives the mix its level, pan and sends; other controllers, pitch bend
  and pressure go to both. A chunk: `begin` opens each link that is
  idle (events of a block the plugin is still busy with wait in a
  backlog of `tuning.plugin_events_per_block` events, the link's own
  capacity too); after `drain_input`, `signal_plugins` requests the
  chunk; the synth renders the rest; after `finish`, `mix_plugins` waits
  up to `tuning.plugin_deadline_ratio` of the chunk's duration and adds
  the plugin's audio to the dry, reverb and chorus buses at the
  channel's `mods()` and the keyboard group's gain (no insert effect on
  a plugin part). Only the block asked for in this chunk is ever mixed.
  A block not ready in time, or not asked because the plugin was still
  busy at the chunk's start, is silent and counts as a miss;
  `tuning.plugin_misses_to_drop` in a row sends
  `RenderEvent::PluginDropped`. `RenderCommand::SetPlugin` swaps a
  part's link (the old one leaves as `Garbage::PluginLink`) and ends the
  sampler's notes on the channel when a plugin takes over.
- **The conductor** (`plugins::Plugins`). `SetKeyboardPlugin` stores
  the choice and starts a helper (`HostProcess`) on a new link file
  (`create_new`, written whole) in a folder only this user may enter
  (`link::private_dir`, a new name under the temporary directory); a
  saved state is sent right after the start, so the first blocks may
  play before it is restored. Each round polls the processes: a ready
  one is given to the render (`SetPlugin`); one that failed or exited,
  like a `PluginDropped` event for a part that is live, makes the part
  fall back: the link is taken back, the choice cleared and a `Notice`
  (`LoadError::PluginFailed` or `PluginStopped`) shown.
  `SetPluginWindow { part, open }` asks the part's helper for its window
  (only while the plugin plays); `keyboard_plugin_windows` in the
  snapshot follows the helper's news; when the window closes, and for
  every playing plugin at `Shutdown`, the part's state is read back into
  `sound.keyboard_plugins` (a config change, saved; a plugin that does
  not answer in time keeps what was kept before), and a window that cannot open gives `LoadError::PluginWindow`.
  When the helper
  itself cannot start (missing, no link file) the notice shows but the
  choice is kept; a scan without the helper keeps the old list. Processes end on a short-lived thread
  (`HostProcess` drop: `quit`, then kill after 200 ms). Storing a
  registration asks each plugin for its state (up to 500 ms); recalling
  one restarts the part's plugin when it differs. `ScanPlugins` runs
  `client::scan` on a thread (one helper process per `.clap` file,
  `tuning.plugin_scan_timeout_ms` each, at most `limits.plugin_scan_files`
  files) over `plugins.folders`, the system's CLAP folders and
  `CLAP_PATH`; the snapshot carries `plugins`, `plugins_revision`,
  `plugin_scan_running` and `keyboard_plugins_live`. `AddPluginFolder` and
  `RemovePluginFolder` edit `plugins.folders` (kept across `SetConfig`,
  like the library folders). The app keeps the
  list in `plugins.json` and hands it back with `SetPluginList` at
  start. `Conductor::set_plugin_host` chooses the helper (by default the
  one next to the running program).


## VST3 instruments

A keyboard part can play a VST3 instrument the same way (Phase 7): the
helper, the link, the client and the engine do not tell the formats
apart. `plugin::Instrument` (and its `Processor`) forwards to
`clap::Instance` or `vst3::Instance` by the plugin's path: one with a
`.vst3` component is VST3 (`vst3::is_vst3`). A VST3 plugin is kept by its
bundle path, or its single-file module on Windows.

- **The module** (`vst3::module`). The library for this system inside
  the bundle (`Contents/<arch>-linux/<name>.so`,
  `Contents/<arch>-win/<name>.vst3`, `Contents/MacOS/<name>`), loaded
  with its entry (`ModuleEntry` with the library handle, `InitDll`, or
  `bundleEntry` with a `CFBundle`) and its exit called after the factory
  is released.
- **Scan.** Every "Audio Module Class" of the factory; with
  `IPluginFactory2`, an "Instrument" sub-category marks an instrument and
  a class vendor replaces the factory's. The id is the class id as 32
  hex digits.
- **Instance.** The component is created and initialised with the host
  (`IHostApplication`; it makes no objects for the plugin); the
  controller is the component itself or its own class, then connected
  through both connection points, given a component handler and the
  component's state. Buses: the first output stereo (a plugin that
  refuses keeps its own arrangement), the other outputs and all inputs
  inactive with silent buffers, the first event input active; 32-bit
  samples, real-time processing, then active. The controller's MIDI
  mapping is read once into a table per channel (controllers 0–127,
  channel pressure, pitch bend).
- **Processor.** On the audio thread: `setProcessing` when made and when
  dropped; per block, notes into a preallocated `IEventList`, mapped
  controllers and the editor's edits (the handler's `performEdit`,
  taken with `try_lock`) into preallocated `IParameterChanges`, a
  `ProcessContext` that counts samples, then the first output bus's
  first two channels (one channel heard on both sides).
- **State** is `FKV3`, then the component's and the controller's
  streams, each a little-endian length and its bytes.
- **View.** `createView("editor")` for the system's window type, a frame
  (`IPlugFrame`) that reports resizes, and on Linux the frame's
  `IRunLoop`, whose descriptors and timers the main loop's `tick` serves.

## The conductor

`fk_engine::conductor::Conductor` owns the state between the UI, control
input, the loader and the render. `step(now)` drains the `Command`
channel (bounded, `tuning.conductor_queue_capacity`; a full channel
drops at the sender and counts in `ConductorHandle::commands_dropped`),
the control events from the input hub, the loader's results, the
render's events and its garbage (dropped here), steps the audio output,
and publishes an `AppSnapshot` through `ArcSwap` when something changed.
`spawn` runs it on a thread, woken by commands or every tick.

- **Songs.** `Command::OpenSong` loads a song on the loader's style lane
  (`Job::Song`, at most `limits.max_smf_bytes`); the last song asked for
  wins. Every (channel, bank, program) the song names is resolved
  through the sound map into a `SongSounds` table (channel 10 asks for a
  kit; a sound is a drum kit on channel 10 or a bank in
  `sound.drum_bank_msbs`), substitutions are reported as for styles, and
  the snapshot's `SongInfo` lists each channel with notes and its
  sound's name. Adding or removing a source, or editing the map,
  resolves the table again (`SetSongSounds`). `Command::Song` forwards a
  `SongRequest`, keeping the ratio (clamped to 25–400), mutes and solos
  for the snapshot.
- **In front** (`Front`): loading or playing the song puts it in front;
  opening a style, a style start request and, while no song plays, a
  section action or request put the style in front; `Command::ShowStyle`
  puts it in front without touching the transport, and `OpenSong` ends a
  style preview. With the song in
  front, `StartStop` becomes the song's `PlayPause` and `TempoUp`/
  `TempoDown` change its ratio by 1 %.
- **Program changes** of the style are resolved
  through the sound map; every request it could not answer exactly is
  reported once per style as a `Substitution`, and the snapshot lists
  the sound of each style part. Adding or removing a source resolves
  every part again.
- **Keyboard sounds** come from `sound.keyboard` (a source, bank and
  program per part) or, with none chosen, the General MIDI programs 0,
  48, 0 and 89 (piano, strings, piano, pad) through the sound map.
  Program changes from the keyboard itself are ignored.
- **Control actions** become transport requests from the transport the
  render publishes in its telemetry (accompaniment, sync start and stop,
  mutes, transpose: a start clears sync start, an ending restores it),
  and the snapshot shows that same state; tap tempo is timed here, and
  the spawned conductor wakes for control events as for commands.
- **Learn**: `Command::Learn(Some(action))` raises the learning flag the
  input hub reads; the next control pressed becomes the action's only
  binding and the control's only action (`fk_model::control::bind_control`),
  saved in `controls.bindings`. A control that another action has is
  not bound at once: it waits in the snapshot's `learn_offer` (the
  binding and the action that has the control) until
  `ConfirmLearn(true)` binds it or `ConfirmLearn(false)` or `Learn(None)`
  drops it. Computer keys change through `SetShortcuts`.
- **A full render queue**: a command waits in a retry list (as long as
  the command channel); past it the command is dropped (its assets with
  it, on this thread) and counted.
- **Messages**: a load that fails, a file over its limit, a source
  loaded without the samples past the memory limit, or a
  `Command::Notice` (a damaged state file at start) adds a `Notice` (the
  file name and its `LoadError`) to a list of at most `ui.max_messages`,
  oldest dropped first, which the status bar shows. The log gets English
  text; the app words each `LoadError` variant in the interface language
  (`notice_text`).
- **Volumes and zones**: the snapshot keeps the zones (`SetZones`), the
  CC7 volume per part (`SetPartVolume`, default 100) and the volume per
  group (`SetGroupVolume`, default 1.0).
- **Audio restart**: `Command::RestartAudio` restarts the `AudioOut` on
  the configured host and device (`AudioOut::restart`); the virtual clock
  keeps the style's place meanwhile. `Command::SetAudioDevices` puts the
  hosts and devices the services thread listed in the snapshot
  (`audio_devices`).
- **Sound-map edits**: `Command::SetMapEntry` replaces (or adds) the entry
  with the same MSB, LSB and program, validates the map and resolves
  every part again; the snapshot holds the map (`sound_map`) and
  `sound_map_revision`, which the services thread watches to save it.
- **Shutdown**: `ConductorHandle::shutdown` (a stop flag, plus
  `Command::Shutdown` when the queue has room) ends the spawned conductor
  after the round that publishes everything sent before it.
- **Settings**: `Command::SetConfig` keeps the fields the conductor owns
  (the sources, the keyboard sounds, the bindings, the shortcuts, the
  split point, the library folders and the setlist in use), since the
  screen's copy may be older; they change through their own commands
  (`AddSource`, `RemoveSource`, `SetKeyboardSound`, `SetBindings`,
  `SetShortcuts`, `SetZones`, Learn,
  `AddLibraryFolder`, `RemoveLibraryFolder`; adding a folder already
  listed changes nothing).
- **Preview**: `Command::Preview(Some(path))` remembers the loaded style,
  loads `path`, then sends `LoadStyle`, `SetChord(C major)` (the render
  follows it as if the chord zone had played it) and Start; the snapshot
  shows `preview` once it plays. It is refused (logged) while the
  transport runs, unless a preview is what runs: a second preview replaces
  the first and keeps the style to go back to. `Preview(None)` sends
  Panic and `SetChord(None)` and loads the remembered style again, then
  sets back its tempo and Main variation (`TransportView::variation`).
  A preview whose style fails to load ends the same way.
  `OpenStyle` during a preview ends it the same way but keeps the new
  style.
- **Opening at a song's tempo**: `Command::OpenStyleAt { path, tempo }`
  loads the style and sends `SetTempo(tempo)` (BPM × 100) right after its
  `LoadStyle`.
- **Open the library**: the `OpenLibrary` action makes no request; it
  bumps the snapshot's `open_library` counter, which the UI watches.
- **Octaves**: `SetOctave` is remembered and published as the
  snapshot's `octaves`, so a registration can keep it.
- **Registrations**: the conductor owns the banks (`SetBanks` at start;
  none gives one empty `Bank 1`) and the selected bank, and publishes
  them with `memory` and `banks_revision` (grows with every store and
  `AddBank`). `Registration(slot)` recalls the slot, or in store mode
  stores into it with the loaded style's name; the UI stores with a
  typed name through `StoreRegistration { slot, name }`. A slot at or
  past `registration.slots_per_bank` does nothing. `NextBank` and
  `PreviousBank` wrap. Capture reads the conductor's own state (style,
  telemetry tempo, the transport view, keyboard sounds, part volumes,
  octaves, zones, chord mode, effects, and the part mixer's overrides of
  the style and, with the song in front, of the song). Recall ends a preview, then
  sends what each group needs unless `registration.freeze` lists it,
  always as absolute requests (`SetMutes`, `SetTranspose`, so a second
  recall in the same round is not undone by the lagging transport view):
  Style (the registration's overrides made the remembered mix of its
  style and song, applied at once to a file already loaded (R71);
  `SetMutes`, then the style through `OpenStyle` with `SetTempo`
  and `Variation` once loaded, or at once when it is the loaded one), Sounds (`SetKeyboardSound`, volume, octave, parts on),
  Split (split point, left-hand chords, chord mode), Transpose
  (`SetTranspose`), Effects (through `SetConfig`). Sync
  start/stop and accompaniment are always recalled. Recall never sends
  Start or Stop; a style that fails to load is a notice and the rest
  applies. The last style asked for wins: `open_style` records it, a
  recall that keeps the loaded style records that one, and a load that
  finishes for any other style is dropped. A recall during a preview ends
  it, restoring the style from before it when the registration loads no
  style (Style frozen, or none stored). The Style group also covers the
  MIDI song: capture keeps the song path, ratio, mutes and solos when
  the song is in front (else none); recall (`recall_song`) opens the
  stored song and applies its settings once it has loaded
  (`on_song_load`), or at once when it is the loaded song (whose play
  state is kept), and puts it in front; a registration without a song
  puts the style in front unless a song plays. Each `Bank` carries its file (its
  identity on disk) and a `revision` the conductor bumps on change; the
  services thread saves only the banks whose revision moved.
- **Setlists**: the conductor owns the setlists (`SetSetlists` at start,
  the one in use found by `setlists.active`, else the first),
  `AddSetlist` (`Setlist N`, avoiding names and files in use),
  `SelectSetlist` (kept by name in `setlists.active`, which `SetConfig`
  never overwrites), and edits that name the setlist by its file, so an
  edit cannot land on another setlist: `RenameSetlist` (its file stays;
  a blank name is ignored, a name another setlist has, case ignored,
  gets ` (N)`), `SetSetlistNote`, `MoveSetlistEntry`,
  `RemoveSetlistEntry` and `AddSetlistEntry`; the current song follows
  its entry when entries move or are removed (none when it is the one
  removed). An entry is usable when a bank of its name exists
  and its slot, below `slots_per_bank`, holds a registration; a song
  entry (`SetlistEntry::song`) when its file exists. Going to a song
  entry loads that song cued (`open_song`; it comes to the front when it
  has loaded) and keeps the keyboard sounds.
  `SetlistNext` goes to the next usable entry (the first with no
  position) and stays at the end; `SetlistPrevious` the other way, doing
  nothing with no position; `SetlistSelect(n)` goes to entry n if
  usable. Going to an entry selects its bank and recalls its slot. The
  snapshot shows `setlists`, `setlist`, `setlist_entry`,
  `setlists_revision` and `recalled` (the bank name and slot last
  recalled, by any means). Each `Setlist` carries its file and a
  `revision`, like a bank.
- **Stage mode**: the `StageMode` action toggles `ui.stage_mode`.
- **Auto fill**: the `AutoFill` action toggles
  `config.arranger.fill_on_change` through `set_config`, as `Harmony`
  toggles the harmony.
- **Insert effects**: `Command::SetInsert { part, settings }` sanitizes
  the settings, stores them in `config.sound.inserts` (a new revision)
  and sends `RenderCommand::SetInsert`; a `SetConfig` sends one for each
  insert it changes. `RotarySpeed` toggles `AppSnapshot::rotary_fast`
  and sends `RenderCommand::SetRotaryFast`. Capture keeps each part's
  insert and recall sets it with the Sounds group. While an FX slider
  is dragged the panel sends `PreviewInsert` (heard and shown, not
  saved), and one `SetInsert` when the drag ends saves it; `SetConfig`
  keeps the inserts like the keyboard sounds.
- **Song actions**: `SongPlayPause`, `SongStop`, `SongBarBack`,
  `SongBarForward`, `SongTempoUp` and `SongTempoDown` become the
  `SongRequest`s (the ratio ±1 %), doing nothing with no song;
  `OpenSongs` grows the snapshot's `open_songs`, which opens the browser
  on songs (as `open_library` does on styles).
- `config_revision` grows with every change to the config, so the
  services thread knows when to save it.

Nothing the conductor does at start makes a sound: it loads the
configured sources and installs sounds, and never sends Start.

## Control input

`fk_control::InputHub` is fed by every MIDI port's callback. A message
bound in `controls.bindings` becomes a `ControlEvent::Action` for the
conductor and does not reach the render (a continuous action, a drawbar
or a part or channel volume, gets `ControlEvent::Value` with every value of its controller instead); a controller is read as a
switch (on at `controls.switch_threshold`, off below it minus
`controls.switch_hysteresis`), and a press within
`controls.switch_debounce_ms` of the last release is a bouncing contact,
so a pedal triggers once per press. While
learning, the next press is reported as `ControlEvent::Learned`.
Everything else goes to the render through a sink the app wires to the
render's input queue; refused messages are counted (`input_dropped`), as
are control events the conductor's channel refuses. Each port's held
keys, damper, sostenuto and soft pedals and pitch bend are tracked, and
`port_lost` releases them; releases the render's queue refuses are kept
and sent again by `retry_pending`, at the next message, port loss or
rescan. The app's own keyboards (the on-screen keyboard played with the
mouse, `ui/keyboard.rs`, and the computer keyboard as a piano,
`ui/computer_keys.rs`, switched by `ui.computer_keyboard_notes`) send
through `Controller::play` to `InputHub::play`, which tracks their held
notes apart from the ports and bypasses the bindings (the player meant a
note); `release_local` lets them go when the window loses the focus.
While the computer keyboard plays, the shortcuts on its keys rest.

`fk_control::Ports` runs on the services thread: every `midi.rescan_ms`
it opens the ports in `midi.inputs` (every port but pass-through ports
when unset), closes a vanished port (releasing what it held,
`ControlEvent::PortLost`) and reopens a returning one
(`ControlEvent::PortFound`). A port is known by its name and the
system's id (`PortId`): the same name with a new id is a device plugged
in again between rescans, and is closed and reopened. The system's ports sit behind `MidiSystem`:
`MidirSystem` in the app, a fake in tests. The default computer-keyboard
shortcuts are in `controls.shortcuts` (Space start/stop, F1–F4 Main
A–D, F5 fill, F6 break, F7 intro, F8 ending, F9 tap tempo, arrows for
tempo and transpose, Escape Panic, L open the library, 1–8 registration
slots, Page Up / Page Down previous / next bank, S store mode, `.` / `,`
next / previous setlist song, F11 stage mode, Home song stop, J / K
song bar back / forward, M open the library on songs, R rotary speed).

## The app

`fk-app` builds the `fauste-keys` binary. `main` parses the command
line, resolves the data folder (`FAUSTE_KEYS_HOME` or the platform's),
loads the configuration (its log limits come first), starts the rotating
log (`limits.log_file_mb`, `limits.log_files`) and the panic hook (a
crash report per panic in `logs/`, at most `limits.max_crash_reports` a
run), then calls `start_app`, which logs the configuration's warnings
and starts the session with the real devices: `CpalDevice`,
`MidirSystem`, `RfdDialogs` and `CpalAudioList`. Closing the window calls
`Session::shutdown`.

**The session** (`Session::start_loaded`) builds the render, puts it on
the audio device through `AudioOut` (the virtual clock keeps time while
there is no device), spawns the loader and the conductor, wires the
`InputHub` to the render's input queue and the conductor's control
channel, and starts the **services thread**. That thread does what may
block, so neither the interface nor the conductor waits: every round it
rescans the MIDI ports (`Ports`), applies changed switch settings and
input-port choices, and saves the configuration when the snapshot's
`config_revision` moved; between rounds it runs the file dialogs
(`ServiceRequest::{OpenStyle, AddSources, AddLibraryFolder}`, on a
dialog thread of its own) and sends their answers to the conductor,
sends the library a `Rescan` when `library.folders` differs from
the folders it last sent (so the first round scans at start), toggles a
favourite (`ServiceRequest::ToggleFavourite`: published in the session's
`favourites` and saved to `favourites.json`), lists the audio hosts and
devices (`ServiceRequest::ListAudioDevices` → `Command::SetAudioDevices`,
through the `AudioList` the session was given), saves `soundmap.json`
when the snapshot's `sound_map_revision` moved, and saves to
`registrations/` each bank, and to `setlists/` each setlist, whose
`revision` moved (each failure logged once per revision, the others
still saved), and saves `mixes.json` when `mixes_revision` moved (the
faders rested, or the app is quitting with one still moving). A failing save is
retried each round and logged once per revision. `Session::shutdown` sends `Command::Shutdown` (the
conductor ends after the round that publishes everything sent before
it), then the services thread saves once more and ends, then the
`fk-library` thread is told to stop (a scan ends at its next step) and
joined. The session starts the library thread on `library.sqlite`
(`library`, a `LibraryHandle`), loads the favourites, and sends the
banks from `registrations/` (`load_banks`) as `SetBanks`, the part
mixes from `mixes.json` (`load_mixes`) as `SetMixes`, and the
setlists from `setlists/` (`load_setlists`) as `SetSetlists`. The loader's
threads are not waited for: a library still loading cannot hold up
quitting.

**The interface** talks to a `Controller` (`SessionController` in the
app, a recording fake in tests): the snapshot, the telemetry, `send`
for conductor commands, `request` for the services thread, and the
library (`library_view`, `library` for its requests, `favourites`). It never
blocks. `Shell` draws each frame of `AppUi` inside `catch_unwind`; a
panic shows a recovery banner and leaves the audio alone. Each frame
reads the snapshot once (`Frame`) and draws the **cockpit**
(`AppUi::cockpit`, the cockpit panel design): the top block takes the
height the others leave; under it the transport block and the fader
bank, the staves when shown (their height remembered from the last
frame; the faders give way first, then the keyboard), and the 88-key
on-screen keyboard at the bottom (`keyboard::view_height`). The top
block is three columns. The **style wing** (`ui/wings.rs`,
`style_wing`): the style and song keys that open the library, then the
section keys (`ui/sections.rs::grid`: INTRO and ENDING 1–3, MAIN A–D
with `Look::Selected` on the variation chosen while stopped, FILL A–D
sending `Request::FillTo`, BREAK, AUTO FILL sending
`ControlAction::AutoFill`, PRESET 1–4), or, with a song in front, the
song's keys (`song::wing`). The **display** (`ui/display.rs::show`): a
bezel and glass; a top line with the style and its meter, the
registration last recalled (`snap.recalled`) and the MIDI and audio
dots; on the left the chord from telemetry (`chord_size` fits it), bar
and beat with `beat_lights` for the style's `time_signature` (beside
it, or under it on a narrow display, `light_row`), tempo,
transpose, and the section now and next with `section_cells` (or the
song's lyrics); on the right a tile per keyboard part (its family icon,
sound and place in the family from `picker::position`, ◀ ▶ through
`picker::step`, OCT −/+, FX or the plugin's View, ARP; a click opens the
picker or the organ); a bottom line with the setlist entry and the bank.
Digits sit in fixed cells, so no field moves. The **performance wing**
(`performance_wing`): REC, MIC with its level, the editor, settings and
About (it returns an `Ask` the app acts on); the registrations
(`ui/registrations.rs::wing`: the bank name, a two-line key per slot
with the recalled one lit, bank arrows, `+` for `AddBank`, STORE lit in
store mode, a FREEZE switch whose menu edits `registration.freeze`; in
store mode a slot opens a name window, prefilled with the style's name,
whose Store sends `StoreRegistration` and whose Cancel leaves store
mode); the pads; the setlist keys (`ui/setlists.rs::wing`: ◀ ▶ and
**Setlists…**, a window to choose or add a setlist, rename it, edit
entry notes, move or remove entries and add the registration last
recalled; each change sends one edit naming the setlist's file; a text
field is sent when it loses focus, when the window closes, or before a
button pressed in the same frame). The stage view closes the windows it
does not draw when it opens, sending what was typed. The **transport
block** (`transport_block`): ACMP, SYNC START (blinking while it
waits), SYNC STOP, HARMONY, START/STOP, TEMPO −/TAP/+ and TRANSPOSE −/+
on a fixed grid. The **fader bank** (`ui/parts.rs::fader_bank`): columns
of one width (`COLUMN_W`, 34 for song channels past eight, the middle
group's columns narrowing to share its room down to a fader's 28; song
channels that still do not fit are paged with ◀ ▶ in their header,
`PartsState::song_first`), each with a
strip display of its name and value under the fader: Right 1, Right 2
and Left (ON/OFF under the last two), the eight style parts with M and
S (`ToggleMute`, `ToggleSolo`) or the song's channels, and the
keyboard, style and master volumes with `format::db`. The panels the
parts open (FX, organ, arpeggiator) are drawn by `parts::panels`. Panel
keys (`ui/key.rs`) light only where they show a state; a key given a
width shrinks its text to fit. The keyboard: held keys from
`Telemetry::keys`, the chord zone tinted, a held or tinted black key
coloured whole, the split point dragged with one `SetZones` on release;
and the status bar
(the Computer keyboard and Live staff switches, voices, load, latency,
xruns, substitutions, notices, Panic). The sound
picker groups every source's presets by General MIDI family, drum kits
(`sound.drum_bank_msbs`) apart. Computer-keyboard shortcuts come from
`controls.shortcuts` and are ignored while a text field has the
keyboard, the library browser, the registration name window or the
setlist window is open. While `ui.stage_mode` is on, the main view is
the **stage screen** (`ui/stage.rs`) instead: the window goes full screen
(`ViewportCommand::Fullscreen`, sent when the setting changes), the
current song large (the entry's note, else its registration's name), the
next usable entry, Start/Stop, Main A–D, Fill and Break at 96 × 72 px,
chord, tempo and bar, the setlist with the current entry marked, and
Leave stage mode; the cockpit and the status bar are hidden.
Shortcuts keep working (F11 leaves, Escape stays Panic). The **library browser**
(`ui/library.rs`, a modal window) opens from the style button or when
the snapshot's `open_library` grows. It sends a `Search` with a new
`seq` whenever the text, the folder, the favourites filter or the
library's count or scanning state changes, and shows `view.results` only
once `results_seq` answers the last `seq` (the rows before stay until
then). It takes its keys before the search field: ↑/↓ select and leave
the field, Enter loads (`OpenStyleAt` with a matched song's tempo, else
`OpenStyle`), Space previews outside the field (`Preview`), Ctrl+D
toggles a favourite (`ServiceRequest::ToggleFavourite`), Escape closes
and stops a preview. Buttons carry accessible names with their state ("Main B,
next"), which the tests query.

**The settings** (`ui/settings/`, spec §6.3) replace the main screen's
central area when the gear button is pressed: one module per tab (Audio,
MIDI, Controls, Arranger, Sound, Library, Interface), each a function of the frame and a
`SettingsState`. A change is a `SetConfig` built by `edit_config` from the
snapshot's copy (sliders and drag values send once per gesture), or the
tab's own command: `RestartAudio` after a host or device change (the
`AudioOut` drops its stream, hands the choice to `Device::configure`,
forgets a refused rate and reopens), the **Controls** tab's
`SetBindings`, `SetShortcuts`, `Learn` and `ConfirmLearn` (one row per
bindable action with its control and key, each learned, removed or reset
to its default; a key is learned in the UI from the next key press
without Ctrl, Alt or Command, Escape cancelling; a learned or reset
control or key that another action has opens a Move / Keep window, as
does the conductor's `learn_offer` (Move works the lists out again from the snapshot of that frame; keys are compared and saved as egui spells them, so `ArrowUp` and `Up` are one key); a learning still waiting is
cancelled when the tab or the settings close; while a control or key is
being learned or a Move / Keep window is open, Escape cancels or answers
Keep instead of leaving the settings),
`SetZones`, `AddSource`/`RemoveSource`, the library folders
(`RemoveLibraryFolder`, `ServiceRequest::AddLibraryFolder`, and a
`LibraryRequest::Rescan` sent straight to the library), and `SetMapEntry`, which the
sound picker sends for a substituted style sound (the entry with that
MSB, LSB and program is replaced, keeping the adjustments of the most
specific rule that matched it, `SoundMap::closest`, even a broader one, and every part
is resolved again). The language and scale apply at once: `AppUi`
rebuilds its strings and sets the zoom when the configuration changes.

Every string is a Fluent message (`locales/<tag>/main.ftl`, en-US the
source and the fallback); load failures arrive typed (`LoadError`) and
are worded by `notice_text` in the interface language.
