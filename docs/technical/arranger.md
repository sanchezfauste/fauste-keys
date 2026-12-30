# Arranger rules

The pure, allocation-free functions of `fk-model` that decide what the
accompaniment plays (spec §3). The render and the conductor call them.

## Chord recognition

The fingered algorithm reads the pitch classes of the held chord-zone keys:
one key is a major chord, one pitch class in several octaves is 1+8.
Otherwise an exact match of a chord type's intervals always beats a match
that needs the optional perfect fifth left out, so F-A-D reads as D minor
(not F6 without its fifth) and 7aug is not read as 7(b13) without its
fifth. Within each kind of match the lowest key's pitch class is preferred
as root, then the earliest type in dictionary order, then the lowest root.
Single finger (the default) takes the highest key as root, unless three
keys form a full triad (C-E-G is C, not G7; only exact major, minor,
augmented or diminished triads, so the one-finger seventh shapes keep
their meaning); with more than three keys
it reads the chord as fingered. It reads the keys when the window below
ends, so a chord struck key by key never passes through one-finger shapes;
a full triad (`is_full_triad`) struck together is read at once (R81), and
`ChordWindow::settle` leaves the window open only for keys that follow.
Full keyboard (R9) reads every held key, the split ignored while the
accompaniment is on, as fingered, when a window
(`arranger.chord_window_ms`) has passed since the last key-down
and the keys that went down in it make three or more pitch classes
(`recognize_full`), so melody notes over a held chord keep it.
`ChordWindow`, counted in frames, gathers those keys; the keyboard feeds
it and the render advances it after the input of each pass. The chord
zone's press is held back until the window ends, so sync start begins
with the chord. Fingered reads at once. In single finger, releasing every
key before the window ends reads the keys the tap struck.

## Section transport

`Transport` is a value the render will own. The player's requests
(`Request`: start/stop, variations, fills, `FillTo`, break, intros, endings, sync
start and stop, section restart, tempo, transpose, part mutes, panic) and the chord zone's
events change it and return an `Action` for the sequencer (`Start`, `Stop`,
`Restart` the section, or `Enter` a fill part-way through a bar). The sequencer reports every bar
line of the playing section with `bar_line(section_ended)`, and the
transport answers `Continue`, `Switch(section)` or `Stop`. Every change
except an early fill happens on a bar line (R23). Sections a style lacks
are skipped through `SectionSet::main_for` and `fill_toward` (R20, R22).
Part solos (`ToggleSolo`, R72) sit beside the mutes: `silenced()` is
the mutes plus, while any part is soloed, every part not soloed. The
render plays `silenced()`, releases the notes of parts it newly
silences, and `TransportView` carries the solos for the UI. `SetMutes`
(a registration's recall) clears the solos.

Later presses and pending requests follow one rule set: a pending ending
is cancelled only by Start/Stop or Panic; a variation press while a fill
plays or waits retargets that fill; a variation press plays the fill
toward its main only when `fill_on_change` (AUTO FILL, off by default)
is set, else it switches at the bar line; `FillTo(v)` (R73) always
plays the fill toward `v` and then Main `v` (the playing main's own fill
when `v` plays), retargets a fill already playing, only selects `v`
while stopped, switches at the bar when the style has no fills, and
keeps a pending ending; `NextVariation` steps to the next main
the style has; loading a style while running keeps what is pending when
the new style has it (R13).

`Request::RestartSection` (R79) returns `Action::Restart` while running:
the sequencer takes the playing section to its first tick; what is pending
stays pending.

When the hand changes the chord, a note that attacked at most
`arranger.late_chord_ms` before the first key follows `correct` instead of
its retrigger rule: it attacks again at the new pitch (R83).

## Chord loop

`fk_model::chord_loop` (R75–R80). A `ChordLoop` is a number of bars and its
`LoopChord`s, each at a bar and a position in it (`LOOP_TPQ`, 960, per
quarter note, whatever the style's resolution), as played before the
transpose. `ChordLooper` is the state machine the render owns: two
independent states, recording and playing (each off, waiting for a bar line,
or on), that the render moves with `request` (the two keys), `struck` (a
chord from the keys), `started`, `bar_line`, `restarted` and `stopped`. It
answers `chord_at` and `next_change` for a position in the bar.

- It never allocates. A recording is written in a *blank* loop with room for
  `chord_loop.max_bars` made beforehand (`Arc::get_mut`: nobody else holds
  it); with no blank yet, the recording goes on waiting. Finished, the blank
  becomes the loop (`take_recorded` gives a clone once), and the conductor
  sends another blank.
- Loops it lets go of wait in `take_gone` for the render to send away.
- `suspend` makes it wait while a preview or the style editor plays.
- `sanitize` and the lenient reader bring a hand-edited loop into order: the
  chords are sorted, the ones that cannot be read or lie past the bars are
  dropped, and a loop left with none is no loop.

## Note transposition

`fk_model::transpose` holds the rules (spec §3.5); the render calls them,
so they are pure and allocation-free. The style-format guide describes
each value in words and gives a few worked examples, but no note tables;
the tables here are this program's reading of those words:

- **Chord scales and voice slots.** Every chord type has a seven-note
  scale (`SCALES`, for melodic lines) and a row of seven chord functions,
  [root, third, fifth, seventh, ninth, eleventh, thirteenth] (`VOICES`).
  A function the type lacks gets a tone it has.
- **NTT.**
  - Bypass returns the note.
  - Melody maps the note's scale degree in the source chord to the same
    degree in the played chord.
  - Chord maps chord functions; a note outside the chord falls back to
    the scale.
  - The minor tables move only the third, and depending on the table the
    sixth, the seventh and the fifth, between major and minor.
  - With `bass_on`, the source root plays the chord's bass note.
- **NTR.**
  - Root transposition moves the whole voicing by the root interval. Roots
    above the high key sit an octave down.
  - Root fixed with the chord table puts each note at the nearest pitch of
    its target class; with any other table the root makes one nearest move
    and the line keeps its shape. With the chord table, the source's three most important tones map onto the
    played chord's in the rotation that moves them least (the guide's C → F
    example: C3 E3 G3 → C3 F3 A3).
  - The guitar rule maps source notes to strings. B, A, G, F, E and D pick
    the strings from high to low, C plays the root and C# the fifth. The
    note's octave picks the fret position, and each string plays its lowest
    chord tone in that position.
- **Limits.** The result folds into the low and high limits by octaves. A
  range narrower than an octave can drop a note (`None`).
- **Mutes (R29).** `ChannelRules::plays` checks the chord's root and type
  against the masks.
- **Retrigger (R31).** `retrigger` says what a sounding note does on a
  chord change:
  - `Keep` when its key does not change.
  - `Release` for stop, or when no octave fits.
  - `Shift` for the pitch-shift rules: the synth moves the voice without a
    new attack.
  - `Restrike` for the retrigger rules, and for the note generator, which
    is not implemented.
  - The "to root" variants aim at the new root nearest to the sounding key.
  - `Sounding::retune` applies a part's decisions together: every note-off
    first (releases and the keys restrikes leave), then all shifts in one
    `Output::shift`, then the restrikes' note-ons.
- **Shared keys.** Two source notes of a part can land on one key (root
  fixed folds B and C onto C under C major). The key is released only when
  the last of them ends: `Sounding` sends no note-off (on a note-off, a
  steal or a chord-change release) while another note of the part still
  holds that key.

The guide's worked examples are tests (`r30_…`), and
`tests/it/golden/transpose_cm7.txt` pins every (NTR, NTT) pair × chord type
× root C, F#, B for the notes of one octave over CM7.

## Sound map

`fk_model::soundmap` resolves a `SoundRequest { msb, lsb, program, drum }`
through a `SoundCatalog` (spec §4.3). A request is a drum request when
`drum` is set or its MSB is in `sound.drum_bank_msbs`. Order: (1) an
entry with equal MSB, LSB and program whose target is loaded (`Exact`);
(2) an entry with equal MSB and program and no LSB whose target is
loaded (`SameMsbProgram`); (3) General MIDI: a drum request finds bank
16384 at the program, else program 0 of that bank; otherwise bank 0 at
the program (`GeneralMidi`); (4) the first sound of the first source
(`FirstSound`); else `Nothing`. Transpose, volume offset, velocity
zones and key range come from the most specific matching entry (program counts more
than LSB; an MSB-only entry matches every program), whatever level found
the sound. `apply_zones` (allocation-free) lets the first zone holding
the velocity decide: `Play`, `Drop`, or `Remap` linearly with rounding;
no zone leaves it unchanged. The default map (numbers only) remaps MSB 8
velocities 1–100 onto 1–127, drops 101–127 and keys 96 and up (its strum and
fret-noise keys), and names the General MIDI
program of the MSB 8 and MSB 49 programs the reference collection uses, banks that do not number their
sounds by General MIDI (a bass at MSB 8 program 17 would otherwise play an
organ). Each MSB 8 entry repeats the bank's zones and key range, because the most
specific entry's apply. `SoundAdjust::keys` carries the key range to the
render, where `Output::adjust` drops a note-on out of range (and its
note-off) like one a velocity zone drops. `fk-store` reads and
writes it as `soundmap.json` (see [persistence](persistence.md)).
