# Registrations

A registration keeps the whole panel set-up in one slot so one press
brings it back: the style and its tempo, Main variation, part mutes and part faders,
sync start and stop, accompaniment on or off, transpose, each keyboard
part's sound (or plugin, with its settings, or drawbar organ, with its drawbars), volume, octave, on/off, insert effect (FX) and arpeggiator, the split point, left-hand
chords, the chord mode, the reverb, chorus and EQ, when ticked the [chord loop](#the-chord-loop); and, when stored
with a MIDI song in front, the song with its tempo ratio, mutes,
solos and channel faders (see [MIDI songs](songs.md#songs-in-registrations-and-setlists)).

## The registrations

**REGISTRATIONS**, in the performance wing at the right of the display,
shows the selected **bank**'s name, one key per slot in two rows (its
number over its name; an empty slot is greyed out, and the slot last
recalled is lit), the bank arrows, a **+** key that adds a bank,
**STORE** and **FREEZE**. The display's top line shows the registration
last recalled, and its bottom line the bank.

- **Recall**: press a slot. Everything it keeps is set at once. While the
  style plays, a different style takes over at the next bar line and the
  style keeps playing; recalling never starts or stops it. If a slot's
  style file is gone, the current style stays and the rest is set.
- **Store**: press **STORE** (it lights up: store mode), then a slot (or its number
  key). A window asks
  for a name, filled in with the style's name; **Store** keeps the
  current set-up in that slot, replacing what it held. **Cancel** leaves
  store mode.
- **Banks**: the arrows go to the previous or next bank (round from the
  last to the first); **+** adds an empty bank named *Bank N*.

The number of slots per bank is set in **Settings › Arranger** (1–16,
default 8).

## The chord loop

When there is a [chord loop](getting-started.md#the-chord-loop), the Store
window has a **Chord loop** tick with its length. It is on when the loop is
on, when you recorded it since you last recalled a registration, or when the
slot already holds that same loop, so that
one tune's chords do not end up in another's. A slot stored from a MIDI
control follows the same rule.

Recalling a registration with a loop brings the loop ready: off if the loop
was off; if one was playing, the new one takes over at the next bar. A
registration without a loop leaves yours alone. Recalling a loop while you
record another ends the recording without keeping it.

## Freeze

**FREEZE** (lit while anything is frozen) lists the parts of a registration that recall can leave
alone: *Style, tempo, variation and chord loop* (with the part mutes and the MIDI
song), *Keyboard
sounds* (with their insert effects and plugins), *Split and chord mode*, *Transpose* and *Effects*. A ticked group
stays as it is when you recall a slot; storing still keeps everything.
Sync start and stop and accompaniment on/off are always recalled.

## Keys and controls

| Key | Action |
|---|---|
| 1–8 | Recall slot 1–8 (in store mode, store into it, asking a name) |
| Page Up / Page Down | Previous / next bank |
| S | Store mode |

Every slot up to 16, the bank arrows and store mode can also be bound to a
MIDI control or pedal in **Settings › Controls**. A slot pressed from a MIDI
control in store mode stores at once, named after the style.

## Where banks are kept

Each bank is a file in the `registrations` folder of the app's data
folder (see [Data and backups](data-and-backups.md#where-the-app-keeps-its-files)),
named after the bank, with a few backups; only a bank that changed is
written. A copied bank file whose bank has the same name as another
shows up as *Name (2)*. A slot that cannot be read
(a file edited by hand) is left empty and the others load.
