# Part mixer — Design

Date: 2026-12-16. Extends the main design spec §3.6, §4.2, §4.6, §5.3 and
§6.2, and the Phase 3 song player design (the channel strip).

## Intent

Every part that has an on/off (or mute) button also gets a volume fader,
as on an arranger keyboard's mixer: the eight style parts (Rh1 … Ph2) and
the sixteen song channels; the three keyboard parts already have one. The
fader **shows the part's volume as the file sets it**, and moving it
takes over that part's volume. A style that brings its bass too loud is
corrected once, and the correction is remembered for that file: loading
the style again another day brings the same balance back. A reset button
returns to the file's own volumes. Every fader can be driven from a MIDI
controller, and it looks and moves like a mixing desk's fader.

## Goals

- A fader per style part and per song channel, next to its mute button.
- The fader reflects the file: it shows the channel volume (CC7) the style
  or song has set for that part, and follows it when the file changes it
  (a section's set-up, a song's volume change).
- Moving a fader makes it the part's volume (an **override**): the
  file's later volume messages for that channel are replaced by the
  user's value, until a reset.
- Each style file and each song file remembers its overrides, across
  restarts. Other files are not affected.
- A **Reset** button per band (keyboard parts, style parts, song channels)
  drops the band's overrides; the faders go back to the file's values.
  For the keyboard parts it puts Right 1, Right 2 and Left back to the
  default volume.
- A registration stores the style's and the song's overrides with the
  rest of the panel; recalling it applies them.
- Every fader can be bound to a MIDI controller (learn, like the
  drawbars) and set from its value.
- A mixing-desk fader: a recessed slot, a scale, a ridged cap.

## Non-goals

- Computer keys for the faders (a continuous target has no key).
- Pan, reverb or chorus per part in this band (the style editor already
  edits those in the file).
- Changing the style file. The style editor's per-part volume stays the
  way to change the file itself.
- Motorised-fader feedback to a controller (MIDI output of the fader
  positions).

## Anti-goals

- A fader that fights the user: once moved, the file never moves it back.
- A fader at zero replacing mute: mute keeps its own button and state; a
  muted part with its fader moved stays muted.
- Any of this on the audio callback allocating or locking.

## Approaches considered

1. **Per file memory (chosen by the maintainer).** Each style and song
   remembers its overrides; registrations store them too. Fits the
   purpose: correcting the balance of one file without touching others.
2. One global mix kept across style changes and restarts. A correction
   for one style leaks into every other style.
3. Only in registrations, as the keyboard part volumes are today. Anything
   not stored in a registration is lost on the next style change.

A first draft made the fader a trim on top of the file's volume, with 100
as neutral. The maintainer rejected it: the fader must show the file's
own value, as an arranger's mixer does.

## Behaviour

- **Value.** 0–127, the channel volume (CC7) itself.
- **Following the file.** A channel without an override: its fader shows
  the last CC7 the file sent on it (the style's set-up bar on load; a
  section's set-up or a song's volume change while playing). Before any
  CC7, the General MIDI default, 100.
- **Override.** Moving a fader sends the value as the channel's CC7 at
  once and marks the channel overridden. While overridden, every CC7 the
  style or song sends on that channel is replaced by the override value
  (the rule is a pure `fk-model` function, tested like the arranger
  rules). CC11 (expression) still passes, so swells written with
  expression keep working.
- **Loading a file.** When a style (or song) loads, its remembered
  overrides are applied; a file with none follows its own volumes. A
  style previewed from the library uses its own memory too; ending the
  preview restores the previous style's overrides.
- **The style editor.** While it is open the style plays its own
  volumes: the overrides are cleared and nothing is remembered for the
  edited style; closing the editor reloads the style it came from with
  its remembered mix.
- **Memory writes.** Once per gesture: the memory is written when the
  faders have rested for `tuning.mix_save_delay_ms` (default 1000,
  100..=10 000), whether the mouse, a key or a MIDI controller moved
  them, and on quit when one is still moving. Nothing is written before
  the memory read at start has arrived, so a session that could not
  read it never replaces the file. Lowering `mixer.remembered_files`
  drops the least recent files at once.
- **Reset.** Style band: all eight overrides dropped, the file's entry
  removed from the memory, and each channel sent the file's last volume
  again. Song band: the same for the sixteen channels. Keyboard band:
  Right 1, Right 2 and Left volumes to the default (`DEFAULT_PART_VOLUME`).
  The button is enabled only when its band has something to reset.
- **Registrations.** `Registration` gains
  `style_volumes: Option<[Option<u8>; 8]>` and
  `song_volumes: Option<[Option<u8>; 16]>` (an inner `None` follows the
  file; an outer `None`, the default, is a registration stored before
  the mixer, which leaves the remembered mix alone). Storing takes the current
  overrides; recalling applies them under the Style freeze group (the
  same group as the style and its part mutes), and they become the
  remembered overrides of that file.
- **MIDI control.** New continuous actions, bindable with learn like
  `Drawbar`: `PartVolume(part)` for the keyboard parts,
  `StyleVolume(0..8)` and `SongVolume(0..16)`. The controller's value
  0–127 is the volume. A controller moving a style or song fader
  overrides it like the mouse does.
- **Memory.** A new store file, `mixes.json` (§5.3), maps a file path to
  its overrides. Only files with an override are kept. The number of files
  kept is a `Config` field, `mixer.remembered_files` (default 1000, range
  0–100 000; 0 turns the memory off); past it, the least recently used
  entry is dropped. Loading is lenient like `favourites.json`: a bad entry
  is dropped with a warning, a damaged file is set aside and the newest
  usable backup used. Writes happen on the services thread, atomically.

## Rules

- **R69** While a channel of the accompaniment or song group has an
  override, every CC7 the file sends on it is replaced by the override;
  the file's value is still recorded as the channel's file volume.
  Clearing the override sends the recorded file volume. The MIDI output
  gets the same volume as the app's own sounds, so a group routed only
  to the output follows its faders too.
- **R70** The mix memory keeps, per file path, the overrides that are
  set; a file whose overrides are all cleared is forgotten. Reading or
  writing an entry makes it the most recent; past
  `mixer.remembered_files` entries the least recent is dropped, and at 0
  nothing is kept. A registration's list as a hand-edited file may hold
  it loads leniently: a value that is not a whole number follows the
  file, a larger one is 127, extra values are dropped, and anything but
  a list is no mix.
- **R71** A registration stores the overrides of the style and, when the
  song is in front, of the song. Recalling it under the Style group makes
  them the remembered mix of those files, and applies them at once to a
  file already loaded. A registration without mix fields (stored before
  this change) leaves the memory alone.

## Interface

One fader widget, drawn like a mixing desk's: a dark recessed slot, tick
marks along it (every 16 steps, longer at 0, 64 and 127), and a
rectangular cap with a light top face, a dark centre line across it and a
drop shadow, grabbed anywhere on the cap. An overridden fader's cap
centre line is drawn in the accent colour, so a changed part is visible at
a glance. The value shows at the pointer while the fader is held or
hovered.
Double-click returns an overridden fader to the file's value (that
channel only).

Style band (spec §6.2), vertical faders under the part buttons, Reset at
the end of the row:

```
STYLE PARTS  Rh1  Rh2  Bass  Ch1  Ch2  Pad  Ph1  Ph2   [Reset]
             [■]  [■]  [■]   [■]  [□]  [■]  [■]  [■]
            ─┃─  ─┃─  ─┃─   ─┃─  ─┃─  ─┃─  ─┃─  ─┃─
             ┃    ┃   ▐█▌    ┃    ┃    ┃    ┃    ┃
            ▐█▌  ▐█▌   ┃    ▐█▌  ▐█▌  ▐█▌  ▐█▌  ▐█▌
            ─┃─  ─┃─  ─┃─   ─┃─  ─┃─  ─┃─  ─┃─  ─┃─
             100  100   96   88   80   72  100  100
```

Each song channel's box gains a vertical fader the same way, the strip a
Reset beside **Back to the style**. The keyboard part rows and the Keyboard, Style and
Master volumes keep their horizontal layout with the same widget laid on
its side; the keyboard band gains a Reset at its foot.

Every fader keeps an accessible name ("Bass volume", "Channel 3
volume"), its value, and the arrow keys. New strings go into every locale
file.

## Constraints

- Real-time safety (rule 5): the overrides live in fixed arrays in the
  render; one fixed-size command per change; no allocation.
- No hardcoded product limits (rule 4): the memory size is a config field.
- Never crash on bad data (rule 9): `mixes.json` is untrusted input.
- The UI never blocks (rule 8): the memory is read at start-up and
  written by the services thread.
- Behaviour lives in `fk-model` (rule 7): the override rule and the
  memory's least-recently-used rule.

## Left to the builder

- How the file's current volumes reach the UI (telemetry atomics per
  channel, or the snapshot), as long as the fader follows within a frame
  or two.
- The exact command and snapshot shapes, and where the memory lives in
  the conductor.
- The fader's exact sizes and colours, within the theme.
- Documentation: the user guide pages for the main screen, the song
  player and the controls, `docs/technical/`, the spec sections named
  above, and the screenshots.
