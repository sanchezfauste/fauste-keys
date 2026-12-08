# Testing

- **One integration binary per crate.** Tests live in
  `crates/<crate>/tests/it/`, one file per topic with a `mod` line in
  `tests/it/main.rs`. Run one with
  `cargo test -p <crate> --test it <file>::<name>`.
- **Allocation checks.** `fk-model`'s test binary installs
  `assert_no_alloc::AllocDisabler` as its global allocator; code that will
  run on the audio thread is exercised inside `assert_no_alloc(|| …)` and
  any allocation aborts the test.
- **Total parsers.** `fk-midi` has proptest cases over random bytes and
  mutated valid files (10 000 each); a parser must never panic.
- **Fixtures are written, not committed.** `fk_midi::testing::SmfWriter`
  (feature `testing`) builds MIDI files, including lying chunk lengths.
- **Corpus tests** (ignored by default, never in CI): with a local folder
  in `FK_TEST_MIDI` (default `test-data/midi`),
  `cargo test --release -p fk-midi --test it corpus:: -- --ignored --nocapture`
  parses every `.mid`/`.midi`/`.kar` file and prints a count per outcome
  and the files with warnings. It passes with a note when the folder is
  empty.
