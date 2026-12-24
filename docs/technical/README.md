# Fauste Keys — Technical documentation

For developers and maintainers. The binding design is the spec,
[`docs/superpowers/specs/2026-12-08-fauste-keys-design.md`](../superpowers/specs/2026-12-08-fauste-keys-design.md).
These pages describe what is **implemented** and how.

| Document | Content |
|---|---|
| [Architecture](architecture.md) | Crates and what each holds, dependency direction, data flow |
| [Threading and real time](threading-and-realtime.md) | Every thread, its priority, what it may do, how threads talk, panic containment |
| [Arranger rules](arranger.md) | Chord recognition, section transport, note transposition, the sound map |
| [Styles](styles.md) | Style file parsing, the style editor and writer, the style sequencer |
| [MIDI songs](songs.md) | The song sequencer, lyrics, the score |
| [Synth](synth.md) | Voices, SoundFont and SFZ loading, sample decoding, disk streaming, effects, organ and arpeggiator, the voice chain |
| [Audio engine](audio-engine.md) | The render, the microphone, the audio device and the virtual clock, the part mixer, the loader, the conductor |
| [Audio backends](backends.md) | The `AudioCallback` trait and the cpal, Null and Offline backends |
| [Plugin instruments](plugins.md) | CLAP and VST3 hosting in a helper process |
| [Control input](control.md) | The input hub, bindings, pedals, ports with hot-plug |
| [Library](library.md) | The index of styles and songs, the scan, the search |
| [The application and its interface](ui.md) | Start-up, the session, the services thread, the egui interface, the settings |
| [Persistence and configuration](persistence.md) | Files, atomic writes, lenient loading, every configuration field, the sound map file |
| [Testing](testing.md) | Test layout, allocation checks, audio tests, fuzzing, corpus and stress tests |
| [The user guide and the website](user-guide.md) | The landing page, the guide as an mdBook, their translations, the screenshots, the site build and checks |
| [Release process](release-process.md) | Versioning, commits, release-please, packages, signing, repository setup |

The implementation plans in [`docs/superpowers/plans`](../superpowers/plans)
record how each part was built.
