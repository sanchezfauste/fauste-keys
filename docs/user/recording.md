# Recording

The **REC** button at the top right records what you play. Press it again to
stop. While it records, it is lit and shows the time elapsed.

Each recording makes two files with the same name, the date and time it
began (`2026-12-11 21-04-37.wav` and `.mid`):

- **The WAV** is the sound exactly as you hear it: everything you play,
  the style, the song, and the effects. It is 32-bit float stereo at the
  audio device's sample rate, so any audio editor opens it.
- **The MIDI file** holds every note, pedal, controller and sound change
  the app played, in three tracks: your playing (keyboard parts and pads),
  the accompaniment, and the MIDI song. Each track names its own MIDI
  port, so channels that the groups share stay apart. Its timing is exact
  at the tempo set when the recording began. The sound each channel had
  at the start is written at its beginning for the accompaniment, the
  song and the pads (the keyboard parts play sounds you chose from your
  libraries, which have no program number to write), and a note still
  held when you stop is ended there.

Recordings go to a **Recordings** folder in the app's data folder (see
[where the app keeps its files](data-and-backups.md#where-the-app-keeps-its-files)). To record somewhere
else, set `recording.folder` in `config.json`.

Recording never starts on its own: after a start or a restart it is off.
Quitting while recording finishes both files. If a file cannot be made or
written (a folder that cannot be created, a full disk), the recording
stops, a message says why, and what was recorded so far is kept.

If the disk cannot keep up, a pass of audio is left out rather than
letting the sound stutter. The status bar then says that audio was lost.
`recording.queue_ms` sets how much audio may wait for the disk (default
2 seconds).

**Record on/off** can be bound to a MIDI control or a computer key in
**Settings › Controls**.
