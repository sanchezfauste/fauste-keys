# Phase 5 — Musicality (design)

This is the design of roadmap Phase 5 of
[`2026-12-08-fauste-keys-design.md`](2026-12-08-fauste-keys-design.md)
(§3.3 R9, §11). It is binding for the Phase 5 plans. As in the earlier
phases, *(call)* marks a decision taken here, and each plan adds its
"As built" notes.

## Intent

The luxury functions of an arranger: the player plays with both hands
across the whole keyboard, gets a ready keyboard setup that fits each
style, a harmony under the melody, short phrases on pads, and the text
of each song on the stage screen.

The maintainer asked for the phases to run to the end without
check-ins; the calls below are the designer's, each open to change.

**Goals**
- Full-keyboard chord mode (R9): chords read from every held key.
- Style presets: the four keyboard setups a style file carries (its
  `OTSc` chunk) are offered as one-touch buttons.
- Harmony and echo for Right 1.
- Phrase pads: four pads that play short MIDI phrases following the
  chord and the style's beat.
- The text of each setlist entry shown large in stage mode.

**Non-goals**
- Vocal harmony (out of scope in the main spec).
- Tremolo and trill harmony types. *(call: they need a scale model the
  app does not have; later.)*
- Pad phrases read from vendor pad files. *(call: pads play Standard
  MIDI Files the player picks; a vendor pad format would bind the app
  to one maker's files.)*

**Anti-goals**
- A setting that changes the sound without the player asking: a style
  load never applies a preset by itself.
- Anything on the audio thread that allocates (rule 5).

Right 3 is already a full keyboard part since Phase 1 (`KeyboardPart::
Right3`, channel 2); the roadmap item needs no more work.

## Plans

| Plan | Content |
|---|---|
| 5.1 | Full-keyboard chord mode |
| 5.2 | Style presets from `OTSc` |
| 5.3 | Harmony and echo |
| 5.4 | Phrase pads |
| 5.5 | Song text in stage mode |

## 5.1 Full-keyboard chords (`fk-model`, `fk-engine`, `fk-app`)

- **R9** (replaces the Phase 1 placeholder) `FullKeyboard`, with the
  accompaniment on: the split point is ignored. Every key sounds the
  right parts (Right 1 always, Right 2 and 3 when on; Left is silent)
  and feeds chord recognition. A key going down starts a recognition
  window of `arranger.chord_window_ms`; each further key-down
  restarts it. When it ends, the keys that went down in it must make
  three or more pitch classes; then every held key is matched as in
  `Fingered` (R7). Fewer give "no change", so a melody note over a held
  chord never turns it into an added-note chord (C stays C, not Cadd9,
  C6 or Cmaj7): a new chord is struck as a whole. With the accompaniment
  off, the zones behave as in the other modes.
- Sync start (R15) waits for the window: the chord zone counts as
  pressed when the window ends, so the style starts with its chord. A
  press released before the window ends is not reported, nor is its
  release.
- Bass inversion (R10) also applies to `FullKeyboard`: the lowest held
  key is the bass.
- R6 and R11 hold: lifting keys never changes the chord; releasing every
  key is R11 (left hold, sync stop) and cancels a pending window.
- The window is counted in frames on the render: `ChordWindow` in
  `fk-model` (pure, allocation-free) arms on key-down and is advanced
  by each block. The same window serves `SingleFinger` (R8, changed in
  Phase 5 to read like common arrangers: it is the default mode and reads
  a fingered chord of three keys as that chord). *(call: 50 ms default, 0..=500; 0 reads the keys in the
  same block.)*
- The chord mode selector in Settings → Arranger offers the third mode
  ("Full keyboard"), and the window is a setting beside it.

## 5.2 Style presets (`fk-style`, `fk-model`, `fk-engine`, `fk-app`)

- The `OTSc` chunk holds up to four `MTrk` tracks, one preset each.
  Channels 0, 1, 2 and 3 of a track set up Right 1, Right 2, Right 3
  and Left: the channel numbers match the keyboard group (§4.2).
  `fk-style` reads, per channel, the last bank select (CC0, CC32),
  program change, volume (CC7), pan (CC10), reverb send (CC91) and
  chorus send (CC93). System exclusive messages are skipped. A channel
  with a program change is a part that is on; a channel without one is
  off. *(call: the vendor-specific settings carried in system exclusive
  messages, such as octave, are not read.)*
- Parsing is total: a bad or missing chunk gives no presets.
- `Style::presets: Vec<StylePreset>`, at most four.
- The panel shows four "Preset" buttons, enabled for the presets the
  style has.
  Pressing one sets each keyboard part's sound (through the sound map,
  as a registration's GM fallback) and volume, and turns the
  accompaniment on. Which parts are on is left alone (see As built).
- A control action `StylePreset(n)` (0–3) for pedals and controllers.
- No preset is applied when a style loads (anti-goal).

### As built (plan 5.2)

- `fk_style::parse_presets` runs inside `parse_style`; the reference
  collection's corpus run reads presets from about three quarters of its
  styles with no panic.
- The pan, reverb and chorus a preset carries are read but not applied
  yet: the keyboard parts have no per-part pan or sends to set. *(call:
  sound and volume are what players notice; the rest waits for
  per-part mix controls.)*
- Applying a preset replaces a part's CLAP plugin with the preset's
  library sound; a sound that resolves to nothing (no library loaded)
  leaves the part's sound and plugin as they are.
- Which parts are on is left alone. *(call: in about 12,000 presets of
  the reference collection every one sets a program on Right 1, Right 2
  and Left, and three quarters on Right 3 too, so a program change does
  not say a part is on; that lives in system exclusive data, not read.)*
- A track without sounds keeps its preset number (PRESET 2 is always the
  second track).
- Presets are ignored during a style preview; the keyboard sound freeze
  of registrations does not apply to them (a preset is an explicit
  request), and inserts and octaves stay as they are.
- The buttons sit after the ending buttons (PRESET 1–4), enabled for the
  presets the style has.

## 5.3 Harmony and echo (`fk-model`, `fk-engine`, `fk-app`)

- Harmony applies to Right 1's notes, played on Right 1's channel, at
  `harmony.volume` percent of the melody's velocity (default 80).
- It needs a chord; with none, Right 1 plays alone.
- **R35** The types, pure functions of melody key, chord and type
  (chord tones = the chord type's intervals over its root):
  - `Duet`: the nearest chord tone strictly below the melody.
  - `Trio`: the two nearest chord tones below, of different pitch
    classes, neither the melody's.
  - `Block`: every chord tone within the octave below the melody
    (closed voicing, at most three).
  - `Octave`: the melody one octave down.
  - `Echo`: no added notes; each melody note repeats (R36).
- **R36** `Echo` repeats each Right 1 note `harmony.echo_repeats` times
  (default 3, 1..=8), one `harmony.echo_value` apart (an eighth by
  default; quarter, eighth, triplet eighth, sixteenth), each repeat at
  70 % of the previous velocity, while the key is held. It follows the
  style's tempo, running or not.
- **R37** A harmony note is released with the melody key that made it,
  whatever changed in between (no stuck notes, as R3).
- Harmony is a panel switch, its type a setting; both are kept in
  registrations. A control action `Harmony` toggles it.

### As built (plan 5.3)

- The settings live under `arranger.harmony` (`enabled`, `kind`,
  `volume`, `echo_repeats`, `echo_value`) so they reach the render with
  the arranger settings. *(call: one command path instead of a new one.)*
- The default type is Duet.
- Echo needs no chord: it adds no chord notes. *(call.)*
- Each echo repeat strikes the melody's sounding note again (a note-off,
  then a note-on).
- A repeat sounds at the start of the audio pass in which it falls due
  (at most one pass, a few milliseconds, early), as live input does, so
  it never holds back the style's events in that pass.
- A Right 1 key pressed up to two chord windows before a chord is read
  takes that chord's harmony when it is read, so melody and chord
  struck together harmonize at once. *(call: revoicing instead of
  holding the harmony back, which would be heard as a flam.)*
- A harmony note already sounding on Right 1 (another key's melody or
  harmony) is not struck again, and a note two keys share ends with the
  last of them. A note that would fall off the keyboard is left out.
  Harmony volume 0 adds no notes.
- In full-keyboard mode only keys at or above the split point get
  harmony: the keys below make the chord. *(call.)*
- At most one echo repeat sounds per audio pass.
- The HARMONY switch sits in the transport row; registrations keep the
  switch and type and recall them with the `Sounds` group.

## 5.4 Phrase pads (`fk-model`, `fk-engine`, `fk-app`)

- Four pads. Each holds a Standard MIDI File the player assigns
  (`pads.files`, kept in registrations), loaded off the render like a
  song and given to the render through `RenderCommand`.
- **R38** A pad's phrase is written in C major. With a chord, its notes
  are moved by the chord root (up to F#, down from G), and a major
  third or sixth in the phrase is lowered for a minor chord. Drum
  channel notes are never moved. *(call: a simple rule players know
  from pad phrases; a phrase that does not suit it can be set to
  "no transpose".)*
- **R39** Pressing a pad while the style runs starts it at the next
  beat; when stopped, at once at the style's tempo. Pressing it again
  stops it at the end of its bar. A pad plays once, or loops (a pad
  setting) until stopped or the style stops.
- Pads play on the keyboard channel group's spare channels 4–7. Their
  sounds are the phrase's own program changes, through the sound map.
- Control actions `Pad(n)` (0–3) and `PadsStop`.

### As built (plan 5.4)

- A pad plays one channel of its file: the first channel with notes,
  on keyboard channel 5 + n, with that channel's bank and program
  through the sound map (a drum kit when it is channel 10). *(call: one
  channel per pad keeps the four pads inside channels 5–8.)*
- Settings: `pads.files`, `pads.looped` (off) and `pads.fixed` (off:
  the phrase follows the chord; on: "no transpose"). A phrase lasts its
  file's length rounded up to whole bars of its first time signature.
- A melodic pad follows the transport's transpose (R25) like
  everything else: through the chord when it follows one, on its own
  when no chord is held or it plays as written. *(call.)*
- Every pad stop, loop and new phrase lifts the pad channel's sustain
  pedal and resets its controllers, so nothing is left held or bent.
- The style stopping stops every pad at once; so do Panic and
  `PadsStop`. Pressing a waiting pad cancels it. *(call.)*
- A registration keeps the four files and restores them with the
  `Style` group; a slot without a file keeps the pad's file, as a
  registration without a song keeps the song.
- Pad events are written after the style's in each audio pass, so a pad
  note can sound up to one pass (a few milliseconds) late.
- PAD 1–4 and a stop button sit in a row under the sections; the files,
  loop and "follow the chord" are in Settings › Arranger.

## 5.5 Song text in stage mode (`fk-model`, `fk-app`)

- A setlist entry gets a multi-line `text` (lyrics, chords, cues),
  edited in the setlist editor.
- Stage mode shows the active entry's text large, scrollable, beside
  the setlist; a song's lyrics (Phase 3) take its place while a MIDI
  song with lyrics plays.
- Setlist files load leniently: a file without `text` keeps working.

### As built (plan 5.5)

- Each entry of the setlist editor has a text button that opens a
  multi-line field under the list; typed text is sent like a note
  (`Command::SetSetlistText`).
- Stage mode puts the text in a column beside the setlist, at 16 px
  times `ui.lyrics_scale`; with no text the setlist keeps the width.

## Configuration

| Key | Default | Range |
|---|---|---|
| `arranger.chord_window_ms` | 50 | 0..=500 |
| `arranger.harmony.volume` | 80 | 0..=100 |
| `arranger.harmony.echo_repeats` | 3 | 1..=8 |

*(As built: harmony settings live under `arranger.harmony` (plan 5.3);
pad files share `limits.max_smf_bytes` with MIDI songs instead of a
limit of their own (plan 5.4).)*

## Testing

Each rule has its test in `fk-model` (`r9_…`, `r35_…` to `r39_…`). The
engine tests drive the render offline. A preset is checked against a
style written by the test support's style writer with an `OTSc` chunk,
and the opt-in corpus test reports how many styles carry presets.

## What is left to the builder

Widget layout, the order of settings, names of internal types beyond
those given here, and how pads are drawn.
