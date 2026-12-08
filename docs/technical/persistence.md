# Persistence and configuration

## Files

In the platform data directory (`FAUSTE_KEYS_HOME` overrides it):

| File | Content |
|---|---|
| `config.json` | The configuration (`fk_model::config::Config`) |
| `config.json.bak1`…`bakN` | Previous versions (N = `limits.backup_count`) |
| `config.json.corrupt-<secs>` | A damaged file set aside at load |
| `config.json.tmp` | A write in progress; a leftover one (after a crash) is ignored and replaced by the next write |
| `logs/` | Log files (from Plan 5) |

Writes are atomic (temporary file, `fsync`, rename) and rotate the backups
first. Loading never fails: a missing file gives the defaults; a damaged
one is quarantined and the newest usable backup is used; a file whose
`schema_version` is newer than this build is left untouched and the
defaults are used. Each field is read on its own: a bad value falls back to
its default with a warning, numbers are rounded and saturated into integer
fields, unknown fields are ignored with a warning, and then
`Config::validate` clamps every value into its range.

## Configuration fields

| Field | Default | Range |
|---|---|---|
| `schema_version` | 1 | — |
| `audio.host`, `audio.device` | none (system default) | — |
| `audio.sample_rate` | 48000 | 22050..=192000 |
| `audio.buffer_frames` | 128 | 16..=4096 |
| `midi.inputs` | none (every port) | — |
| `midi.touch` | `Normal` | `Soft`, `Normal`, `Hard`, `Fixed(1..=127)`, `Table` of 128 values 0..=127 |
| `midi.input_transpose` | 0 | −24..=24 |
| `midi.rescan_ms` | 2000 | 250..=60000 |
| `arranger.chord_mode` | `Fingered` | `SingleFinger`, `Fingered`, `FullKeyboard` |
| `arranger.split_point` | 54 | 0..=127 |
| `arranger.sync_start` | true | — |
| `arranger.sync_stop` | false | — |
| `arranger.fill_on_change` | true | — |
| `arranger.late_fill_threshold` | 0.75 | 0.0..=1.0 |
| `arranger.tap_taps` | 4 | 2..=8 |
| `arranger.tap_starts` | true | — |
| `arranger.tempo_hold` | false | — |
| `arranger.left_hold` | true | — |
| `arranger.bass_inversion` | false | — |
| `arranger.stop_with_ending` | false | — |
| `sound.sources` | empty | — |
| `sound.max_voices` | 256 | 16..=2048 |
| `sound.master_volume` | 0.8 | 0.0..=1.0 |
| `sound.drum_bank_msbs` | `[120, 126, 127]` | each 0..=127 |
| `sound.sample_storage` | `F32` | `F32`, `I16` |
| `sound.reverb_type` | `Hall` | `Room`, `Hall`, `Stage`, `Plate` |
| `sound.chorus_type` | `Chorus` | `Chorus`, `Flanger` |
| `sound.eq_low_db`, `sound.eq_mid_db`, `sound.eq_high_db` | 0.0 | −12.0..=12.0 (dB at 200 Hz, 1 kHz, 5 kHz) |
| `sound.limiter_ceiling_db` | −0.3 | −6.0..=0.0 (dBFS) |
| `ui.language` | none (follow the system) | — |
| `ui.scale` | 1.0 | 0.5..=3.0 |
| `limits.max_style_file_bytes` | 8 MiB | 64 KiB..=64 MiB |
| `limits.max_smf_bytes` | 16 MiB | 64 KiB..=256 MiB |
| `limits.max_sample_memory_bytes` | 4 GiB | 64 MiB..=64 GiB |
| `limits.max_sfz_regions` | 100000 | 1000..=1000000 |
| `limits.max_sfz_text_bytes` | 16 MiB | 64 KiB..=256 MiB |
| `limits.backup_count` | 3 | 0..=20 |
| `tuning.max_commands_per_block` | 64 | 1..=1024 |
| `tuning.midi_queue_capacity` | 1024 | 64..=65536 |
| `tuning.voice_steal_fade_ms` | 2.0 | 0.5..=50.0 |
| `tuning.release_tail_limit_ms` | 10000 | 100..=60000 |
| `tuning.conductor_tick_ms` | 10 | 1..=100 |
| `tuning.sounding_notes_per_part` | 64 | 8..=512 |
