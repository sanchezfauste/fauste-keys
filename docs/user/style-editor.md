# The style editor

The pencil key at the top of the performance wing opens the **style editor**, where you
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

## The screen

The sections are at the top. Below them, the left side has the recording options, the
chosen section's **parts**, the style to copy from and the chosen part's
**sound**; the right side has the chosen part's **notes** and its
transposition rules, and takes the rest of the window. In a narrow window
they are one under the other.

## Sections

The section buttons choose the section you work on. Its **bars** field
sets its length (a shorter section loses what lay past its new end, and a
note held across the end stops there); **Delete** removes it (a style
keeps at least one); **Add section** adds one of the missing sections,
two bars long.

## Recording a part

Each section has eight parts: Rhythm 1 and 2, Bass, Chord 1 and 2, Pad,
Phrase 1 and 2. Choose **Replace** (what you record takes the place of
the part's notes) or **Add** (it joins them), then press the red
**Record** button on a part's row:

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
recognition), so drum parts take every key. The part's notes stay in view
but cannot be edited until you stop.

**Source chord.** The accompaniment transposes each part from the chord
it was recorded in to the chord you play. A part's source chord is C
major seventh unless you change it with the chord button on its row:
record in the chord you set there.

**Clear** empties a part of the section.

## Editing notes

![The style editor: the sections of My Ballad, the parts of Main A with their note counts, record and clear buttons, and the note grid of the drum part](../images/guide/style-editor.png)

Choose a part by its name in the parts list: its notes in the chosen
section show on a **grid** beside the list, keys from bottom to top and
time from left to right (on Rhythm 1 and 2 each row is a drum, named
as in General MIDI).

- Click an empty place to add a note one **Quantise** step long (a
  sixteenth when quantise is off).
- Click a note to select it; Shift-click adds notes to the selection or
  takes them out of it.
- Drag a note to move the selection in time (in grid steps) and pitch;
  drag the last points of a note to make the selection longer or
  shorter. Notes stay inside the section.
- **Delete** (or Backspace) removes the selection; **Velocity of the
  selected notes**, above the grid, sets how hard they play.
- At zoom 1 the whole section fits the grid's width (a very long one
  scrolls). **Zoom** widens the grid; **Lower keys** and **Higher keys** move it an
  octave.

**Play Main A** (or the chosen section) plays the section on its own, in
a loop, while you play chords with the left hand as usual. Every change
you make is heard at once, from where the loop has reached. **Stop
playing** ends it.

## Transposition rules

**Transposition rules of …** below the grid opens the chosen part's
rules: how its notes follow the chords you play. The part's notes are
split in three ranges by **Middle range from** and **to**; for each:

- **root rule**: *Root transposition* moves every note by the distance
  from the source chord's root to the played one, keeping the voicing;
  *Root fixed* keeps each note as close as it can to where it was
  written; *Guitar* turns the notes into a guitar's chord shapes.
- **note table**: *Bypass* (not transposed: drums, effects), *Melody*
  (scale steps follow the chord's scale), *Chord* (chord tones become
  the played chord's tones), and the minor tables (melodic, harmonic,
  natural, Dorian; each also with the fifth following the chord). Under
  the guitar rule the tables are all-purpose, stroke and arpeggio.
- **bass note**: the source root plays the chord's bass note when you
  play a chord over a bass (C/E).
- **high key**: with root transposition, roots above it move down
  instead of up.
- **lowest note** and **highest note**: notes outside are folded in by
  octaves.
- **on a chord change**: what a note still sounding does — stop, slide
  to its new pitch (or to the new root), or play again there. *Note
  generator* comes from styles made elsewhere and plays again here.

The section plays with the new rules at once.

## Undo and redo

**Undo** and **Redo** (Ctrl+Z, and Ctrl+Shift+Z or Ctrl+Y; Cmd on
macOS) go back and
forward through every change since the editor opened: notes, rules,
sounds, sections, copies and whole recordings. Up to 200 changes are
kept (`editor.undo_steps`); a new change after undoing drops what could
be redone.

## Copying from another style

**Open a style to copy from…** loads a second style. Choose one of its
sections, then:

- **Copy** on a part's row puts that part (its notes and its
  chord rules) in place of the part of the section you work on;
- **Copy … into this style** copies the whole section, under the same
  name, replacing it if the style has it.

A style with another resolution keeps its timing: its notes are scaled
to the edited style's.

## Sounds

The panel under the parts has the chosen part's sound in the style:
program, bank MSB and LSB, volume, pan, and the reverb and chorus sends (0–127). Drum kits are bank
MSB 127 (or another of the drum banks set in `sound.drum_bank_msbs`).

## Where the settings live

The quantise grid, the count-in and the changes kept for undo are
`editor.quantise`, `editor.count_in_bars` and `editor.undo_steps` in
`config.json`.
