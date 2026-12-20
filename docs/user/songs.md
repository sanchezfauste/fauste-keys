# MIDI songs

Fauste Keys plays Standard MIDI Files (`.mid`, `.midi`, `.kar`) through
your own sound libraries, so you can play along with a song: the keyboard
parts (Right 1, Right 2, Left) keep sounding over it as they do over a
style.

## Opening a song

Press **Song…** at the top left (or **M**): the [library](library.md)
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

![A MIDI song in front: the song's keys in the style wing with its transport, bar, tempo, Score and Back to the style, the lyrics on the display, and a fader per channel in the fader bank with its mute and solo keys and a Reset](../images/guide/song.png)

While the song is **in front** (below), its keys take the place of the
section keys in the style wing, its channels take the place of the style
parts in the fader bank, and the display shows its name, bar, beat,
tempo and lyrics:

- **■** stops and goes back to the start; **⏮ / ⏭** go to the previous or
  next bar; **▶ / ⏸** play and pause.
- **Bar 3 / 12** is the position; drag the slider and let go to jump to a
  bar. Jumping while stopped or paused leaves the song paused there.
- **− Tempo 100 % +** scales the song's own tempo (and its tempo changes),
  from 25 % to 400 %.
- One fader per channel that plays notes, its number and the sound it
  plays in the small display under it (the faders narrow when more than
  eight channels play; when the window is too narrow for them all, **◀**
  and **▶** over them show the others): **M** mutes the channel, **S** solos it (with
  any solo on, only the soloed channels sound). These reset when
  another song loads.
- Each channel's **fader** shows its volume as the song sets it.
  Move it and your volume replaces the song's on that channel; each song
  remembers its faders, even after a restart. Double-click a fader to
  give the channel back to the song; **Reset**, over the channels, gives
  every channel back.
- **Back to the style** puts the style in front again.

The app's transpose (**TRANSPOSE** `−`/`+` in the transport block, ← and → by default) moves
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
  keeps the song, its tempo ratio, mutes, solos and channel faders. Recalling it loads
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
(**Home**), *Song: previous bar* (**J**), *Song: next bar* (**K**),
*Song tempo up* and *down*, and *Open the songs* (**M**). Space, the
tempo keys and the start/stop pedal also act on the song while it is in
front.

## Lyrics

When the song carries lyrics, they show on the display: the line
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
  them, with the artist. When the file gives a title, the display shows it
  instead of the file name.
- Only you see the lyrics: there is no second window for an audience.

## The score

![The score of the song's melody channel, the bar playing highlighted, over the on-screen keyboard](../images/guide/score.png)

**Score** in the song's keys shows one channel of the song as standard
notation, between the fader bank and the on-screen keyboard; it stays shown until you
switch it off, at the next start too.

- It opens on the melody: the channel the lyrics are sung to, or, in a
  song without lyrics, the highest-pitched channel among those that play
  in at least a quarter of the bars (never the drums). **Score channel** picks another of
  the channels that play.
- A channel that never goes under the A below middle C is written on a
  treble staff, one that never goes over the E above middle C on a bass
  staff, any other on both, split at middle C. Clefs, key and time signatures come
  from the song; a song that gives no key is written in the key its
  notes fit best.
- Notes are rounded to the nearest sixteenth or eighth-note triplet (the
  shortest note is a setting: see [Settings](settings.md#interface)).
  Each staff is one voice: notes that start together are a chord, and a
  note still sounding when the next one starts is cut there. Notes held
  over a beat or a bar line are tied.
- While the song plays, the bar it is in is lit and the score follows
  it, turning to the next line halfway through a line's last bar.
  Stopped or paused, you can scroll freely, and a click on a bar moves
  the song there.
- A song timed in frames rather than beats (rare) has no score, and the
  view says so. A score stops after 5000 bars (`score.max_bars` in the
  configuration file), and the view says so.

## The live staff

**Live staff**, next to **Computer keyboard** in the status bar, shows
what you play as notation on a grand staff split at middle C, with the
chord being recognised above it. Held notes grow as they sound; the last
four bars (a setting, 1 to 16) scroll past in time with the style or the
song while either plays, and at one bar every two seconds otherwise. It
is written in C, and stays shown at the next start until you switch it
off.

## Stage mode

With the song in front, the stage view shows its transport and position
in large buttons instead of the section buttons, and the lyrics large
across the screen. **Settings › Interface › Lyrics size on stage** sets
how large (1 to 4 times the main screen's size, 2 by default).
