# Registrations

A registration keeps the whole panel set-up in one slot so one press
brings it back: the style and its tempo, Main variation, part mutes and part faders,
sync start and stop, accompaniment on or off, transpose, each keyboard
part's sound (or plugin, with its settings, or drawbar organ, with its drawbars), volume, octave, on/off, insert effect (FX) and arpeggiator, the split point, left-hand
chords, the chord mode, and the reverb, chorus and EQ; and, when stored
with a MIDI song in front, the song with its tempo ratio, mutes,
solos and channel faders (see [MIDI songs](songs.md#songs-in-registrations-and-setlists)).

## The registration bar

The bar under the section buttons shows the selected **bank** with its
arrows, a **+** button that adds a bank, one button per slot (its number
and name; an empty slot is greyed out), **Store** and **Freeze**.

- **Recall**: press a slot. Everything it keeps is set at once. While the
  style plays, a different style takes over at the next bar line and the
  style keeps playing; recalling never starts or stops it. If a slot's
  style file is gone, the current style stays and the rest is set.
- **Store**: press **Store** (it lights up: store mode), then a slot (or its number
  key). A window asks
  for a name, filled in with the style's name; **Store** keeps the
  current set-up in that slot, replacing what it held. **Cancel** leaves
  store mode.
- **Banks**: the arrows go to the previous or next bank (round from the
  last to the first); **+** adds an empty bank named *Bank N*.

The number of slots per bank is set in **Settings › Arranger** (1–16,
default 8).

## Freeze

**Freeze** lists the parts of a registration that recall can leave
alone: *Style, tempo and variation* (with the part mutes and the MIDI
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
folder (see [getting started](getting-started.md#where-the-app-keeps-its-files)),
named after the bank, with a few backups; only a bank that changed is
written. A copied bank file whose bank has the same name as another
shows up as *Name (2)*. A slot that cannot be read
(a file edited by hand) is left empty and the others load.
