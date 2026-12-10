# AGENTS.md

The canonical guide for AI agents working on this repository is
**[`CLAUDE.md`](CLAUDE.md)**. Read it before changing anything; this file only
repeats the essentials for agents that do not follow links.

- English for all code, comments, docs, specs, plans and commits; answer the
  maintainer in their language. UI strings go through Fluent; `en-US` is
  the source and every string goes into every locale file.
- Never mention any keyboard, instrument or music-software brand or product.
- Use established names; do not invent terms.
- No `unsafe` (the one exception: `fk-plugins` and its test plugin). No `unwrap`, `expect` or
  `panic` outside tests. No hardcoded product limits (use `Config`).
- The real-time render path never allocates, frees, locks, logs or panics.
  The UI thread never blocks.
- Test first (TDD). Before committing, run `cargo fmt --all`,
  `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace`.
- Every change reaches `master` through a GitHub pull request with CI green
  on Linux, Windows and macOS.

If this file and `CLAUDE.md` ever disagree, `CLAUDE.md` wins; fix this file.
