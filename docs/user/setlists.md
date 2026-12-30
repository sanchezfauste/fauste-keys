# Setlists and stage mode

A setlist puts registrations and MIDI songs in the order you play them
at a gig, each with a note (a key, a capo, a reminder). With a pedal bound to "Next
setlist song", you can play the whole gig without touching the computer.

## The setlist keys

**SETLIST**, at the bottom of the performance wing, has two arrows and
**SETLISTS…**; the display's bottom line shows the setlist in use and
its current song.

- **◀ / ▶** go to the previous or next song. Each one selects the song's
  bank and recalls its registration (see [registrations](registrations.md)),
  so the style, sounds and settings change at once. If the style is
  playing it keeps playing, and the new style takes over at the next bar
  line.
- Songs whose bank is gone, or whose slot is empty or hidden (past the
  slots per bank), are greyed and skipped; choosing one does nothing.
- At the last song, Next stays where it is; at the first, so does
  Previous. The list does not go round.

## Editing setlists

![The Setlists window: the Friday setlist and its five entries, each with a note, and the buttons to move and remove them](../images/guide/setlists.png)

**Setlists…** opens a window:

- choose the setlist in use, or create one with **New setlist**;
- rename it in **Setlist name**;
- each entry shows its bank, slot and registration name (greyed when it
  is not found), or, for a song, *Song:* and its file name; a note field, a
  text button (Aa) that opens a larger field for the song's lyrics,
  chords or cues, and buttons to move it up or down or remove it;
- **Add the current registration** appends the registration you last
  recalled; **Add the current song** appends the loaded MIDI song (going
  to it loads it stopped and in front, keeping the keyboard sounds; a
  song whose file is gone is skipped).

The setlist in use is remembered when the app restarts.

## Stage mode

![Stage mode: the setlist entry's note in large type, the next entry, the chord, tempo and bar, the song's transport and lyrics, and the setlist](../images/guide/stage.png)

**F11**, or **Settings › Interface › Stage mode**, switches to the stage
view (from the settings, it appears when you return to the main
screen). The window goes full screen and shows:

- the current song in large type (its note, else its registration's name
  or its MIDI song's file name),
  and the next one;
- large Start/Stop, Main A–D, Fill and Break buttons (with a
  [MIDI song](songs.md) in front: the song's transport and position,
  and its lyrics large);
- the chord, tempo and bar, and the [chord loop](getting-started.md#the-chord-loop) when there is one;
- the setlist, with the current song marked, and beside it the current
  entry's text, large and scrollable (its size follows **Lyrics size on stage**
  in the interface settings); a MIDI song's own lyrics take its place
  while the song is in front.

Everything else is hidden. **F11** or **Leave stage mode** returns to
the normal screen. Escape stays Panic. Stage mode is a setting, so the
app reopens in it if you quit while in it.

## Keys and controls

| Key | Action |
|---|---|
| . (period) | Next setlist song |
| , (comma) | Previous setlist song |
| F11 | Stage mode on or off |

Next, Previous, songs 1–16 of the setlist and stage mode can also be
bound to a MIDI control, a pedal or another key in **Settings ›
Controls**.

## Where setlists are kept

Each setlist is a file in the `setlists` folder of the app's data folder
(see [Data and backups](data-and-backups.md#where-the-app-keeps-its-files)),
with a few backups. An entry that cannot be read is left out, and the
others load.
