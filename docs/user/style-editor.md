# The style editor

The pencil button in the top bar opens the **style editor**, where you
make a style of your own: record its parts from the keyboard, copy parts
and sections from other styles, set each part's sound, and save it as a
style file. Press the pencil again to go back to the main screen with the
editor still open; **Close editor** ends it and loads again the style you
had before.

While the editor is open it owns the style: styles and previews from the
library wait until you close it, and no MIDI song opens while you
record.

## Starting

- **New style** starts an empty one at 120 BPM in 4/4 with Intro A,
  Main A and Main B, their fills and Ending A. Its rhythm parts play drum
  kits; bass, chords, pad and phrases play General MIDI sounds you can
  change.
- **Edit a copy of …** starts from the style loaded on the main screen.

Saving never changes the file a style was opened from. A new style or a
copy has no file until you choose one with **Save as…**; after that,
**Save** writes to that file. The name shows *(not saved)* while there
are changes to save.

## Sections

The section buttons choose the section you work on. Its **bars** field
sets its length (a shorter section loses what lay past its new end, and a
note held across the end stops there); **Delete** removes it (a style
keeps at least one); **Add section** adds one of the missing sections,
two bars long.

## Recording a part

Each section has eight parts: Rhythm 1 and 2, Bass, Chord 1 and 2, Pad,
Phrase 1 and 2. Choose **Replace** (what you record takes the place of
the part's notes) or **Add** (it joins them), then press **Record** on a
part's row:

1. The style stops, and the section starts to loop on its own, after
   **Count-in bars** of clicks (one by default, 0 to 4).
2. A click marks every beat while it loops. Play the part on the
   keyboard: you hear the part's own sound, and the other parts of the
   section play with you, in the part's source chord.
3. Press **Stop recording**. The notes go into the part, snapped to the
   **Quantise** grid (sixteenths by default; *Off* keeps them as played).
   A note held over the loop's end ends with the section, one played a
   little early for the first beat starts on it, and a key still held
   when you stop ends there.

While recording, the whole keyboard plays the part (no split, no chord
recognition), so drum parts take every key.

**Source chord.** The accompaniment transposes each part from the chord
it was recorded in to the chord you play. A part's source chord is C
major seventh unless you change it with the chord button on its row:
record in the chord you set there.

**Clear** empties a part of the section.

## Copying from another style

**Open a style to copy from…** loads a second style. Choose one of its
sections, then:

- **Copy … from …** on a part's row puts that part (its notes and its
  chord rules) in place of the part of the section you work on;
- **Copy … into this style** copies the whole section, under the same
  name, replacing it if the style has it.

A style with another resolution keeps its timing: its notes are scaled
to the edited style's.

## Sounds

Each part's row has its sound in the style: bank MSB and LSB, program,
volume, pan, and the reverb and chorus sends (0–127). Drum kits are bank
MSB 127 (or another of the drum banks set in `sound.drum_bank_msbs`).

## Where the settings live

The quantise grid and the count-in are `editor.quantise` and
`editor.count_in_bars` in `config.json`.
