# Phase 6 — Record and connect

The design for Phase 6 of
[`2026-12-08-fauste-keys-design.md`](2026-12-08-fauste-keys-design.md)
(roadmap items 34, 35 and 38). The main spec's rules hold throughout:
real-time safety (rule 5), no hardcoded product limits (rule 4), a UI
that never blocks (rule 8), and nothing plays by itself (rule 10).

## Intent

A player records a performance, sings through the app, and drives
external sound modules from it.

The maintainer decided:
- **The microphone is for singing live.** The voice goes through the
  app with its effects and comes out mixed with the keyboard. The
  recording carries it.
- **A recording is audio and MIDI together.** A WAV of the mix as heard,
  and a Standard MIDI File of what was played: keyboard, accompaniment
  and song.

Non-goals:
- Vocal harmony (the main spec rules it out).
- Multitrack audio, overdubbing, editing recordings in the app.
- MIDI clock out.

Anti-goal: a recording, a microphone or a MIDI port must never put the
audio thread at risk. Disk and port I/O stay off it, and a full queue
drops and counts rather than waits.

## 6.1 Recording (`fk-engine`, `fk-app`)

- **R40** A RECORD switch starts and stops a recording.
  - Starting opens two files in `recording.folder` (default: a
    `Recordings` folder in the app's data folder), named
    `YYYY-MM-DD HH-MM-SS.wav` and `.mid`.
  - Recording never starts by itself, and it is off after a restart
    (rule 10).
- **R41** The WAV holds the master output after the limiter, exactly
  what the device plays. It is 32-bit float, stereo, at the device rate.
  - The render copies each pass into a preallocated queue.
  - A writer thread drains it to disk.
  - When the queue is full, a pass is dropped and counted (telemetry
    `record_dropped`), and the status bar warns once.
- **R42** The MIDI file is type 1 with one track per channel group:
  keyboard, accompaniment and song. Each track carries a MIDI port meta
  event (0x21: 0, 1, 2) so the groups' channels never collide.
  - It holds every note, controller, pitch bend and program change the
    synth received, at its frame.
  - Time is written exactly: 960 ticks per quarter at the tempo that was
    in force when recording started (one tempo event). *(call: a file
    that plays back exactly, even across tempo changes, rather than one
    with a bar grid that drifts.)*
  - At the start, each sounding channel's bank and program are written,
    so the file plays alone.
- **R43** Stopping the recording, or quitting while recording, finishes
  both files: the WAV header sizes are set, the MIDI tracks end, and
  every note still sounding gets a note-off at the stop.
- A file that cannot be created or written stops the recording and
  shows a message. What was written up to then is kept and finished.
- A control action `Record` toggles recording. The status bar shows
  the elapsed time while recording.

## 6.2 MIDI output and local echo (`fk-control`, `fk-engine`, `fk-app`)

- **R44** Each channel group (keyboard, accompaniment, song) can be
  sent to one MIDI output port (`midi_out.port`).
  - `midi_out.groups[g]` sets each group to `Off`, `Out` (also heard
    inside the app) or `OutOnly` (silent inside the app, for an
    external module that replaces the internal sound).
  - Channels as the synth uses them:
    - keyboard 1–8 (parts 1–4, pads 5–8);
    - accompaniment on its style channels 9–16;
    - song 1–16.
  - *(call: a song and the keyboard share channels 1–4 on one port.
    Players route the song alone, or the keyboard alone, to a module.)*
- **R45** The render never touches the port. It copies the selected
  groups' messages into a preallocated queue, and a sender thread
  writes them, waking every millisecond.
  - When the queue is full, messages are dropped and counted.
  - Opening the port is retried on hot-plug, as inputs are.
- **R46** When a group is switched off, or the port changes, the port
  gets an all-notes-off on every channel that group used.
- **R47** Local echo (`midi.local_echo`, off): the keyboard input as
  played (before zones, octave and transpose) is forwarded to the output
  port, on its own channel, by the input hub. It does not go through
  the render.
- Settings › MIDI: the output port, each group's routing, local echo.

## 6.3 Microphone (`fk-backends`, `fk-engine`, `fk-app`)

- **R48** A microphone input (`mic.device`, none by default) is opened
  beside the output.
  - Its callback copies mono samples (the first channel, or the mean of
    a stereo pair, per `mic.channel`) into a preallocated queue.
  - The render reads the samples one pass behind, so a late input never
    stalls the output: an empty queue gives silence and counts an
    underrun.
  - A sample-rate mismatch between input and output is refused with a
    message. *(call: no resampler in the first version.)*
- **R49** The voice chain, in order:
  - input gain (−24..=+24 dB, default 0);
  - a high-pass filter (`mic.low_cut_hz`, off, 40..=300);
  - a compressor (threshold, ratio, makeup; default off);
  - an echo (a tempo-synced or free delay with feedback and mix,
    default off);
  - sends to the global reverb and chorus (defaults 20 and 0).

  The voice then joins the master mix before the master EQ and limiter,
  so the recording carries it.
- **R50** The voice is muted until switched on (MIC switch,
  `mic.enabled` is off at every start: rule 10, and the risk of
  feedback). A level meter shows the input.
- Settings › Microphone: device, channel, the chain's settings, and the
  measured round-trip latency.

### As built (plan 6.1)

- The REC switch is in the header, lit with the elapsed time; the action
  `Record` can be bound. A file name already taken gets ` (2)`, ` (3)`…
- `recording.midi_queue` (16 384, 1024..=262 144) sizes the event queue
  beside `recording.queue_ms`. Both queues are sized when recording starts.
- The MIDI setup at the start comes from the program changes the render
  reported (style, song, pads): bank as CC 0 and CC 32, then the program.
  Keyboard parts play sounds chosen from the libraries and have no
  program number to write. *(call.)*
- A note the render moves to a new key without an attack (R31) is
  written as a note-off and a note-on at velocity 64. *(call: a file has
  no such move.)*
- The status bar warns while recording once a pass or an event was
  dropped since the recording began.
- The WAV header is the 44-byte form (format 3, no `fact` chunk), which
  the common readers accept.

### As built (plan 6.2)

- The output gets each message as played, before the sound map's
  adjustments (they are for the app's own sounds). A note the render moves
  without an attack (R31) goes out as a note-off and a note-on at
  velocity 64, so the module never keeps the key it left.
- `MidiOut` (`fk-control::output`) runs on its own thread, waking every
  millisecond. It follows a port change at once, rescans at
  `midi.rescan_ms`, and discards messages while no port is open, so the
  queue never stays full. A port it lets go of (a change, or quitting)
  gets CC 123 and CC 64 = 0 on all 16 channels; the render sends the same
  to the queue when a group's route goes to `Off`.
- Local echo is sent by the input hub for every message that reaches the
  render (not the ones bound to actions), through a bounded queue the size
  of `midi_out.queue`; a full queue drops.
- Telemetry `midi_out_dropped` counts the render's drops.
- A port is also silenced each time it opens, so notes left on a module
  while its cable was away end. A group switched to `OutOnly` first lets
  go of its notes inside the app (CC 64, 123 and 120 to the synth only).
  Turning local echo off sends CC 123 and CC 64 = 0 on every channel
  through the echo, and the hub's own releases (a port lost, the window
  losing the focus) are echoed too.

### As built (plan 6.3)

- The microphone's settings are on the Audio tab, under the output
  device, rather than a tab of their own. *(call: they share the host and
  rate.)*
- The echo time is free (ms); a tempo-synced note value is left out.
  *(call.)*
- The measured round-trip latency is not shown; the user guide explains
  the delay from `mic.queue_ms`. *(call.)*
- The input queue holds `mic.queue_ms` (at least four render blocks). The
  render starts reading once half of it is filled, drops what would make
  the voice later than three quarters of it, and on a late input gives
  silence, counts it (`mic_underruns`) and waits for half again.
- The input stream takes `f32` or `i16` samples; other formats are
  refused with a message. A device lost or refused is tried again every
  three seconds, with one message per choice.
- The voice is mono, the same on both sides of the mix. Telemetry
  `mic_level` gives the input peak of the last pass (‰), shown as a bar
  beside the MIC button once a microphone is chosen.

## Configuration

| Key | Default | Range |
|---|---|---|
| `recording.folder` | `<data>/Recordings` | a folder |
| `recording.queue_ms` | 2000 | 250..=10 000 |
| `midi_out.port` | none | a port name |
| `midi_out.groups` | `[Off, Off, Off]` | `Off`, `Out`, `OutOnly` |
| `midi_out.queue` | 4096 | 256..=65 536 messages |
| `midi.local_echo` | false | — |
| `mic.device` | none | a device name |
| `mic.channel` | `First` | `First`, `Mix` |
| `mic.gain_db` | 0 | −24..=24 |
| `mic.low_cut_hz` | none | 40..=300 |
| `mic.compressor` | off | threshold −60..=0 dB, ratio 1..=20, makeup 0..=24 dB |
| `mic.echo` | off | time 20..=2000 ms or a note value, feedback 0..=0.9, mix 0..=1 |
| `mic.reverb_send`, `mic.chorus_send` | 20, 0 | 0..=127 |
| `mic.queue_ms` | 40 | 5..=500 |

## Plans

1. **6.1 Recording**: R40–R43.
2. **6.2 MIDI output and local echo**: R44–R47.
3. **6.3 Microphone**: R48–R50.

## Testing

- The recorder is tested offline:
  - the render's copy and the writer thread write a WAV and a MIDI file
    that are read back;
  - a full queue drops and counts;
  - stopping writes note-offs.
- The MIDI-out queue and sender are tested with a fake port.
- The microphone chain is tested as pure DSP: gain, filter,
  compressor, echo, sends. The input queue's underrun is tested with
  the offline backend and an input fed by the test.
- `assert_no_alloc` wraps the render with recording, MIDI out and the
  microphone all on.

## What is left to the builder

Widget layout, the writer thread's buffer sizes within the queue
settings, the compressor's attack and release defaults, and the meter's
look.
