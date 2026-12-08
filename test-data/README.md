# Local test corpora

Opt-in tests read real files from local folders; nothing here is committed
except this file.

- `FK_TEST_STYLES` — a folder of style files (default `test-data/styles`),
  read by `cargo test --release -p fk-style --test it corpus:: -- --ignored --nocapture`.
- `FK_TEST_MIDI` — a folder of MIDI songs (default `test-data/midi`), read by
  `cargo test --release -p fk-midi --test it corpus:: -- --ignored --nocapture`.
- `FK_TEST_SF2` — a folder of SoundFonts (default `/usr/share/sounds/sf2`),
  read by `cargo test --release -p fk-synth --test it sf2_corpus -- --ignored --nocapture`.
- `FK_TEST_SFZ` — a folder of SFZ instruments, searched recursively (default
  `test-data/sfz`), read by
  `cargo test --release -p fk-synth --test it sfz_corpus -- --ignored --nocapture`.

The tests pass with a note when the folder is missing or empty.
