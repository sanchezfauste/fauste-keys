# Chord loop and section restart: design

Approved by the maintainer on 2026-12-30.

## Intent

The left hand gives the accompaniment its chords, so it is never free. The
player records a chord progression once and the style goes on following it
alone: both hands can play the melody, or one can rest. The loop is kept
in the registration, so the chords of each tune of a setlist are ready
before the concert. A second key takes the section back to its first beat
at once, to meet a singer who came in early or late.

The reference player has pedals and no panel buttons: everything here works
from a pedal.

## Decided by the maintainer

- Loops can be saved, inside each registration.
- Out of scope for the product: playing audio files, two players with a
  crossfade, and styles with recorded audio tracks (main spec, Non-goals).
- This is the first of four pieces: then EQ and effects on every part,
  master tuning, and scales and temperaments, each with its own design.

## Rules

**R75 Recording.** *Record chords* while the style plays starts at the next
bar line; while stopped, or during an intro, it waits for the first bar of
a main. The loop starts with the chord that is sounding. Pressing *Record
chords* or *Chord loop* again ends the recording at the next bar line and
the loop plays from there. A loop is whole bars, at least one.
Recording also ends, and the loop plays, at `chord_loop.max_bars`. If the
style stops or an ending starts, the whole bars recorded so far are kept
and the loop stays off; with none, the previous loop stays. A press while
the recording waits cancels it. Over a playing loop, *Record chords* turns
the loop off at once, so the first chord can be struck ahead of the bar
line.

**R76 Positions.** A chord is kept as bar, position in the bar and the
chord as played, before transpose, so transposing moves the loop. The
position is where the chord's first key was struck. Positions
snap to `chord_loop.quantise`; one struck just ahead of a bar line belongs
to the next bar, and one struck just ahead of the closing bar line is the
loop coming round and is not kept. With a style in another meter the bars
stay: a chord past the end of a shorter bar is not played, and in a longer
bar the last chord holds.

**R77 Playing.** *Chord loop* turns the loop on at the next bar line, from
its first bar, and off at once: the last chord holds until the left hand
plays another. While stopped it arms: the intro plays on the loop's first
chord and the loop starts with the first main. The loop goes on through
variations, fills and the break. An ending plays on the loop's first chord.
When the style stops, the loop goes back to its start and stays armed; it
never starts the style.

**R78 The left hand is free.** While the loop plays the keys do not change
the chord, sync stop does not stop the style, and the keyboard is divided
as with the accompaniment off: the Left part sounds below the split point
when it is on, else the right-hand parts sound on the whole keyboard.

**R79 Section restart.** *Restart section* while running takes the playing
section to bar 1, beat 1 at once, releasing its notes. The loop, or the
recording, goes to the nearest bar line. What was waiting for the bar line
still waits. While stopped it does nothing.

**R80 Registrations.** A registration may hold a loop. Recalling one brings
it ready: off if the loop was off; if it was on, the new one takes over at
the next bar line. A recalled loop ends a recording under
way or waiting, which is not kept: it was the other tune's. A registration
without a loop leaves the loop alone. The
*Style* freeze group covers it. The Store window has a *Chord loop (N
bars)* tick, on when the loop is on, was recorded since the last recall or
is the one the slot already holds,
so one tune's chords do not slip into another's registration; storing from
a control follows the same default.

The remembered panel (R74) keeps the loop, always off at start.

## Screen

```
 CHORD                          transport block
 Am7                            [REC CHORDS] [CHORD LOOP] [⏮ SECTION]
 LOOP 3/8  → F
```

- *Rec chords* and *Chord loop* have a light: blinking while waiting for the
  bar line, lit while active. *Chord loop* is greyed out with no loop.
  *Section* only acts, so it has none.
- The display has a fixed line under the chord: the loop's bar and length
  and the next chord, or the bars recorded so far. Stage mode shows it too.
- Control actions `ChordRecord`, `ChordLoop` and `RestartSection`, for a
  pedal, a MIDI control or a computer key.

## Configuration

| Field | Default | Range |
|---|---|---|
| `chord_loop.max_bars` | 64 | 1..=256 |
| `chord_loop.quantise` | `Eighth` | `Off`, `Quarter`, `Eighth`, `Sixteenth` |

## Limits

- The chords change in the render, on the sample of the beat. Its storage
  is allocated beforehand from `max_bars`; loops come in and go out as the
  other assets do (rule 5).
- The loop belongs to the style: it does nothing with a MIDI song playing,
  a style preview or the style editor, and its two keys are greyed out. With the accompaniment off it keeps
  its place and nothing follows it.
- A loop read from a file is untrusted: chords out of range are dropped, and
  an empty loop is no loop. Older registrations have none.

## Approaches

- **In the registration (picked).** Nothing new to manage, and setlists
  already recall registrations. The same progression in two registrations
  is stored twice.
- A library of named loops linked from registrations: reused and corrected
  in one place, for one more screen, names to give and links that break.
- A written chord grid in the setlist: prepared without playing, but needs
  an editor and is no help when improvising. It can come later, on the same
  loops.

## Non-goals

Editing a loop's chords, several loops at once, importing chord charts,
recording the melody.

## Left to the builder

Types and names in code, how loops travel to and from the render, key sizes
and exact places in the transport block, default keys if any is free.
