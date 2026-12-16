# Fauste Keys — Technical documentation

For developers and maintainers. The binding design is the spec,
[`docs/superpowers/specs/2026-12-08-fauste-keys-design.md`](../superpowers/specs/2026-12-08-fauste-keys-design.md).
These pages describe what is **implemented** and how.

| Document | Content |
|---|---|
| [Architecture](architecture.md) | Crates, what exists today, dependency direction, real-time functions, section transport, style file parsing, note transposition, synth, SoundFont loading, sample decoding, SFZ loading, effects, sound map, the render, the style sequencer, backends, the audio device and the virtual clock, sound-map adjustments, the loader and sound sources, the conductor, control input, the app (session, services thread, interface) |
| [Persistence and configuration](persistence.md) | Files, atomic writes, lenient loading, every configuration field, the sound map file |
| [Testing](testing.md) | Test layout, allocation checks, audio tests, total parsers and fuzzing, corpus tests, engine and stress tests, conductor, loader and audio tests, control tests, app and interface tests |
| [The user guide and the website](user-guide.md) | The guide as an mdBook, its AI translations in `docs/i18n`, the language menu, the screenshots taken from a scripted scene in every language, the site build and checks, the `pages` and `screenshots` workflows |

The implementation plans in [`docs/superpowers/plans`](../superpowers/plans)
record how each part was built.
