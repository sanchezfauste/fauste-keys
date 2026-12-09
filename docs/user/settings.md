# Settings

The gear button at the top right opens the settings; **Back**, the gear
or Escape returns to the main screen (with a list open, Escape closes the
list first). While the settings are open the
computer-keyboard shortcuts are off, but the MIDI keyboard and the pedals
keep playing. Every change is saved on its own.

Most settings apply at once. Three size the sound engine and apply at the
next start, and say so next to them: the sample rate, the buffer size and
the maximum number of voices.

## Audio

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

## MIDI

- **Input ports**: every port, or only the ones ticked. A port that is
  not plugged in stays in the list, marked "(not connected)", and opens
  when it comes back.
- **Touch response**: how hard a key must be played. *Soft* sounds louder
  for a light touch, *Hard* needs a firmer one, *Fixed* plays every note
  at one velocity. The small graph shows the curve: the played velocity
  across, the sounding one up.
- **Pedals and controls**: each line is a control (a pedal, a key, a
  controller) and what it does. The trash button removes a binding.
  To add one, choose an action under **Action to learn**, press
  **Learn**, then press the pedal, key or controller: it is bound at once,
  an action has one control and a control one action (learning again
  replaces the old binding). **Cancel** stops waiting; leaving the tab or the settings
  cancels too. **Restore the default pedals** brings back the shipped
  bindings: the soft pedal for the next variation and the sostenuto pedal
  for Start/Stop.

## Arranger

- **Chord mode**: *Single finger* (one key plays a major chord; a black
  key to its left makes it minor, and so on) or *Fingered* (play the
  chord).
- **Split point**: the lowest key of the right-hand zone (also dragged on
  the on-screen keyboard).
- **Late fill point**: how far into the bar a fill may still start; a
  fill asked for later waits for the next bar.
- **Registration slots per bank**: how many slots the registration bar
  shows (1–16, default 8). Lowering it hides slots; it does not delete
  what they hold.
- **Taps for tap tempo**, and the switches: sync stop, a fill when the
  variation changes, keeping the tempo when another style loads, keeping
  the chord when the left hand lets go, bass inversion (the lowest key of
  the chord zone is the bass note), tapping while stopped starts the
  style, Stop plays the ending.

## Sound

- **Sound libraries**: each loaded file with its number of sounds, the
  memory its samples take and its warnings, and a button to remove it.
  **Add sound libraries…** adds `.sf2`, `.sf3` or `.sfz` files. The
  sample memory line shows how much of the limit
  (`limits.max_sample_memory_bytes`) is used.
- **Substituted style sounds**: the sounds a style asked for that no
  library has, and what plays instead. **Choose sound…** opens the sound
  picker; the sound chosen plays for that request from then on, in every
  style, and is kept in `soundmap.json`.
- **Maximum voices** (next start), **Reverb** and **Chorus** types.

## Library

- The **style folders** the library indexes, each with a button to
  remove it, and **Add a folder…**. Subfolders are included.
- **Rescan** reads the folders again now (the library also does it when
  the list changes and at every start).
- The status line: how many styles, the indexing progress, and how many
  files could not be read. See [the style library](library.md).

## Interface

- **Language**: the system's, or one of the translations. The screen
  changes at once.
- **Interface scale**: larger or smaller text and controls, from 0.5 to
  3.
- **Stage mode (full screen)**: the stage view (see
  [setlists and stage mode](setlists.md)); also F11.
