# Persistence and configuration

## Files

In the platform data directory (`FAUSTE_KEYS_HOME` overrides it):

| File | Content |
|---|---|
| `config.json` | The configuration (`fk_model::config::Config`) |
| `config.json.bak1`…`bakN` | Previous versions (N = `limits.backup_count`) |
| `config.json.corrupt-<secs>` | A damaged file set aside at load |
| `config.json.tmp` | A write in progress; a leftover one (after a crash) is ignored and replaced by the next write |
| `soundmap.json` | The sound map (`fk_model::soundmap::SoundMap`, spec §4.3), written when a sound is chosen for a substitution in Settings › Sound; backups, quarantine and temporary files as for `config.json` |
| `favourites.json` | The favourite styles and songs: `{"schema_version": 1, "paths": [...]}`, saved on every toggle; backups, quarantine and temporary files as for `config.json`; entries that are not strings are dropped, repeats kept once |
| `mixes.json` | The part mixer's volume overrides per style and song file (R70): `{"schema_version": 1, "files": [{"path": "...", "volumes": [null, 90, ...]}]}`, least recently used first, saved once the faders rest (`tuning.mix_save_delay_ms`); backups, quarantine and temporary files as for `config.json`; an entry without a path, with no volumes or more than 16, or with a volume that is not a number is dropped, a volume over 127 lowered; at most `mixer.remembered_files` entries kept |
| `panel.json` | The panel as last left (R74, `fk_model::panel::Panel`): `{"schema_version": 1, "style", "tempo", "variation", "mutes", "accompaniment", "transpose", "left_chords", "parts": [{"volume", "octave", "on", "organ", "arp"}], "group_volumes", "bank", "song", "song_tempo_ratio", "song_mutes", "song_solos", "chord_loop"}` (`chord_loop` as in a registration), only what no other file keeps, saved once the panel rests (`tuning.mix_save_delay_ms`) and on quitting; backups, quarantine and temporary files as for `config.json`; a field that cannot be read takes its default, values are clamped |
| `registrations/<bank>.json` | One registration bank: `{"schema_version": 1, "name", "slots": [null or a registration]}` (a registration may hold `chord_loop` (`null` or `{"bars", "chords": [{"bar", "at", "chord": {"root", "kind", "bass"}}]}`, `at` in 960ths of a quarter note, recalled with the `Style` group; a chord that cannot be read is dropped, R80), `song`, `song_tempo_ratio`, `song_mutes`, `song_solos`, `style_volumes` and `song_volumes` (the part mixer's overrides, 8 and 16 of `null` or 0–127, a larger value lowered to 127, a value that is not a whole number read as `null`, extra values dropped, anything but a list read as no mix; a file without them leaves the remembered mix alone, R71), `harmony` and `harmony_type` (recalled with the `Sounds` group), `pads` (four optional files, recalled with the `Style` group), and each part an `insert`, a `plugin`, an `organ` (`null` or its drawbars, percussion, click and scanner) and an `arp` (the arpeggiator's settings); older files have none, which loads as no plugin, no organ and the arpeggiator off), written by `save_bank` to the file it was loaded from when it changes (only that bank); a new bank's file name is the bank name made safe (`bank_file_name`: letters, digits, spaces, `-` and `_` kept, others `_`, empty gives `bank.json`); backups, quarantine and temporary files as for `config.json`; a slot that does not parse loads empty with a warning, values out of range are brought in (`Registration::sanitize`), files over 16 MiB are refused; two files holding the same bank name load as two banks, the one not in its name's own file renamed `Name (2)` with a warning |
| `Recordings/` | Recordings (Phase 6): `<date time>.wav` (32-bit float stereo) and `<date time>.mid` (type 1, 960 ticks per quarter), written by the recorder thread; `recording.folder` replaces the folder; a name already taken gets ` (2)`; never read back by the app |
| `setlists/<setlist>.json` | One setlist: `{"schema_version": 1, "name", "entries": [{"bank", "slot", "note", "song", "text"}]}` (`song`: a MIDI file path or null; `text`: the stage text, Phase 5; older files have neither), kept and saved like a registration bank (its own file, only when it changed, the same safe-name rule with `setlist.json` for an empty name, the same backups, set-aside and `Name (2)` rule); an entry that does not parse is dropped with a warning |
| `plugins.json` | The CLAP and VST3 instruments the last plugin scan found: a JSON list of `{ id, name, vendor, path }`, written whole (temporary file and rename) by the services thread when a scan changes the list, read at start; a cache: a missing or damaged file is an empty list until the next scan |
| `library.sqlite` | The library's index (styles and MIDI songs; layout 2): a cache of the library folders, never user data. Deleted and rebuilt when it does not open, is not a database or has another layout (`PRAGMA user_version` 2); in memory if it cannot be written |
| `logs/fauste-keys.log`, `.1`…`.N` | The log, rotated at `limits.log_file_mb`, keeping `limits.log_files` files |
| `logs/crash-<nanoseconds>.txt` | A crash report: thread, message and location of a panic (at most `limits.max_crash_reports` per run) |
| `window.ron` | The window's size and position (`data/window.ron`) |

Writes are atomic (temporary file, `fsync`, rename) and rotate the backups
first. Loading never fails: a missing file gives the defaults; a damaged
one (not JSON, not a JSON object, or too large) is quarantined and the
newest usable backup is used; a file whose
`schema_version` is newer than this build is left untouched and the
defaults are used. A file written under schema 1 gains the default
shortcuts added in schema 2 (library, registration, setlist and stage
keys: `shortcut_schema`) whose action has no shortcut and whose key is
free; from then on it is saved as the current schema and nothing is
added again. Schema 3 renamed `library.style_folders` to
`library.folders` (the folders hold styles and MIDI songs): an older file
has it renamed when it loads. Schema 4 added the rotary-speed key `R`
(added to older files like the schema 2 keys). Each field is read on its own: a bad value falls back to
its default with a warning, numbers are rounded and saturated into integer
fields, unknown fields are ignored with a warning, and then
`Config::validate` clamps every value into its range.

## Configuration fields

| Field | Default | Range |
|---|---|---|
| `schema_version` | 4 | — |
| `audio.host`, `audio.device` | none (system default) | — |
| `audio.sample_rate` | 48000 | 22050..=192000 |
| `audio.buffer_frames` | 128 | 16..=4096 |
| `midi.inputs` | none (every port) | — |
| `midi.touch` | `Normal` | `Soft`, `Normal`, `Hard`, `Fixed(1..=127)`, `Table` of 128 values 0..=127 |
| `midi.input_transpose` | 0 | −24..=24 |
| `midi.rescan_ms` | 2000 | 250..=60000 |
| `arranger.chord_mode` | `SingleFinger` | `SingleFinger`, `Fingered`, `FullKeyboard` |
| `arranger.split_point` | 54 | 0..=127 |
| `arranger.sync_start` | true | — |
| `arranger.sync_stop` | false | — |
| `arranger.fill_on_change` | false | — |
| `arranger.late_fill_threshold` | 0.75 | 0.0..=1.0 |
| `arranger.tap_taps` | 4 | 2..=8 |
| `arranger.chord_window_ms` | 50 | 0..=500 |
| `arranger.late_chord_ms` | 80 | 0..=500; 0 never corrects a late chord (R83) |
| `arranger.harmony.enabled` | false | — |
| `arranger.harmony.kind` | `Duet` | `Duet`, `Trio`, `Block`, `Octave`, `Echo` |
| `arranger.harmony.volume` | 80 | 0..=100 |
| `arranger.harmony.echo_repeats` | 3 | 1..=8 |
| `arranger.harmony.echo_value` | `Eighth` | `Quarter`, `Eighth`, `TripletEighth`, `Sixteenth` |
| `pads.files` | none | four optional MIDI file paths |
| `pads.looped` | all false | — |
| `pads.fixed` | all false | — (true: the pad's phrase is not moved to the chord) |
| `arranger.tap_starts` | true | — |
| `arranger.tempo_hold` | false | — |
| `arranger.left_hold` | true | — |
| `arranger.bass_inversion` | false | — |
| `arranger.stop_with_ending` | false | — |
| `sound.sources` | empty | — |
| `sound.max_voices` | 256 | 16..=2048 |
| `sound.stream_threshold_bytes` | 2 MiB | 0 (never) or 64 KiB..=1 GiB |
| `sound.stream_preload_frames` | 65 536 | 4 096..=1 048 576 |
| `sound.stream_buffer_frames` | 16 384 | 4 096..=262 144, and at most 256 MiB of rings over all voices (`max_voices` · frames · 8 bytes) |
| `sound.master_volume` | 0.8 | 0.0..=1.0 |
| `sound.drum_bank_msbs` | `[120, 126, 127]` | each 0..=127 |
| `sound.sample_storage` | `F32` | `F32`, `I16` |
| `sound.reverb_type` | `Hall` | `Room`, `Hall`, `Stage`, `Plate` |
| `sound.chorus_type` | `Chorus` | `Chorus`, `Flanger` |
| `sound.eq_low_db`, `sound.eq_mid_db`, `sound.eq_high_db` | 0.0 | −12.0..=12.0 (dB at 200 Hz, 1 kHz, 5 kHz) |
| `sound.limiter_ceiling_db` | −0.3 | −6.0..=0.0 (dBFS) |
| `sound.keyboard` | `[null, null, null, null]` | per part (Right 1, Right 2, Right 3, Left): `null` (the General MIDI default) or `{ source, bank, program }` |
| `sound.inserts` | four `{ "kind": "None", "params": [0, 0, 0, 0], "mix": 0 }` | per part: `kind` one of `None`, `Rotary`, `Amp`, `Delay`, `Distortion`, `Phaser`; `params` and `mix` 0–1 (a value out of range is clamped, one that is not a number takes the kind's default) |
| `sound.keyboard_plugins` | `[null, null, null, null]` | per part: `null` (the sampler sound plays) or `{ id, path, name, state }`, a CLAP or VST3 instrument (VST3 when `path` is a `.vst3` bundle or file) played instead of `sound.keyboard` (which stays as its fallback); `state` is the plugin's saved state in base64 or `null`. A plugin that fails is set back to `null` |
| `ui.language` | none (follow the system) | — |
| `ui.scale` | 1.0 | 0.5..=3.0 |
| `ui.refresh_ms` | 33 | 10..=1000 |
| `ui.max_messages` | 20 | 1..=200 |
| `score.live_bars` | 4 | 1..=16 |
| `score.quantum` | `Sixteenth` | `Eighth`, `Sixteenth`, `ThirtySecond` |
| `score.max_bars` | 5000 | 100..=100 000 (a longer song's score stops there, with a log line) |
| `score.show_song`, `score.show_live` | `false` | whether the song's score and the live staff are shown |
| `arpeggiator.max_notes` | 16 | 4..=64 (keys an arpeggiator holds; more are ignored) |
| `editor.quantise` | `Sixteenth` | `Off`, `Quarter`, `QuarterTriplet`, `Eighth`, `EighthTriplet`, `Sixteenth`, `SixteenthTriplet`, `ThirtySecond`, `ThirtySecondTriplet` (what the style editor snaps recorded notes to) |
| `editor.count_in_bars` | 1 | 0..=4 (bars of clicks before the style editor records) |
| `editor.undo_steps` | 200 | 10..=10000 (style editor changes kept for undo) |
| `ui.stage_mode` | off | on or off |
| `ui.lyrics_scale` | 2.0 | 1.0..=4.0 |
| `ui.computer_keyboard_notes` | off | on, off |
| `controls.bindings` | CC67 → `NextVariation`, CC66 → `StartStop` (any channel) | a list of `{ source, action }` |
| `controls.shortcuts` | Space, F1–F9, arrows, Escape, L, 1–8, Page Up/Page Down, S, Period, Comma, F11, Home, J, K, M, R (see the technical architecture); edited in Settings › Controls, one key per action and one action per key | a list of `{ key, action }` |
| `controls.switch_threshold` | 64 | 1..=127 |
| `controls.switch_hysteresis` | 8 | 0..=32, and below `controls.switch_threshold` |
| `controls.switch_debounce_ms` | 40 | 0..=500 |
| `plugins.folders` | none | at most 64; the rest dropped with a warning. Searched for `.clap` files and `.vst3` bundles besides the system's CLAP and VST3 folders and `CLAP_PATH` |
| `library.folders` | none | at most 64; the rest dropped with a warning (schema 2: `library.style_folders`) |
| `library.max_results` | 500 | 10..=5000 |
| `registration.slots_per_bank` | 8 | 1..=16 |
| `mixer.remembered_files` | 1000 | 0..=100 000; style and song files whose part mixer overrides `mixes.json` keeps (least recently used dropped first; 0 keeps none) |
| `panel.restore_at_start` | true | whether the panel is kept and returns at the next start (R74) |
| `chord_loop.max_bars` | 64 | 1..=256; the bars a chord loop's recording may last (R75) |
| `chord_loop.quantise` | `Eighth` | `Off`, `Quarter`, `Eighth`, `Sixteenth`; what recorded chords snap to (R76) |
| `registration.freeze` | none | any of `Style`, `Sounds`, `Split`, `Transpose`, `Effects`; a group listed twice is kept once, with a warning |
| `setlists.active` | empty | the name of the setlist in use; empty or unknown = the first |
| `limits.max_style_file_bytes` | 8 MiB | 64 KiB..=64 MiB |
| `limits.max_smf_bytes` | 16 MiB | 64 KiB..=256 MiB |
| `limits.max_sample_memory_bytes` | 4 GiB | 64 MiB..=64 GiB |
| `limits.max_sfz_regions` | 100000 | 1000..=1000000 |
| `limits.max_sfz_text_bytes` | 16 MiB | 64 KiB..=256 MiB |
| `limits.backup_count` | 3 | 0..=20 |
| `limits.log_file_mb` | 10 | 1..=100 |
| `limits.log_files` | 5 | 1..=50 |
| `limits.max_crash_reports` | 20 | 1..=200 |
| `limits.plugin_scan_files` | 10 000 | 100..=100 000; files a plugin scan looks at |
| `tuning.max_commands_per_block` | 64 | 1..=1024 |
| `tuning.midi_queue_capacity` | 1024 | 64..=65536 |
| `tuning.voice_steal_fade_ms` | 2.0 | 0.5..=50.0 |
| `tuning.release_tail_limit_ms` | 10000 | 100..=60000 |
| `tuning.conductor_tick_ms` | 10 | 1..=100 |
| `tuning.sounding_notes_per_part` | 64 | 8..=512 |
| `tuning.render_queue_capacity` | 256 | 16..=8192 |
| `tuning.watchdog_ms` | 500 | 50..=10 000 |
| `tuning.audio_start_grace_ms` | 3000 | 100..=30 000 |
| `tuning.reconnect_interval_ms` | 2000 | 250..=60 000 |
| `tuning.loader_threads` | 1 | 1..=8 |
| `tuning.conductor_queue_capacity` | 256 | 16..=8192 |
| `tuning.plugin_deadline_ratio` | 0.5 | 0.1..=0.9; the share of a block the render waits for a plugin |
| `tuning.plugin_events_per_block` | 1024 | 64..=65 536; events one block of a plugin part holds, and those kept while the plugin is busy |
| `tuning.plugin_scan_timeout_ms` | 10 000 | 1000..=120 000; how long one plugin file has to answer a scan |
| `tuning.mix_save_delay_ms` | 1000 | 100..=10 000; how long the part mixer's faders, and the panel, rest before `mixes.json` and `panel.json` are saved |
| `tuning.plugin_misses_to_drop` | 50 | 1..=10 000; blocks a plugin may miss in a row before its part falls back to the sampler |

## The sound map file

`soundmap.json` holds `schema_version` (1) and `entries`. Each entry has
`msb` and optionally `lsb`, `program`, `target` (`{"Gm": {"program": n}}`,
`{"GmKit": {"program": n}}`, `{"Bank": {"source": "...", "bank": n,
"program": n}}` or `{"File": {"source": "..."}}`), `transpose`
(semitones, −48..=48), `volume_offset_db` and `velocity_zones` (`lo`,
`hi`, `action`: `"Play"`, `"Drop"` or `{"Remap": {"lo": n, "hi": n}}`)
and optionally `key_range` (`{"lo": n, "hi": n}`, the keys that play).
Bank and program numbers are 0..=127; a zone or key range needs `lo <= hi`.

Loading never fails. A missing file gives its newest usable backup, as
for `config.json` (so deleting `soundmap.json` alone does not reset it;
delete its backups too), and with no backup the default map built into the
binary (numbers only: MSB 8 remaps velocities 1–100 onto 1–127, drops
101–127 and plays keys 0–95 only; the MSB 8 and MSB 49 programs the reference collection uses,
which do not follow General MIDI, are mapped to General MIDI programs;
the others keep the General MIDI fallback). A damaged file (not JSON, not an object, or larger than 16 MiB,
a format bound like the configuration's 4 MiB) is renamed
`soundmap.json.corrupt-<secs>` and the newest usable backup is used (the
default map when there is none). Valid JSON
without an `entries` array gives the default map with a warning and is
left in place. Each entry is read on its own: one that does not
parse or holds a number out of range is dropped with a warning and the
rest are kept. A file from a newer version is read for the entries this
build understands, and `save_sound_map` then refuses to overwrite it.
Saving is atomic with `limits.backup_count` backups.
