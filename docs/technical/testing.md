# Testing

- **One integration binary per crate.** Tests live in
  `crates/<crate>/tests/it/`, one file per topic with a `mod` line in
  `tests/it/main.rs`. Run one with
  `cargo test -p <crate> --test it <file>::<name>`.
- **Allocation checks.** `fk-model`'s test binary installs
  `assert_no_alloc::AllocDisabler` as its global allocator; code that will
  run on the audio thread is exercised inside `assert_no_alloc(|| …)` and
  any allocation aborts the test.
- **Total parsers.** `fk-midi` and `fk-style` have proptest cases over
  random bytes and mutated valid files; a parser must never panic. The
  `smf` and `style` cargo-fuzz targets run nightly in CI.
- **Fixtures are written, not committed.** `fk_midi::testing::SmfWriter`
  (feature `testing`) builds MIDI files, including lying chunk lengths;
  `fk-style`'s `tests/it/support.rs` builds style files (sections,
  `CASM`, `CSEG`, `Sdec`, chord-table records, wrong track lengths).
- **Corpus tests** (ignored by default, never in CI): with a local folder
  in `FK_TEST_MIDI` (default `test-data/midi`),
  `cargo test --release -p fk-midi --test it corpus:: -- --ignored --nocapture`
  parses every `.mid`/`.midi`/`.kar` file and prints a count per outcome
  and the files with warnings. It passes with a note when the folder is
  empty.
- **Style corpus** (ignored, never in CI): with a style folder in
  `FK_TEST_STYLES` (default `test-data/styles`),
  `cargo test --release -p fk-style --test it corpus:: -- --ignored --nocapture`
  parses every `.sty`/`.prs`/`.bcs`/`.sst`/`.pst`/`.pcs` file and prints
  the outcomes, the warning counts and the chord-table record lengths. It
  fails only on a panic. On the reference collection (28,212 files):
  27,931 parse, 101 are not MIDI files, 180 have no section marker; no
  panic.
