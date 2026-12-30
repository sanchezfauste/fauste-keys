# Settings

The gear button at the top right opens the settings; **Back**, the gear
or Escape returns to the main screen (with a list open, Escape closes the
list first; in Controls it first cancels a control or key being learned
and answers Keep in the Move / Keep window). While the settings are open the
computer-keyboard shortcuts are off, but the MIDI keyboard and the pedals
keep playing. Every change is saved on its own.

Each page groups its settings in titled cards, side by side in a large
window and one under the other in a narrow one.

Most settings apply at once. Three size the sound engine and apply at the
next start, and say so next to them: the sample rate, the buffer size and
the maximum number of voices.

## Audio

![Settings, Audio: the audio host and device, the sample rate and buffer size that apply at the next start, Apply and restart audio, the status, latency, real-time priority and xruns, and the microphone](../images/guide/settings-audio.png)

- **Audio host** and **Audio device**: the system's audio layer and the
  output to play on. "Default" follows the system's choice. The lists are
  read when the tab opens; **Refresh** reads them again (after plugging in
  an audio interface, for example).
- **Apply and restart audio** switches to the chosen host and device
  without quitting. While the device opens, the style keeps its place;
  if the device cannot be opened, the status says so and the app keeps
  trying, and choosing another device brings the sound back. Restarting
  also retries a device that was refused because it changed its sample
  rate; if it only plays at another rate, the status names it: choose
  that rate under **Sample rate** and restart the app. A device that
  takes a few seconds to wake up is given time before it is called lost.
- **Sample rate** and **Buffer size** (next start). A smaller buffer
  lowers the delay between a key and its sound and asks more of the
  computer; 128 frames is a good start.
- **Status**, **Output latency** (the buffer's length in milliseconds),
  **Real-time priority** (whether the system gave the audio thread
  priority) and **Xruns** (dropouts since the start).
- **Microphone**, its channel and the voice chain (gain, low cut,
  compressor, echo, reverb and chorus): see
  [Singing through the app](microphone.md).

## MIDI

![Settings, MIDI: the input ports, the touch response and its curve, the MIDI output port, what is sent to it, and local echo](../images/guide/settings-midi.png)

- **Input ports**: every port, or only the ones ticked. A port that is
  not plugged in stays in the list, marked "(not connected)", and opens
  when it comes back.
- **Touch response**: how hard a key must be played. *Soft* sounds louder
  for a light touch, *Hard* needs a firmer one, *Fixed* plays every note
  at one velocity. The small graph shows the curve: the played velocity
  across, the sounding one up.
- **MIDI output port**: where the app sends MIDI to drive an external
  sound module or another program. A port that is not plugged in is
  marked "(not connected)" and opens when it comes back.
- **Keyboard / Accompaniment / Song to the output**: for each group,
  *Not sent*, *Sent and heard here* (the module plays along with the
  app), or *Output only* (the app is silent for that group and the
  module plays it instead). The keyboard goes out on channels 1–4 (its
  parts) and 5–8 (the pads), the accompaniment on its style channels
  9–16, a song on its own channels 1–16: send the song or the keyboard
  to one module, not both. Taking a group off the output, changing the
  port or quitting sends all notes off and lifts the sustain pedal on
  every channel of the port, so nothing stays held there.
- **Local echo**: sends your keyboard's input to the output port as you
  play it (before splits, octave and transpose), on its own channel.
  With the keyboard also sent to the output, the module hears your
  playing twice: use one or the other.

Pedals, controls and computer keys are set in **Controls**.

## Controls

![Settings, Controls: the switch threshold, hysteresis and debounce, Restore all defaults, and each action with its MIDI control and computer key, the buttons to learn, remove and reset them](../images/guide/settings-controls.png)

- **Switch threshold**, **Switch hysteresis**, **Debounce (ms)**: how a
  pedal or controller used as a switch counts a press. It turns on at the
  threshold, off below the threshold minus the hysteresis, and a press
  that comes sooner than the debounce time after a release is a bounce
  and is ignored.
- **Restore all defaults** brings back the shipped controls and keys:
  the soft pedal for the next variation, the sostenuto pedal for
  Start/Stop, and the keys listed in
  [Keyboard](keyboard.md).
- Then one line per action: its MIDI control and its computer key, or
  "–". For each, the crosshair or keyboard button **learns** it (press
  the pedal, controller, MIDI key or computer key next; Escape or
  **Cancel** stops waiting; keys with Ctrl, Alt or Command are not
  learned), the trash button removes it, and the last button **resets**
  the action to its default control and key. An action has one control
  and one key, and a control or key one action: if what you learn or
  reset belongs to another action, a window asks whether to **Move** it
  or **Keep** things as they are. Leaving the tab or the settings stops
  any learning.
- The nine **Organ drawbar** actions follow a controller's value rather
  than a press: bind a slider or knob to each, and moving it sets that
  drawbar (0–8) on every part playing the drawbar organ.
- The **volume** actions follow a controller's value too: one for each
  keyboard part (Right 1, Right 2, Left), each style part and each song
  channel. Bind a fader to one and it moves the fader on screen; for a
  style part or song channel it takes over from the file's volume, as
  moving the fader with the mouse does.

## Arranger

![Settings, Arranger: the chord mode and window, the split point, the harmony type and volume, the four pads, the late fill point, taps for tap tempo, slots per bank and the arranger switches](../images/guide/settings-arranger.png)

- **Chord mode**: *Single finger*, the default (one key plays a major
  chord; a white key to its left makes it a seventh, a black key minor,
  both a minor seventh; a chord played in full is also read, so C-E-G is
  C), *Fingered* (play the chord) or *Full keyboard* (play the chord anywhere, both hands
  together: the split is ignored while the accompaniment is on, and every
  key sounds the right-hand parts; a new chord is read when you strike
  at least three different notes together, so a melody note over a held
  chord never changes it).
- **Chord window (ms)**: in single-finger and full-keyboard modes, how
  long after the last key goes down the chord is read, so a chord struck
  over a few milliseconds is read once and the accompaniment does not
  stutter through other chords on the way (0–500, default 50). A complete
  triad in single finger is read at once. While a chord is being read, the
  bass and chord notes that are due wait for it, never the drums, so a
  chord struck on the beat sounds right from its first note.
- **Late chord (ms)**: when you change the chord a moment after the beat,
  the notes that have just started play again on the new chord instead of
  sliding to it or falling silent. This is how long before your first key
  they may have started (0–500, default 80; 0 turns it off).
- **Split point**: the lowest key of the right-hand zone (also dragged on
  the on-screen keyboard).
- Under them, the switches for keeping the chord when the left hand lets
  go and for bass inversion (the lowest key of the chord zone is the bass
  note).
- **Harmony type**: what the HARMONY switch adds to each Right 1 note
  while a chord is held: **Duet** (the nearest chord note below),
  **Trio** (the two nearest, neither the melody's own note), **Block**
  (the chord closed under the melody, up to three notes), **Octave** (the
  note an octave down) or **Echo** (each note repeats while held, softer
  each time, at the style's tempo; it needs no chord).
  In full-keyboard mode only the keys from the split point up get
  harmony.
- **Harmony volume (%)**: how loud the added notes are against the melody
  (0–100, default 80).
- **Echo repeats** and **Echo spacing**: with Echo, how many repeats
  (1–8, default 3) and how far apart (quarter, eighth, eighth-note
  triplet or sixteenth; default an eighth).
- **Pad 1–4**: each phrase pad's MIDI file (**Choose…**, **Clear**),
  whether it **Loops**, and whether it **Follows the chord** (on by
  default; turn it off for a phrase that should play as written). A pad
  plays the first channel of its file that has notes, with that
  channel's sound.
- **Fills and tempo**: the **late fill point** is how far into the bar a
  fill may still start (a fill asked for later waits for the next bar);
  the **taps for tap tempo**; and the switches for a fill when the
  variation changes (*auto fill*, off by default, also **AUTO FILL** on
  the panel; a configuration saved by an earlier version keeps it on),
  keeping the tempo when another style loads, and tapping while stopped
  starts the style.
- **Stopping**: sync stop, and Stop plays the ending.
- **Registration slots per bank**: how many slots the registrations show (1–16, default 8). Lowering it hides slots; it does not delete
  what they hold.
- **Remember the panel when the app closes** (on by default): the next
  start brings back the style, tempo, volumes and the rest of the panel,
  stopped ([Coming back](getting-started.md#coming-back)). Off, the app
  starts with no style and the panel at its defaults; the sounds are kept
  either way.

## Sound

![Settings, Sound: the sound libraries, plugin instruments, substituted style sounds, voices and effects](../images/guide/settings-sound.png)

- **Where to find sounds** opens [the guide to finding better
  sounds](sounds.md) in your browser.
- **Sound libraries**: each loaded file with its number of sounds, the
  memory its samples take and its warnings, and a button to remove it.
  **Add sound libraries…** adds `.sf2`, `.sf3` or `.sfz` files. A style
  sound comes from the first library, in the order they were added,
  that has it: add the General MIDI SoundFont first. SFZ
  instruments play their articulations: velocity and key crossfades,
  release samples (which wait for the sustain pedal, as on a piano),
  pedal-down samples, legato and first-note samples, and voice limits.
  Large WAV samples (such as a sampled grand piano) are read from disk
  while they play: only their first second or so stays in memory, so a
  library of several GB loads. The sample memory line shows how much of the limit
  (`limits.max_sample_memory_bytes`) is used.
- **Plugin instruments (CLAP, VST3)**: the folders searched for CLAP
  and VST3 instrument plugins besides the system's own CLAP and VST3
  folders (and those `CLAP_PATH` names). **Add plugin folder…** adds one; the bin button
  removes it. **Rescan plugins** looks for instruments in the background,
  each plugin file in a process of its own, so one that crashes is just
  left out; the line below says how many were found. The list is kept
  between runs (`plugins.json`) and shows in the sound picker under
  **Plugins**.
- **Maximum voices** (next start), **Reverb** and **Chorus** types.
- **Substituted style sounds**: the sounds a style asked for that no
  library has, and what plays instead. **Choose sound…** opens the sound
  picker; the sound chosen plays for that request from then on, in every
  style, and is kept in `soundmap.json`.

## Library

![Settings, Library: the library folders, Add a folder…, Rescan and the count of files indexed](../images/guide/settings-library.png)

- The **folders** the library indexes (styles and MIDI songs), each with a button to
  remove it, and **Add a folder…**. Subfolders are included.
- **Rescan** reads the folders again now (the library also does it when
  the list changes and at every start).
- The status line: how many files, the indexing progress, and how many
  could not be read. See [the library](library.md).

## Interface

![Settings, Interface: the language, the interface scale, stage mode, the lyrics size on stage, the shortest note in a score and the live staff's bars](../images/guide/settings-interface.png)

- **Language**: the system's, or one of the translations. The screen
  changes at once.
- **Interface scale**: larger or smaller text and controls, from 0.5 to
  3. Everything already grows with a large or full-screen window; this
  makes it larger or smaller than that.
- **Stage mode (full screen)**: the stage view (see
  [setlists and stage mode](setlists.md)); also F11.
- **Lyrics size on stage**: how large a song's lyrics show on the stage
  view, 1 to 4 times their size on the main screen (2 by default; see
  [MIDI songs](songs.md#lyrics)).
- **Shortest note in a score**: eighth, sixteenth (the default) or
  thirty-second notes, each with its triplets (eighth-note triplets for
  the first two, sixteenth-note triplets for thirty-seconds). Notes are
  rounded to them in [the score and the live staff](songs.md#the-score).
- **Live staff bars**: how many bars the live staff shows, 1 to 16 (4
  by default).
