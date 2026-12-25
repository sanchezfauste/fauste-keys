# CLAUDE.md — guide for AI agents working on Fauste Keys

This is the **canonical** guide for agents (Claude Code and any other).
[`AGENTS.md`](AGENTS.md) points here, and the two must never diverge: edit
this file and keep `AGENTS.md` a pointer.

Fauste Keys is a desktop arranger-keyboard application in Rust (Linux,
Windows, macOS): it turns any MIDI keyboard into an arranger with style
accompaniment, a sampler (SF2/SFZ), a MIDI song player and live-performance
controls. The binding design is
[`docs/superpowers/specs/2026-12-08-fauste-keys-design.md`](docs/superpowers/specs/2026-12-08-fauste-keys-design.md).

## Non-negotiable rules

1. **Language.**
   - All code, identifiers, comments, docs, specs, plans and commit messages
     are in **English**.
   - Answer the maintainer in the language they write in (usually Spanish).
   - UI strings are Fluent messages; `crates/fk-app/locales/en-US/main.ftl`
     is the source. Every new or changed string goes into every locale file
     (en-US and es-ES written with each change, the others translated in
     bulk with AI).
2. **Confidentiality.** Never mention any keyboard, instrument,
   synthesizer or music-software brand or product (commercial or open
   source) anywhere: code, comments, docs, specs, plans, commit messages,
   UI. Describe behaviour in its own terms. MIDI standards, sound and plugin
   formats, and file-format markers as they appear in the bytes are allowed
   (spec §1.2).
3. **Conventions over invention.** Use established music and audio names
   (spec §1.3 glossary), Rust API guidelines, Conventional Commits, SemVer,
   Keep a Changelog. Never adopt a vendor's marketing name for a feature.
4. **No hardcoded product limits.** Anything a user might change is a
   `Config` field (`crates/fk-model/src/config.rs`) with a documented
   default, a range in `Config::validate`, and lenient loading. Engine
   capacities (voices, note tables, queues) are derived from configuration.
5. **Real-time safety.** Code that runs on the audio callback (the render:
   sequencers, arranger model calls, synth, effects, the backend render
   path) never allocates, frees, locks, logs, does I/O or panics. Assets
   enter through `RenderCommand` and leave through the garbage queue.
6. **Safety lints.**
   - `unsafe_code` is forbidden. The one exception is `fk-plugins` (and
     its test plugin, `crates/fk-plugins/test-sine`): each use with
     `#[allow(unsafe_code)]` and a `// SAFETY:` comment, and only
     `fk-engine` may depend on it.
   - `unwrap`, `expect` and `panic` are denied outside tests.
   - `fk-model`, `fk-style`, `fk-synth`, `fk-engine`, `fk-backends`,
     `fk-control`, `fk-library` and `fk-plugins` deny `clippy::indexing_slicing` (use `get`); prefer `get` everywhere.
7. **Behaviour lives in `fk-model`.** Arranger rules are pure,
   allocation-free functions, one test per rule in spec §3 (named
   `rN_…`). The engine and the UI only execute and display.
8. **The UI never blocks.** No file-system scans, file loading, dialogs,
   device enumeration or waits on the UI thread.
9. **Never crash on bad data.** Untrusted inputs (styles, MIDI files,
   SoundFonts, SFZ, samples, state files) degrade to "not available" with a
   log line. Parsers are total and fuzzed.
10. **Nothing plays by itself** after a start, restart or crash.
11. **Licence.** `GPL-3.0-or-later` plus the attribution term in `NOTICE`
    (section 7(b)): the About window must keep showing the author
    attribution with its link. New crates inherit `license.workspace = true`.
12. **Shared code** lives in [Fauste Core](https://github.com/sanchezfauste/fauste-core):
    audio output, file decoding and signal processing for every Fauste
    application. This one does not use it yet: `fk-backends` is its own. Look
    there before writing something general with audio. Code enters it when two
    applications use it, or when one uses it and others could reuse it as it
    is. [Its guide](https://github.com/sanchezfauste/fauste-core/blob/master/docs/technical/using.md)
    says how to use it and how to bring code to it.

## Commands

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                          # no audio device, MIDI port or display needed
cargo test -p <crate> --test it <file>::<name>  # focused run (one integration binary per crate)
cargo deny check                                # after dependency changes
scripts/prune_target.py                         # free disk: old builds (`pre-push` runs it over 10 GB)
python3 -m unittest discover -s scripts/tests    # its tests
cargo build --workspace && cargo run -p fk-app  # run the app (FAUSTE_KEYS_HOME=<dir> for a scratch state); the build puts the plugin helper next to it
cargo test --release -p fk-style --test it corpus:: -- --ignored --nocapture   # parse a style collection and round-trip it through the writer (FK_TEST_STYLES=<dir>)
cargo test --release -p fk-library --test it corpus:: -- --ignored --nocapture # index and search a style collection (FK_TEST_STYLES=<dir>)
cargo test --release -p fk-midi --test it corpus:: -- --ignored --nocapture    # parse a MIDI collection (FK_TEST_MIDI=<dir>)
cargo test --release -p fk-synth --test it sf2_corpus -- --ignored --nocapture # load SoundFonts (FK_TEST_SF2=<dir>)
cargo test --release -p fk-synth --test it sfz_corpus -- --ignored --nocapture # load SFZ instruments (FK_TEST_SFZ=<dir>)
cargo test --release -p fk-engine --test it stress:: -- --ignored               # three hours of simulated random play
cargo run --release -p fk-engine --example render_style -- STYLE SF2 OUT.wav     # render a style over a fixed progression to listen to
cargo +nightly fuzz run --fuzz-dir fuzz smf                                    # fuzz the SMF reader (cargo-fuzz)
cargo +nightly fuzz run --fuzz-dir fuzz style                                  # fuzz the style parser
cargo +nightly fuzz run --fuzz-dir fuzz sf2                                    # fuzz the SoundFont reader and loader
cargo +nightly fuzz run --fuzz-dir fuzz sfz                                    # fuzz the SFZ parser, loader and articulation rules
scripts/check-commits.sh origin/master                                         # commit subjects vs Conventional Commits
scripts/site/screenshots.sh --out /tmp/shots                                   # take the README and guide screenshots to look at a change (needs a GPU or Mesa's lavapipe); docs/images is the workflow's
scripts/site/compare-screenshots.sh /tmp/shots                                 # which screenshots really changed against docs/images
scripts/site/build.sh && scripts/site/check-links.sh target/site && scripts/site/check-translations.sh target/site   # build and check the website (the landing page and the guide in every language)
python3 -m unittest discover -s scripts/site/tests -p 'test_*.py' && node --test 'scripts/site/tests/*.test.js'   # the site scripts' tests
python3 scripts/site/landing.py hash                                           # the [source-hash] of site/locales/en.toml, for its translations
scripts/package/linux.sh x86_64-unknown-linux-gnu                              # build the archive, .deb, .rpm and AppImage into dist/
python3 scripts/site/guide.py changed                                          # English guide pages changed since each translation
```

Only commit when fmt, clippy and the whole test suite pass:

```sh
if cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings \
   && cargo test --workspace; then git commit ...; fi
```

## Workflow and skills

The project uses the **superpowers** skills in Claude Code:

| When | Skill |
|---|---|
| New feature, phase or behaviour change | `superpowers:brainstorming` → update the spec in `docs/superpowers/specs/` |
| Turning a spec into work | `superpowers:writing-plans` → `docs/superpowers/plans/YYYY-MM-DD-phaseN-planM-<topic>.md` (English) |
| Implementing a plan | `superpowers:executing-plans` (inline, the default here) or `superpowers:subagent-driven-development` |
| Any code | `superpowers:test-driven-development`: watch every new test fail first |
| Any bug or unexpected output | `superpowers:systematic-debugging` |
| Before saying "done" | `superpowers:verification-before-completion` |
| End of a plan | `superpowers:requesting-code-review` with a fresh reviewer on the most capable model; fix Critical and Important findings test-first, defer the Minor ones in the ledger |
| Merging | `superpowers:finishing-a-development-branch` |

Progress ledgers live in `.superpowers/sdd/<plan>/progress.md` (git-ignored).
Record every deviation from a plan as
`Ruling: <decision> — <why> — <cost if wrong>`.

### Hooks and project agents (`.claude/`)

`.claude/settings.json` runs three hooks (bash and `jq`):

- `rustfmt-on-edit.sh` formats each `.rs` file an agent edits.
- `guard-protected-files.sh` refuses edits to `CHANGELOG.md` and
  `.release-please-manifest.json` (release-please owns them).
- `guard-confidential-names.sh` enforces rule 2: before a commit, a push or
  `gh` text goes out, it looks for the names listed in a local file
  (`$FAUSTE_KEYS_FORBIDDEN_NAMES`, else
  `~/.config/fauste-keys/forbidden-names.txt`; one name per line, whole
  words, case-insensitive, `=` for case-sensitive). The list is never
  committed; without it the hook does nothing.

Read-only review agents in `.claude/agents/`:

| When | Agent |
|---|---|
| A diff touches code the audio callback runs (render, sequencers, synth, effects, backend render, model functions the render calls) | `rt-safety-reviewer` |
| Before opening a PR, and at the end of a plan | `docs-sync-checker` |

### Finding code

When a local CodeGraph index exists (`.codegraph/`, git-ignored; built by
the maintainer with `codegraph init`), use `codegraph_explore` (pass this
repo as `projectPath`) before grep or reading files.

### Pull requests

Every change reaches `master` through a pull request on GitHub
(`git@github.com:sanchezfauste/fauste-keys.git`); nothing is merged
locally.

1. Branch from an up-to-date `master`: `feat/…`, `fix/…`, `docs/…`,
   `ci/…`, `chore/…`.
2. Commit with fmt, clippy and the whole suite green (see Commands).
3. Push the branch and open a PR with `gh pr create`, following
   `.github/pull_request_template.md`. The title is a Conventional Commit
   summary.
4. Wait for CI on all three OSes (`gh pr checks --watch`). A red check is
   fixed on the branch, never bypassed.
5. When the plan's review is done and CI is green, merge with
   `gh pr merge --merge --delete-branch`, then update the local `master`.

### Documentation is part of every change

A change is not done until everything that describes it says the same:
`README.md`, the user guide in `docs/user/` (the translations in
`docs/i18n/` are regenerated before a release, see
`docs/technical/user-guide.md`), the landing page in `site/` (every
`site/locales` file in the same change), the technical docs in
`docs/technical/`, the spec when behaviour changes, the plan, this file
when the workflow, commands or layout change, and UI strings in every
locale file.

## Commits and releases

- Conventional Commits: `type(scope)!: summary`. Types: `feat`, `fix`,
  `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `style`,
  `revert`. Scopes are crate names without `fk-` (`model`, `midi`,
  `style`, `synth`, `engine`, `backends`, `control`, `store`, `library`,
  `plugins`, `app`) or
  areas (`deps`, `ci`, `docs`). `.githooks/commit-msg` checks the subject
  (`git config core.hooksPath .githooks` once per clone).
- The body explains *why*. Agent commits end with the co-author trailer the
  harness provides.
- SemVer. release-please owns `CHANGELOG.md`, the version in `Cargo.toml`
  and `Cargo.lock`, and `.release-please-manifest.json` (a new crate is
  added to the `extra-files` of `release-please-config.json`). Never edit
  them by hand outside a release PR.

## Where things are

| Path | Content |
|---|---|
| `crates/fk-model` | Config, domain types, pure arranger logic (chords, sections, transposition, zones, velocity curves), the sound map and its resolution |
| `crates/fk-midi` | MIDI messages, Standard MIDI File reading, the `Song` a file plays as (tempo and meter maps, chase state) and its `Lyrics` |
| `crates/fk-style` | Style file parsing (SMF + `CASM` chord tables) into a `Style`, the style writer, and the style editor's edits |
| `crates/fk-synth` | Sampler: SF2/SF3 and SFZ loaders, instrument model, voices, effects |
| `crates/fk-engine` | The render (sequencers + synth), the audio device and virtual clock, conductor, loader, sound sources, snapshots, telemetry |
| `crates/fk-backends` | `AudioCallback` trait, cpal, Null, Offline |
| `crates/fk-control` | MIDI input hub (bindings, pedals as switches, learn), the port service with hot-plug, midir |
| `crates/fk-plugins` | CLAP instrument hosting, the one crate allowed `unsafe`: the shared-memory link, the CLAP wrapper, the `fauste-keys-plugin-host` helper binary and its client; `test-sine/` is the test plugin the tests build |
| `crates/fk-library` | The library of styles and MIDI songs: the SQLite index (a rebuildable cache), the incremental scan, the search |
| `crates/fk-store` | Persistence, migrations, lenient config, the sound map file |
| `crates/fk-app` | egui UI, services thread, session start-up, logging, crash reports, locales, the `fauste-keys` binary |
| `docs/superpowers/specs` | The binding design spec |
| `docs/superpowers/plans` | Implementation plans |
| `docs/user`, `docs/technical` | User and technical documentation |
| `docs/i18n`, `docs/images`, `docs/book.toml`, `docs/book-assets` | The guide's AI translations, its screenshots, and the mdBook set-up with the language menu |
| `test-data/` | Local corpora for opt-in tests (git-ignored except its README) |
| `fuzz/` | cargo-fuzz targets (`smf`, `style`, `sf2`, `sfz`), a workspace of their own built with nightly |
| `.github/` | CI (`ci.yml`: fmt, clippy and tests on Linux, Windows and macOS, cargo-deny, the fuzz build, the Linux packages on the release image, the release version bump), `commits.yml` (Conventional Commits for PR titles and commits), `release-please.yml`, `release-build.yml` (the packages of a release; a dry run on pull requests that touch them), nightly `fuzz.yml`, `pages.yml` (the website on GitHub Pages), `screenshots.yml` (a pull request when the screenshots change), Dependabot, the PR and issue templates, `actions/apt-install` (cached Ubuntu packages) |
| `site/` | The landing page and the privacy policy, with their texts in `site/locales` |
| `packaging/` | Icons, desktop entry, AppStream metainfo, macOS, Windows and Flatpak packaging files |
| `scripts/` | `check-*.sh` (commit subjects, start-up libraries, the Windows GUI subsystem, the release bump); `package-release.sh` and `package/` (the release packages, see `docs/technical/release-process.md`); `site/`: the screenshots, the website build and its checks (see `docs/technical/user-guide.md`) |

## Testing notes

- Screenshots: nobody retakes `docs/images` by hand, and a feature pull
  request never carries them. After a merge to `master` that touches the
  interface, its strings, the scene or the screenshot scripts, the
  `screenshots` workflow (`.github/workflows/screenshots.yml`) takes the
  English set, keeps only the images that really differ
  (`scripts/site/compare-screenshots.sh`, ImageMagick with a fuzz) and
  opens or updates one pull request from `docs/retake-screenshots` (it
  closes it when nothing differs any more). Review those images before
  merging it; with `GITHUB_TOKEN` it starts no CI (close and reopen it).
  To look at a change before merging, take a set with
  `scripts/site/screenshots.sh --out <dir>`. The translated guides'
  screenshots are taken at publish time and never committed.

- Integration tests: one binary per crate. A new test file goes into
  `crates/<crate>/tests/it/` with a `mod` line in `tests/it/main.rs`.
- Engine tests use the `Offline` backend and drive time explicitly. Never
  sleep to wait for audio.
- `assert_no_alloc` wraps the render in tests.
- Test fixtures (SMF, style chunks, tiny SF2, SFZ with WAVs) are generated
  by writer helpers in the tests' support modules, never committed binaries
  where a writer can produce them.
