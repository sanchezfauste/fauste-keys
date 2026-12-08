# Architecture

Fauste Keys is a Cargo workspace (spec §2.1). Implemented so far:

| Crate | Status | Content |
|---|---|---|
| `fk-model` | partial | `config` (every user value with default and range), `note` (`KeySet`, `PitchClass`), `chord` (the 34-type chord dictionary, `Chord`), `recognize` (fingered and single-finger chord recognition, R6–R8, R10), `touch` (`VelocityCurve`, R5), `zones` (`KeyboardRouter`, R1–R3), `section` (`Section`, `SectionSet` with the R20/R22 fallbacks), `transport` (the section state machine, R13–R28), `tap` (`TapTempo`, R24) |
| `fk-midi` | done for Phase 1 | `MidiMessage` (live input parsing, wire bytes), `parse_smf` (format 0 and 1, total, with warnings for damaged tracks), `trailing_chunks` (the chunks after the tracks, used for style files); `testing::SmfWriter` behind the `testing` feature |
| `fk-store` | partial | `AppPaths` (`FAUSTE_KEYS_HOME`), `write_atomic` with backups, `load_config`/`save_config` (lenient, quarantine, newer-version protection) |
| `fk-style` | partial | `parse_style` (total): the track split into sections, the setup events, tempo, time signature, generation, and the `CASM` chord-table records kept raw (decoded in Plan 2b) |
| `fk-synth`, `fk-engine`, `fk-backends`, `fk-control`, `fk-app` | planned | Phase 1, plans 3–5 |

Dependency direction: `fk-store → fk-model`; `fk-style → fk-midi, fk-model`;
`fk-midi` depends on nothing internal; `fk-model` depends on nothing internal.

## Real-time functions

`recognize`, `VelocityCurve::apply`, `KeyboardRouter`, `KeySet`, `Transport`
and `TapTempo` will run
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

## Section transport

`Transport` is a value the render will own. The player's requests
(`Request`: start/stop, variations, fills, break, intros, endings, sync
start and stop, tempo, transpose, part mutes, panic) and the chord zone's
events change it and return an `Action` for the sequencer (`Start`, `Stop`,
or `Enter` a fill part-way through a bar). The sequencer reports every bar
line of the playing section with `bar_line(section_ended)`, and the
transport answers `Continue`, `Switch(section)` or `Stop`. Every change
except an early fill happens on a bar line (R23). Sections a style lacks
are skipped through `SectionSet::main_for` and `fill_toward` (R20, R22).

Later presses and pending requests follow one rule set: a pending ending
is cancelled only by Start/Stop or Panic; a variation press while a fill
plays or waits retargets that fill; `NextVariation` steps to the next main
the style has; loading a style while running keeps what is pending when
the new style has it (R13).

## Style files

`parse_style` reads the first track with `parse_smf`. Each section runs
from its marker (`Main A`, `Fill In BA`, …) to the next marker or the end
of the track. Events before the first section go to `setup` (R33). Unknown
markers (`Triplet`, `Break AA`) and repeated ones drop their events with a
warning. Meta events inside sections are dropped; the first tempo and time
signature of the track are kept. After the track, the top-level chunks are
walked by their declared lengths. In about 4 % of real files the track's
declared length is off by a few bytes, so when the bytes at the declared
end are not a known chunk tag, `CASM` is searched for 8 bytes before to
16 bytes after that point. Inside `CASM`, every `CSEG` holds an `Sdec`
(the comma-separated sections it applies to) and the `Ctab` (generation 1)
or `Ctb2` (generation 2) records, each optionally followed by a 2-byte
`Cntt`. Records keep their source channel (byte 0) and part name
(bytes 1–8) and their whole body; the other fields are decoded in Plan 2b.
