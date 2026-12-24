# MIDI songs

Playing Standard MIDI Files, with their lyrics and score.

## Song sequencer

`fk_midi::Song::from_smf` merges every track's channel events into one
array sorted by tick (track order breaks ties; at one tick a note-off
that ends a note from an earlier tick comes first, and a note started
and ended at one tick keeps its order), with the tempo map (500 000 µs per quarter when the file
names none), the meter map (a time signature off a bar line starts at
the next one; 4/4 when none), the length (the last event of any track)
and per channel whether it plays notes and its bank and program at its
first note, and the key map (`keys`: key signatures within −7..=7, in
tick order). SMPTE files count a fixed number of ticks per second. SysEx
and other meta events are left out. A `Chase` records per channel the last
value of controllers 0–119, the registered parameters 0–2 (bend range,
fine and coarse tuning), the program, pitch bend and pressure; the song
keeps one every `CHASE_STRIDE` (1024) events.

`SongSequencer` (in the render, beside the style sequencer) plays the
song on the `SONG` group:

- **Load** (`RenderCommand::LoadSong { song, sounds }`): the song and the
  table of sounds the conductor resolved replace the old ones, which
  leave through the garbage queue; every song channel is reset (CC121,
  CC123) and given the sound of its first note; ratio 100, no mute or
  solo, stopped at the start (rule 10). `SetSongSounds` replaces the
  table (sources or sound map changed) and installs each channel's
  sound again.
- **Timing.** Ticks per frame are `tpq · 10⁶ / µs_per_quarter /
  sample_rate · ratio / 100`, recomputed at each tempo change inside a
  pass; an event sounds at the first frame whose position reaches it.
- **Notes.** A sounding table per channel (`tuning.sounding_notes_per_part`
  notes, the oldest released when full) records the key the song wrote
  and the key that plays (transposed by the transport's transpose,
  except on drum sounds), so note-offs, pause, stop, seek, mute and solo
  end the right keys.
- **Program changes** install the table's sound for (percussion channel,
  bank, program) at their tick; they are not forwarded to the synth and
  the conductor ignores the song group's program-change events. When the
  garbage queue has no room the swap waits (the channel's bit in
  `pending`) and is retried at the start of the next pass, so no
  instrument is ever dropped on the audio thread.
- **Transport** (`RenderCommand::Song(SongRequest)`): `PlayPause` replays
  the chase state and plays from the position, or pauses (notes released,
  CC64/66/67 lifted on every channel); `Stop` releases, resets the
  channels and goes back to the start; `Seek(bar)`, `BarBack` and
  `BarForward` release, reset every channel to the song's start (CC121,
  the sound of its first note), rebuild the chase state from the
  checkpoint before the target (at most 1024 events), and play on if playing, else
  leave the song paused there; `SetTempoRatio` (25–400), `SetMute`,
  `SetSolo` (releasing what no longer sounds and lifting its pedals). At its end the song stops
  at its start.
- **With the style (R34).** A song starting while the style runs sends
  the transport `Request::StopNow` (stop at once, no ending); a transport
  request that starts the style pauses the song; while the song plays,
  input keys do not reach the transport, so sync start cannot start the
  style. Panic stops the song at its start.

## Lyrics

`fk_midi::Lyrics::from_smf` reads a file's lyrics, off the audio thread
(the loader builds them with the song; the snapshot's `SongInfo` carries
them in an `Arc` with the title):

- **Source:** one track: the one whose lyric events (meta `05`) hold the
  most sung (non-blank, non-`@`) events, unless a track's text events
  (meta `01`) hold more, with at least 8 (`MIN_TEXT_EVENTS`: fewer are an
  instrument name, a code or untimed text). One track only, so lyrics
  copied to a second track do not show twice.
- **Decoding** (`decode_text`): UTF-8 when valid, else Windows-1252 (its
  five undefined bytes dropped); control characters other than `\r` and
  `\n` dropped.
- **Lines:** `\r`, `\n` and `\r\n` end a line (two in a row: the next is
  a paragraph), a leading `/` starts a line and a leading `\` a
  paragraph; `_` is a space; empty syllables and blank lines are dropped.
  A line that never breaks is split at a word boundary past 48
  characters (anywhere past 96); at most 20 000 syllables are kept.
- **Headers and credits:** `@` events are never sung; the first two `@T`
  headers, from any text or lyric event, are the title and the artist.
  Lines sung entirely before the first note-on are credits.
- **Display:** `line_at(tick)` (the last line whose first syllable is
  reached) and `LyricLine::reached(tick)` drive the UI from the render's
  published song tick.
- **Melody:** `Lyrics::melody` is the channel the lyrics' own track plays
  most note-ons on; the score opens on it.

## Score

Notation is a pure function, `fk_model::score::engrave`, from timed
notes (ticks), meters, keys and a quantum to `Score { staves, bars }`:
each `Bar` holds its symbols per staff (`Symbol { at, value, heads, tie,
beam }`, a rest without heads). Time is counted in units, 24 to the
quarter, so every written value is whole; staff positions are diatonic
steps above the bottom line.

- **Quantising:** per quarter-long window of a bar, the notes' starts
  and ends there are snapped to the straight grid or the triplet grid of
  the quantum, whichever moves them less (ties go to the straight grid).
- **Staves:** treble when no note is under A3 (key 57), bass when none
  is over E4 (key 64), else grand, split at middle C; the live staff
  forces grand.
- **Voice:** one per staff: notes starting together form a chord, and a
  chord ends where the next starts.
- **Values:** each note or rest between two points is split greedily
  into written values: a value starts on a multiple of itself (a dotted
  one, of twice its undotted value); one shorter than the beat stays in
  its beat; a longer one starts and ends on beats. Pieces of one note are
  tied, and a note crossing the bar line is tied into the next bar. An
  empty bar is one whole-bar rest.
- **Spelling:** in the bar's key, a pitch outside it is written as a
  sharp in sharp keys and C, a flat in flat keys; an accidental is
  written when the bar's state for that line and octave differs, and
  holds to the bar's end. A key is estimated from the notes when the song
  has none (the key whose scale covers the most sounding time).
- **Beams:** runs of two or more flagged notes within one beat (three
  eighths in compound meters).

`fk_engine::score::SongScore::from_song` gathers each channel's notes
(note-on to note-off, a repeated key ending the note before it, notes
left sounding ending with the song), the meters, the keys and the melody
channel (`melody_channel`: the lyrics' channel, else the highest average
pitch among non-drum channels with notes in a quarter of the bars) on
the loader thread; `SongInfo::score` carries it, `None` in SMPTE time.
The UI (`ui/score.rs`) engraves the chosen channel once per channel and
quantum, packs bars into lines for the width, and draws with shapes and
the bundled Noto Music font (SIL OFL), whose staff space is a quarter of
its em. The live staff keeps its own list of held keys from the
telemetry and engraves the last `score.live_bars` bars each frame.
