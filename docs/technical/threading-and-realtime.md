# Threading and real time

## Threads

| Thread | Name | Priority | Does | May block? |
|---|---|---|---|---|
| Device callback | set by the backend | real time (cpal's `realtime` feature) | calls the [render](audio-engine.md#the-render), which it only `try_lock`s | **never** |
| Virtual clock, while there is no device | `fk-virtual-clock` | the highest the system allows | runs the same render at real-time pace | sleeps between blocks |
| Null output | `fk-null-audio` | normal | paces the `Null` backend | sleeps between blocks |
| Microphone callback, once a microphone is chosen | set by the backend | real time (cpal's `realtime` feature) | queues the input for the render | **never** |
| MIDI input, one per port | set by `midir` | set by the system | feeds the `InputHub`, whose short locks it shares with the UI (on-screen and computer keyboards) and the services thread, never with the audio | those locks |
| MIDI output | `fk-midi-out` | normal | sends what the render and the hub queue to the output port | port I/O |
| Conductor | `fk-conductor` | normal | owns the application state; commands, assets, snapshots | briefly: it opens audio and microphone streams, starts plugin processes and waits for a plugin's state (up to `STATE_TIMEOUT`), creates recordings and saves the edited style |
| Loaders | `fk-loader-styles`, `fk-loader-<n>` | normal | parse styles and songs; decode sound libraries | file I/O |
| Disk streaming | `fk-stream` | normal | fills the rings of [streamed samples](synth.md#disk-streaming) | file I/O |
| Recorder, while recording | `fk-recorder` | normal | writes the WAV and the MIDI file | file I/O |
| Plugin scan, plugin end | `fk-plugin-scan`, `fk-plugin-end` | normal | ask helper processes for plugins; wait for a helper to end | yes, by design |
| Plugin replies, one per helper process | unnamed | normal | reads what the helper prints | yes, by design |
| Services | `fk-services` | normal | saves, MIDI port rescans, device lists | file I/O |
| Dialogs | `fk-dialogs` | normal | the native file dialogs | yes, by design |
| Library | `fk-library` | normal | the [index](library.md), its scan and its searches | file I/O |
| UI | main thread | normal | draws, sends commands, reads snapshots | no |

Each plugin instrument has a process of its own (`fauste-keys-plugin-host`)
whose audio thread also asks for real-time priority; see
[Plugin instruments](plugins.md). A refused priority change is not an error:
the thread keeps running at the priority it had, and Settings › Audio shows
whether the audio thread got it.

## Rules for the audio thread

Code that runs on the audio callback never:

- **allocates or frees.** Voices, note tables and scratch buffers are built
  with the render, sized from the configuration. Assets arrive in a
  `RenderCommand` and leave through the garbage queue, which the conductor
  empties.
- **blocks or locks.** The only lock is the render's, and the callback only
  calls `try_lock`: during a hand-over it writes silence for that block and
  counts it.
- **logs, does I/O or panics.** Problems are counted in atomics that the
  conductor and the interface read. Indexing uses `get`
  (`clippy::indexing_slicing` is denied), and `unwrap`, `expect` and `panic`
  are denied outside tests.

The tests wrap the render in `assert_no_alloc`; see [Testing](testing.md).

## Real-time functions

The [render](audio-engine.md#the-render) runs on the audio thread, and with it
`recognize`, `is_full_triad`, `VelocityCurve::apply`, `KeyboardRouter`, `KeySet`,
`Transport` (`TapTempo` runs on the conductor) and `fk_model::transpose`
(`transpose_note`, `ChannelRules::plays` and `rules_for`, `retrigger`, `correct`),
and `fk-synth`'s `Synth::handle`, `shift_note`,
`set_instrument`, `render`, `retire_into` and `keep`, `Voice`, `ChannelState` and the `dsp` units
(see [Synth](synth.md)). They use fixed-size data (`KeySet` is two `u64`s, the
router a 128-entry array) and never allocate; tests check this with
`assert_no_alloc`. `VelocityCurve::Table` holds a `Vec` built off the audio
thread and only read there.

## Communication

| From → to | Channel |
|---|---|
| UI → conductor | bounded `crossbeam-channel` of `Command`; a full queue drops the command and logs it |
| Input hub → conductor | a second bounded queue of `ControlEvent` |
| Input hub → render | `rtrb` queue of `InputEvent`, with the arrival time |
| Conductor → render | `rtrb` queue of `RenderCommand` |
| Render → conductor | `rtrb` queues of `RenderEvent` and of `Garbage` |
| Render → MIDI output | `rtrb` queue |
| Input hub → MIDI output | bounded `crossbeam-channel` (local echo) |
| Microphone → render | `rtrb` queue of samples |
| Render → recorder | `rtrb` queues, of the sound and of the MIDI events |
| Disk streaming ↔ render | the `Rings` of the streamed samples |
| UI → services, UI → library | `crossbeam-channel` of requests |
| Conductor → UI and services | an immutable `AppSnapshot` swapped through `arc-swap` |
| Render → UI | `Telemetry`, atomics |
| Conductor ↔ loaders | `crossbeam-channel` of jobs and results |
| Render ↔ plugin process | the shared memory of a [`Link`](plugins.md) |

No lock is shared between the interface and the audio path.

## Panic containment

| Where | What happens |
|---|---|
| Loading a file | caught in the loader; the file becomes "not available" |
| An interface frame | caught by `ui::shell::Shell`, which shows a banner with **Restart interface**; the audio is unaffected |
| The render | its lock is poisoned and the callback plays silence |
| A plugin | ends its own process only; the part goes back to its library sound |
| Any panic | the panic hook writes a crash report to `logs/`, at most `limits.max_crash_reports` per run |

Every profile builds with `panic = "unwind"`, which this relies on.
