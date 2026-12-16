# Fauste Keys

Fauste Keys turns a computer and any MIDI keyboard — even a plain digital
piano with no accompaniment features — into an arranger keyboard: the left
hand plays chords, an automatic accompaniment built from style files
follows them, the right hand plays layered sounds from SF2/SFZ libraries
(or CLAP and VST3 instrument plugins), and MIDI songs can be played along with. It is
designed for live performance first, and runs on Linux, Windows and macOS.

**Status:** early development: Phases 1 to 6 are done, and Phase 7 is under way. Phase 2 added
the style library (index your style folders, search by name, folder or
song title, favourites, preview), registrations (store the panel set-up
in banks of slots and recall it in one press), setlists with a
full-screen stage mode, and a bindings editor (every action on a MIDI
control and a computer key). Phase 3 added MIDI songs: they play through
your sound libraries with tempo, transpose, mute and solo, their lyrics
show on the main and stage screens, and the library, registrations,
setlists and controls handle them like styles. Phase 4 added SFZ
articulations, disk streaming of large samples, insert effects per
keyboard part, a guide to finding better sounds, and CLAP instrument
plugins on the keyboard parts, with their own windows. Phase 5 added
full-keyboard chords, style presets, Right 3, harmony and echo, phrase
pads and stage text. Phase 6 added audio and MIDI recording, singing
through a microphone with a voice chain, and MIDI output with local
echo. Phase 7 has added VST3 instrument plugins, a score of the song and of what you play, a drawbar organ, an arpeggiator and a style editor (record, edit on a note grid, set transposition rules, combine and save styles, with undo). See the
[design spec](docs/superpowers/specs/2026-12-08-fauste-keys-design.md).

## Roadmap

| Phase | Goal |
|---|---|
| 1 | Play with accompaniment: styles, chords, sampler, sound map |
| 2 | Stage ready: library browser, registrations, setlists, pedals and controllers |
| 3 | MIDI song player with lyrics |
| 4 | Better sound: CLAP plugins, insert effects, articulations, streaming |
| 5 | Musicality: full-keyboard chords, style presets, harmony, pads |
| 6 | Record and connect: recording, microphone effects, MIDI out |
| 7 | Advanced: VST3, score, drawbar organ and arpeggiator, style editor |

## Building

```sh
cargo test --workspace
cargo build --release --workspace # the app and the plugin helper next to it
cargo run --release -p fk-app     # the app
```

The [user guide](docs/user/README.md) starts with
[getting started](docs/user/getting-started.md). The app ships no
sounds: [finding better sounds](docs/user/sounds.md) explains what
libraries to look for and where they are published.

The [technical documentation](docs/technical/README.md) describes how it
works.

## Licence

GPL-3.0-or-later with an attribution term; see [`LICENSE`](LICENSE) and
[`NOTICE`](NOTICE).
