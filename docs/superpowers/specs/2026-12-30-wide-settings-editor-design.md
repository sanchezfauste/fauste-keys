# Settings and style editor that fill the window: design

Approved by the maintainer on 2026-12-30.

## Intent

The main screen fills a large window; the settings and the style editor
still draw one column on the left and leave the rest empty. In Controls the
player scrolls a long list beside an empty half, and in the editor the note
grid, where the work happens, is at the bottom and cut. Both screens must
use the room they have.

## Design

**Settings**

- Every tab is made of titled cards, in as many columns as fit: up to
  three, each at least 420 points wide, and one in a narrow window. Cards
  go to the columns in turn, so a card never changes column while the
  window keeps its size.
- A setting's caption is on the left of its card, aligned to the left, and
  wraps when it is long; it never runs over its control.
- The bindings in Controls run down the same kind of columns, each at least
  500 points wide, in the same order as before.

**Style editor**

- From 1000 points of width the screen has two sides under its header
  and sections. Left: the recording options, the parts of the section, the chosen
  part's sound and what is copied from another style. Right: the chosen
  part's notes and its transposition rules. Each side scrolls on its own.
  A narrower window stacks them, as before.
- The note grid takes the height left on its side, showing more keys, and
  never fewer than 25. At zoom 1 the whole section fills the width, unless
  that would leave a quarter note under 24 points: then it scrolls.
- The seven numbers of a part's sound become a panel for the chosen part,
  each with its name. The other parts' numbers show when they are chosen.
- While a part is recorded the grid stays in view and cannot be edited.

## Approaches

- **Cards and two sides (picked).** Related settings stay together and the
  grid gets the room.
- Stretching the rows: each name ends up far from its control.
- Centring the column: the emptiness is only shared out.

## Constraints and non-goals

No function, setting or command changes; accessible names stay. No sizes
the player has to set, no dragging of the split between the sides.
