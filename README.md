<p align="center">
  <img src="packaging/icons/fauste-keys-128.png" alt="Fauste Keys icon" width="128" height="128">
</p>

<h1 align="center">Fauste Keys</h1>

<p align="center"><strong>An arranger keyboard on your computer: styles that follow your chords, layered sounds, MIDI songs with lyrics.</strong></p>

<p align="center">
  <a href="https://github.com/sanchezfauste/fauste-keys/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/sanchezfauste/fauste-keys?display_name=tag&sort=semver"></a>
  <a href="https://github.com/sanchezfauste/fauste-keys/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/sanchezfauste/fauste-keys/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="Licence: GPL-3.0-or-later" src="https://img.shields.io/badge/licence-GPL--3.0--or--later-blue.svg"></a>
  <img alt="Platforms: Linux, Windows, macOS" src="https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-lightgrey.svg">
</p>

<p align="center">
  <a href="https://github.com/sanchezfauste/fauste-keys/releases/latest"><strong>Download</strong></a>
  &middot;
  <a href="https://sanchezfauste.com/fauste-keys/"><strong>Website</strong></a>
  &middot;
  <a href="https://sanchezfauste.com/fauste-keys/guide/"><strong>User guide</strong></a>
</p>

**Fauste Keys** is a desktop application for Linux, Windows and macOS,
written in Rust, that turns a computer and any MIDI keyboard, even a plain
digital piano with no accompaniment features, into an arranger keyboard:
the left hand plays chords, an automatic accompaniment built from style
files follows them, the right hand plays layered sounds from SF2/SFZ
libraries (or CLAP and VST3 instrument plugins), and MIDI songs can be
played along with, lyrics and score included. It is designed for live
performance first, with an audio engine that the interface can never
block.

The user guide is in English, with an AI translation into Español.

> **Built with AI assistance, provided as is.** Fauste Keys, its
> documentation and its translations were developed with substantial help
> from AI tools. It comes without any warranty and you use it at your own
> risk: see the [Disclaimer](#disclaimer).

![Main screen](docs/images/main-screen.png)

## Contents

[Features](#features) · [Platform support](#platform-support) · [Install](#install) · [Build from source](#build-from-source) · [Develop](#develop) · [How it is built](#how-it-is-built) · [Versioning and releases](#versioning-and-releases) · [Roadmap](#roadmap) · [Documentation](#documentation) · [Working with AI agents](#working-with-ai-agents) · [The Fauste family](#the-fauste-family) · [Contributing](#contributing) · [Security](#security) · [Disclaimer](#disclaimer) · [Licence](#licence)

## Features

- **Styles that follow your chords:** style files (Standard MIDI Files
  with a `CASM` chord table) play Intro 1–3, Main A–D, fills, Break and
  Ending 1–3, transposed to the chord you hold under the split point.
  Single-finger, fingered and full-keyboard chord modes, sync start and
  stop, tap tempo, transpose, and a mixer: every style part muted, soloed
  or set with its own fader, remembered per style. See
  [getting started](docs/user/getting-started.md#playing).
- **Chord loop:** record the chords of a tune over the style, let them go
  round while both hands play, and keep them in a registration; a key takes
  the section back to its first beat. See
  [the chord loop](docs/user/getting-started.md#the-chord-loop).
- **Keyboard parts:** Right 1, Right 2, Right 3 and Left, each with its
  own sound (stepped through with arrows while you play), volume,
  octave and insert effect (rotary speaker, amp,
  delay, distortion, phaser), harmony and echo under Right 1, and
  **style presets** that set the parts up as the style suggests.
- **A sampler for your sound libraries:** SF2 and SF3 SoundFonts and SFZ
  instruments (with articulations and disk streaming of large samples),
  a sound map that finds the nearest sound when a style asks for one the
  libraries lack, reverb and chorus. The app ships no sounds:
  [finding better sounds](docs/user/sounds.md) explains what to look for.
- **Plugin instruments:** CLAP and VST3 instruments on the keyboard
  parts, each in its own process, with their own windows; a plugin that
  crashes or is too slow falls back to a library sound.
- **Drawbar organ and arpeggiator:** an organ with nine drawbars,
  percussion, key click and vibrato and chorus that needs no library,
  and an arpeggiator per right-hand part with patterns, rates, octaves,
  gate, swing and latch.
- **Phrase pads:** four pads that play short MIDI phrases moved to the
  chord you hold.
- **Library:** index your style and song folders, search by name, folder
  or song title, keep favourites, and preview a style before loading it.
  See [the library](docs/user/library.md).
- **Registrations:** the whole panel set-up in banks of slots, recalled
  in one press, with parts of it frozen. See
  [registrations](docs/user/registrations.md).
- **As you left it:** the style, tempo, volumes and the rest of the panel
  come back at the next start, stopped. See
  [coming back](docs/user/getting-started.md#coming-back).
- **Setlists and stage mode:** registrations and songs in the order of a
  gig, with notes, walked through with a pedal, and a full-screen stage
  view with large type. See [setlists](docs/user/setlists.md).
- **MIDI songs:** play Standard MIDI Files through your libraries with
  tempo, transpose, mute, solo and a fader per channel; their **lyrics** show on
  the main and stage screens, and their **score** is written out, with a
  live staff of what you play. See [MIDI songs](docs/user/songs.md).
- **Style editor:** make a style from scratch or from a copy: record each
  part with count-in, click and quantise, edit notes on a grid, set the
  transposition rules, copy parts and sections from another style, undo
  and redo, and save. See [the style editor](docs/user/style-editor.md).
- **Record and connect:** record a performance to a WAV of the sound and
  a MIDI file of what was played; sing through a microphone with a voice
  chain; send the keyboard, the accompaniment or the song to a MIDI
  output, with local echo.
- **Controls:** every action on a MIDI control (pedals as switches,
  learned in one press) and on a computer key; the computer keyboard can
  also play notes.
- **Resilient:** a lost audio device keeps time on a virtual clock and
  comes back by itself; the interface recovers from a panic without
  touching the audio; bad style, MIDI, SoundFont and SFZ files degrade to
  "not available"; and nothing plays by itself after a start, a restart
  or a crash.
- **Two-language interface** (Fluent): English and Spanish, following
  the system's language or the one chosen in Settings. The interface in
  every language, English included, was produced with AI and may contain
  errors. Corrections are welcome as issues or pull requests.

## Platform support

| OS | Audio | MIDI |
|---|---|---|
| Linux (x86-64, ARM64) | ALSA (PipeWire and PulseAudio desktops through their ALSA plugin) | ALSA sequencer |
| Windows 10/11 (x86-64) | WASAPI | Windows MIDI |
| macOS (Intel, Apple silicon) | Core Audio | Core MIDI |

MIDI ports are found as they are plugged in. With no audio device the
app keeps running on a virtual clock and picks the device up when it
appears.

Formats: style files (`.sty`, `.prs`, `.sst`, `.bcs`, `.pst`, `.pcs`:
Standard MIDI Files with a `CASM` chord table), Standard MIDI Files
(`.mid`, `.midi`, `.kar`) with their lyrics, SF2 and SF3 SoundFonts, SFZ
instruments with WAV, FLAC and Ogg Vorbis samples, and CLAP and VST3
instrument plugins.

## Install

Download a package from
[Releases](https://github.com/sanchezfauste/fauste-keys/releases). Each file
has a `.sha256` next to it.

| Platform | Packages |
|---|---|
| Debian, Ubuntu | `fauste-keys_<version>_amd64.deb` / `_arm64.deb`: `sudo apt install ./fauste-keys_*.deb` |
| Fedora, openSUSE | `fauste-keys-<version>-1.x86_64.rpm` / `.aarch64.rpm`: `sudo dnf install ./fauste-keys-*.rpm` |
| Any Linux | `fauste-keys-<version>-x86_64.AppImage` / `-aarch64.AppImage`, or the Flatpak bundle `fauste-keys-<version>-x86_64.flatpak` |
| Windows | `fauste-keys-<version>-x86_64-pc-windows-msvc.msi` |
| macOS | `fauste-keys-<version>-macos-universal.dmg` (Apple silicon and Intel) |
| All | Portable archives (`.tar.gz`, `.zip`) per target |

See [getting started](docs/user/getting-started.md#install) for installing,
updating and removing each one, and for the first start of unsigned builds
on macOS and Windows.

## Build from source

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.98.1, edition
2024). Install [rustup](https://rustup.rs); it picks the right version by
itself.

### Linux

| Distribution | Packages |
|---|---|
| Debian, Ubuntu | `sudo apt install build-essential pkg-config libasound2-dev` |
| Fedora | `sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel` |
| Arch | `sudo pacman -S base-devel pkgconf alsa-lib` |

The window system libraries (X11 or Wayland, `libxkbcommon`, OpenGL) are
loaded at run time. Any desktop has them.

### Windows

Install the **Visual Studio Build Tools** with the *Desktop development
with C++* workload (MSVC and the Windows SDK), then rustup. Use the
default `x86_64-pc-windows-msvc` toolchain.

### macOS

```sh
xcode-select --install
```

### Build and run

```sh
git clone https://github.com/sanchezfauste/fauste-keys.git
cd fauste-keys
cargo build --release --workspace   # the app, and the plugin helper next to it
cargo run --release -p fk-app       # starts target/release/fauste-keys
```

The first command also builds `fauste-keys-plugin-host`, the helper that
runs CLAP and VST3 plugins; without it plugin instruments do not start
(everything else works).

`FAUSTE_KEYS_HOME` keeps every file of the application in one folder (a
scratch or portable state). Without it, the OS locations are used; see
[where the app keeps its files](docs/user/data-and-backups.md#where-the-app-keeps-its-files).

## Develop

### Workspace

| Crate | Role |
|---|---|
| [`fk-model`](crates/fk-model) | Config, domain types and the pure arranger rules (chords, sections, transposition, zones, velocity curves), the sound map |
| [`fk-midi`](crates/fk-midi) | MIDI messages, Standard MIDI File reading, songs (tempo and meter maps, chase state) and their lyrics |
| [`fk-style`](crates/fk-style) | Style file parsing into a `Style`, the style writer, the style editor's edits |
| [`fk-synth`](crates/fk-synth) | The sampler: SF2/SF3 and SFZ loaders, voices, the drawbar organ, effects |
| [`fk-engine`](crates/fk-engine) | The render (sequencers and synth), the audio device and virtual clock, the conductor, loader, snapshots and telemetry |
| [`fk-backends`](crates/fk-backends) | The audio callback trait; cpal, Null and Offline backends |
| [`fk-control`](crates/fk-control) | MIDI input (bindings, pedals as switches, learn), ports with hot-plug, MIDI output |
| [`fk-plugins`](crates/fk-plugins) | CLAP and VST3 instrument hosting in a helper process (the one crate allowed `unsafe`) |
| [`fk-library`](crates/fk-library) | The library of styles and songs: the SQLite index, the scan, the search |
| [`fk-store`](crates/fk-store) | Persistence, migrations, lenient configuration, the sound map file |
| [`fk-app`](crates/fk-app) | The egui application, the services thread and the `fauste-keys` binary |

### Everyday commands

```sh
cargo fmt --all                                        # format
cargo clippy --workspace --all-targets -- -D warnings  # lint (CI fails on any warning)
cargo test --workspace                                 # all tests: no audio device, MIDI port or display needed
cargo test -p fk-engine --test it conductor::          # one test file
cargo deny check                                       # licences, advisories, sources
RUST_LOG=debug cargo run -p fk-app                     # verbose logs
scripts/site/screenshots.sh                            # retake the README and guide screenshots
scripts/site/build.sh                                  # build the website (landing page and guide) into target/site
scripts/package/linux.sh x86_64-unknown-linux-gnu      # build the Linux packages into dist/
git config core.hooksPath .githooks                    # enable the Conventional Commits hook
```

The corpus tests, the stress test, the fuzz targets and the example that
renders a style to a WAV are listed in [`CLAUDE.md`](CLAUDE.md#commands)
and [Testing](docs/technical/testing.md).

### Rules the code follows

- **No `unsafe`** outside `fk-plugins`, and no `unwrap`, `expect` or
  `panic` outside tests. The engine-side crates deny
  `clippy::indexing_slicing`.
- **The audio callback never allocates, frees, locks, logs, does I/O or
  panics.** `assert_no_alloc` wraps the render in the tests.
- **Behaviour lives in `fk-model`:** arranger rules are pure,
  allocation-free functions, tested rule by rule.
- **No hardcoded product limits:** everything tunable is in `Config`,
  with defaults, ranges and lenient loading.
- **Never crash on bad data:** parsers are total and fuzzed.
- **TDD:** write the failing test first. Interface interactions are
  tested headlessly with `egui_kittest`.
- **English** for all code, identifiers, comments, commits and docs.
  Every UI string goes through Fluent, in `en-US` and every other locale
  file.

## How it is built

The design is a binding
[design spec](docs/superpowers/specs/2026-12-08-fauste-keys-design.md):
normative arranger rules, engine, synth, styles, songs, persistence,
interface, testing and phases. Each phase is split into implementation
plans in [`docs/superpowers/plans`](docs/superpowers/plans). Each plan is
executed task by task with test-driven development, reviewed by a fresh
reviewer, and reaches `master` through a pull request once CI is green on
every OS. Deviations and decisions are recorded as rulings in the plans.

In short:

- MIDI input goes through the **input hub** (bindings, pedals, learn) to
  the **conductor** thread, along with the interface's commands;
- the conductor applies the **pure arranger rules** of `fk-model` and
  sends sample-accurate commands to the **render**;
- the render runs the style and song sequencers and the sampler inside
  the audio callback, without allocating or locking; loaded assets enter
  through a command queue and leave through a garbage queue;
- styles, sound libraries and songs are loaded off the audio thread, and
  saving runs on the services thread;
- the interface reads immutable snapshots and never waits for the audio
  path.

Details are in the [technical documentation](docs/technical/README.md).

## Versioning and releases

- [Semantic Versioning](https://semver.org/spec/v2.0.0.html) and
  [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/)
  (`feat(engine): …`, `fix(app): …`, `docs: …`).
- [release-please](https://github.com/googleapis/release-please) keeps a
  release PR that bumps the version and writes the
  [changelog](CHANGELOG.md).
- Merging the release PR tags `vX.Y.Z`, publishes the GitHub release, and
  attaches packages for Linux (x86-64, ARM64), Windows (x86-64) and macOS
  (Intel, Apple silicon), with checksums and third-party licence notices.

See [Release process](docs/technical/release-process.md).

## Roadmap

| Phase | Content | Status |
|---|---|---|
| 1. Play with accompaniment | Styles, chords, sampler, sound map, the main screen | done |
| 2. Stage ready | Library browser, registrations, setlists and stage mode, pedals and controllers | done |
| 3. MIDI songs | The song player with lyrics, in the library, registrations and setlists | done |
| 4. Better sound | CLAP plugins, insert effects, SFZ articulations, disk streaming | done |
| 5. Musicality | Full-keyboard chords, style presets, Right 3, harmony and echo, phrase pads, stage text | done |
| 6. Record and connect | Audio and MIDI recording, microphone with a voice chain, MIDI output | done |
| 7. Advanced | VST3, the score, the drawbar organ and the arpeggiator, the style editor | in progress |

## Documentation

- [User guide](docs/user/README.md) (the source of the
  [online guide](https://sanchezfauste.com/fauste-keys/guide/), which is
  also available in Spanish, translated with AI; its screenshots are
  taken from a scripted scene in every language)
- [Technical documentation](docs/technical/README.md)
- [Design spec](docs/superpowers/specs/2026-12-08-fauste-keys-design.md)
  and [implementation plans](docs/superpowers/plans)

## Working with AI agents

The project is developed with Claude Code and the **superpowers** skills.
[`CLAUDE.md`](CLAUDE.md) is the canonical guide for agents (rules,
commands, invariants, workflow). [`AGENTS.md`](AGENTS.md) points other
agents to it.

The repository's `.claude/` folder adds hooks (bash and `jq`: Rust files
are formatted on edit, release-managed files are protected, and the names
of other products are kept out of commits) and two read-only review
agents (real-time safety, documentation in step with the diff); see
"Hooks and project agents" in `CLAUDE.md`.

Install the skills from the official plugin marketplace inside Claude
Code (`/plugin` → *superpowers*). Use them as follows:

| Situation | Skill | How |
|---|---|---|
| A new feature or phase | `superpowers:brainstorming` | Explore the idea, agree the design, update the spec |
| A spec is agreed | `superpowers:writing-plans` | Write `docs/superpowers/plans/<date>-<phase>-<plan>.md` with tasks, interfaces and a review focus |
| Implementing a plan | `superpowers:executing-plans` (inline) or `superpowers:subagent-driven-development` | Task by task, with a ledger in `.superpowers/sdd/` |
| Writing any code | `superpowers:test-driven-development` | Red, green, refactor; never skip the failing run |
| A bug or a failing test | `superpowers:systematic-debugging` | Find the cause before changing code |
| Before claiming done | `superpowers:verification-before-completion` | Run the checks and read the output |
| After a plan | `superpowers:requesting-code-review` | A fresh reviewer on the most capable model reviews the whole branch |
| Handling review findings | `superpowers:receiving-code-review` | Verify each finding, then fix it test-first |
| Finishing | `superpowers:finishing-a-development-branch` | Green suite, then a pull request |

## The Fauste family

- [**Fauste Player**](https://github.com/sanchezfauste/fauste-player): radio playout for the desktop.
- **Fauste Keys**: an arranger keyboard for the desktop.
- [**Fauste Live**](https://github.com/sanchezfauste/fauste-live): sound cues for theatre, dance and events (no release yet).
- [**Fauste Audio Inspector**](https://github.com/sanchezfauste/fauste-audio-inspector): what an audio file really holds, explained (no release yet).
- [**Fauste Core**](https://github.com/sanchezfauste/fauste-core): the audio libraries they share.

## Contributing

Issues and pull requests are welcome: see [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Security

Report vulnerabilities privately: see [`SECURITY.md`](SECURITY.md).

## Disclaimer

Fauste Keys, its documentation and all its interface texts and
translations (English included) were developed with substantial help from
AI tools and may contain errors.

The program is provided "AS IS", without warranty of any kind, express
or implied, including the warranties of merchantability, fitness for a
particular purpose and non-infringement. You use it entirely at your own
risk. To the maximum extent permitted by applicable law, the author and
the contributors are not liable for any damages of any kind, whether
direct, indirect, incidental or consequential, including interrupted or
failed performances, loss of data, and damage to equipment or hearing
caused by audio levels.

You are solely responsible for checking that the program is fit for your
use, and for holding the rights and licences for the styles, songs,
sound libraries and plugins you use with it.

This notice summarises, and does not replace, sections 15 and 16 of the
[GNU General Public License](LICENSE) (disclaimer of warranty and
limitation of liability).

## Licence

Fauste Keys is free software, released under the
[GNU General Public License](LICENSE) version 3 or (at your option) any
later version (`GPL-3.0-or-later`). Copyright (C) 2026 Marc Sánchez
Fauste.

[`NOTICE`](NOTICE) adds one term, under section 7(b) of the licence:
anyone who conveys the program, modified or not, must keep this
attribution, with its link, in the program's About window (or the
equivalent screen that shows credits to users):

> [Fauste Keys](https://github.com/sanchezfauste/fauste-keys) by Marc Sánchez Fauste

A modified version may present it as "Based on Fauste Keys by Marc
Sánchez Fauste".

The name and the logo may be used freely.

Bundled third-party components keep their own licences:

- the Inter font: SIL Open Font License 1.1,
  [`OFL.txt`](crates/fk-app/assets/fonts/OFL.txt);
- the Noto Music font: SIL Open Font License 1.1,
  [`NotoMusic-OFL.txt`](crates/fk-app/assets/fonts/NotoMusic-OFL.txt);
- the Phosphor icons: MIT,
  [`Phosphor-MIT.txt`](crates/fk-app/assets/licenses/Phosphor-MIT.txt).

The About window (the info key at the top of the performance wing) shows the version, the
author attribution with the project link, the copyright, the licence, the
disclaimer and the bundled notices.
