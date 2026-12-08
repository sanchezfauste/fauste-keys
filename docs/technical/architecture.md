# Architecture

Fauste Keys is a Cargo workspace (spec §2.1). Implemented so far:

| Crate | Status | Content |
|---|---|---|
| `fk-model` | partial | `config` (every user value with default and range), `note` (`KeySet`, `PitchClass`), `chord` (the 34-type chord dictionary, `Chord`), `recognize` (fingered and single-finger chord recognition, R6–R8, R10), `touch` (`VelocityCurve`, R5), `zones` (`KeyboardRouter`, R1–R3) |
| `fk-midi` | done for Phase 1 | `MidiMessage` (live input parsing, wire bytes), `parse_smf` (format 0 and 1, total, with warnings for damaged tracks), `trailing_chunks` (the chunks after the tracks, used for style files); `testing::SmfWriter` behind the `testing` feature |
| `fk-store` | partial | `AppPaths` (`FAUSTE_KEYS_HOME`), `write_atomic` with backups, `load_config`/`save_config` (lenient, quarantine, newer-version protection) |
| `fk-style`, `fk-synth`, `fk-engine`, `fk-backends`, `fk-control`, `fk-app` | planned | Phase 1, plans 2–5 |

Dependency direction: `fk-store → fk-model`; `fk-midi` depends on nothing
internal; `fk-model` depends on nothing internal.

## Real-time functions

`recognize`, `VelocityCurve::apply`, `KeyboardRouter` and `KeySet` will run
on the audio thread. They use fixed-size data (`KeySet` is two `u64`s, the
router a 128-entry array) and never allocate; tests check this with
`assert_no_alloc`. `VelocityCurve::Table` holds a `Vec` built off the audio
thread and only read there.

## Chord recognition

The fingered algorithm reads the pitch classes of the held chord-zone keys:
one key is a major chord, one pitch class in several octaves is 1+8.
Otherwise an exact match of a chord type's intervals always beats a match
that needs the optional perfect fifth left out, so F-A-D reads as D minor
(not F6 without its fifth) and 7aug is not read as 7(b13) without its
fifth. Within each kind of match the lowest key's pitch class is preferred
as root, then the earliest type in dictionary order, then the lowest root.
Single finger takes the highest key as root; with more than three keys it reads the chord as fingered.
