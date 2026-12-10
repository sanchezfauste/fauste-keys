# MIDI songs

Fauste Keys plays Standard MIDI Files (`.mid`, `.midi`, `.kar`) through
your own sound libraries, so you can play along with a song: the keyboard
parts (Right 1, Right 2, Left) keep sounding over it as they do over a
style.

## Opening a song

Press **Song…** in the header (or **M**): the [library](library.md)
opens on songs; choose one and press Enter, or use **Open file…** for a
song outside the library folders. The song loads stopped,
at its start: nothing plays until you start it. A file that cannot be read
(not a MIDI file, a format 2 file, larger than `limits.max_smf_bytes`)
shows a message, and the song you had stays.

Each program the song uses is looked up in the [sound map](settings.md),
like a style's; requests the map could not answer exactly show in the
sound substitutions list. Adding or removing a sound library updates the
song's sounds at once.

## The song panel

While the song is **in front** (below), its panel takes the place of the
section buttons:

- **■** stops and goes back to the start; **⏮ / ⏭** go to the previous or
  next bar; **▶ / ⏸** play and pause.
- **Bar 3 / 12** is the position; drag the slider and let go to jump to a
  bar. Jumping while stopped or paused leaves the song paused there.
- **− Tempo 100 % +** scales the song's own tempo (and its tempo changes),
  from 25 % to 400 %.
- One cell per channel that plays notes, with the sound it plays: **M**
  mutes the channel, **S** solos it (with any solo on, only the soloed
  channels sound). These reset when another song loads.
- **Back to the style** puts the style in front again.

The app's transpose (the arrows in the header, ← and → by default) moves
the song too, except its drum channels, so you stay in the song's key.

At the end the song stops and goes back to its start.

## The song and the style

The song and the style never play together:

- starting the song stops the style at once, without an ending;
- starting the style pauses the song, which keeps its position.

The last of the two you loaded or started is **in front**: **Start/Stop**
(Space and the sostenuto pedal by default) plays and pauses the song when
it is in front, and **Tempo up/down** change its tempo ratio. A section
action (a variation, a fill, an intro, an ending) puts the style back in
front, unless the song is playing: a stray press of the variation pedal
during a song does not take Start/Stop away from it.

While a song plays, the keys never start the style (sync start waits), so
you can add notes in the chord zone.

## Songs in registrations and setlists

- A [registration](registrations.md) stored while the song is in front
  keeps the song, its tempo ratio, mutes and solos. Recalling it loads
  the song stopped and in front, with the registration's sounds: one
  press sets up a song to play along with. If that song is already
  loaded it keeps playing, with the stored ratio, mutes and solos. A
  registration stored with the style in front keeps no song, and puts
  the style back in front (unless a song is playing).
- A [setlist](setlists.md) entry can be a song: **Add the current song**
  in the setlist editor. Going to it loads the song stopped and in front,
  and leaves the keyboard sounds as they are; to change sounds too, use a
  registration that holds the song instead. A song entry whose file is
  gone is skipped.

## Keys and controls

Every song step is an action that a key, a pedal or a controller can be
bound to (**Settings › Controls**): *Song play / pause*, *Song stop*
(**Home**), *Song: previous bar* (**[**), *Song: next bar* (**]**),
*Song tempo up* and *down*, and *Open the songs* (**M**). Space, the
tempo keys and the start/stop pedal also act on the song while it is in
front.

## Lyrics

When the song carries lyrics, they show under the song panel: the line
being sung, its syllables lighting up as they are reached, and the next
line under it, dimmed. Before the first line, it waits dimmed. A gap
before a line marks a new verse.

- Lyrics are read from the file's lyric events, or, when it has none,
  from its busiest text track (a track with only a few words, such as an
  instrument name, is not taken as lyrics).
- Accented text reads right whether the file was saved as UTF-8 or in
  the older Western European encoding.
- Lines the file gives before the music starts (who sequenced it, a
  notice) are not shown as lyrics: hover over the song's name to read
  them, with the artist. When the file gives a title, the panel shows it
  instead of the file name.
- Only you see the lyrics: there is no second window for an audience.

## Stage mode

With the song in front, the stage view shows its transport and position
in large buttons instead of the section buttons, and the lyrics large
across the screen. **Settings › Interface › Lyrics size on stage** sets
how large (1 to 4 times the main screen's size, 2 by default).
