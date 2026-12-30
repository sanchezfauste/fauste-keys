# Audio engine

`fk-engine`: the render, the device it plays on, the loader and the
conductor.

## The render

`fk_engine::Render` is what the audio backend calls (`AudioCallback`).
`Render::new` builds it with every buffer and queue sized from the
configuration and returns the other ends of its queues in a
`RenderHandle`: `commands` (`RenderCommand`, capacity
`tuning.render_queue_capacity`), `input` (`InputEvent`, capacity
`tuning.midi_queue_capacity`), `events` (`RenderEvent`) and `garbage`
(`Garbage`), plus the shared `Telemetry`. A new render is silent and
stopped, with no style and no instrument (rule 10).

`process(out, frames, channels)` renders in passes of at most
`max_block` frames (the device buffer may be larger) and writes left and
right; a mono device gets their mean and channels past the second get
silence. Each pass:

1. hands retired instruments to the garbage queue (before commands can
   take its free slots);
2. applies up to `tuning.max_commands_per_block` commands;
3. plays the input events waiting when the pass began, at its start (a
   flooding port cannot hold the pass past its deadline), and hands off
   again;
4. advances the style sequencer and the song sequencer through the pass;
5. renders the synth to the end of the pass and hands off again;
6. runs the effects rack into the output.

Every message reaches the synth through one function that first renders
the synth up to the message's frame, so style events are sample-accurate.

- **Synth groups.** `KEYBOARD` (0): Right 1–3 and Left on channels 1–4.
  `ACCOMPANIMENT` (1): the eight style parts on channels 9–16. `SONG` (2):
  the song player, 16 channels.
- **Garbage.** Nothing the render lets go of is freed on the audio thread.
  A command that replaces something (`SetInstrument`, `SetTouch`, a
  `LoadStyle` that replaces a style) is held back while the garbage queue
  is full; while it waits only transport commands pass it (Panic never
  waits) and the rest keep their order behind it. An instrument for a
  group or channel that does not exist leaves through the garbage queue
  unused; a style replaced at a bar line waits in a spare
  slot, and further loads wait until it leaves. A stalled conductor
  therefore delays sound changes but never makes the audio thread free
  memory.
- **Keyboard.** The touch curve, then `midi.input_transpose`, then the
  zones (`KeyboardRouter`) decide the parts; each part adds its octave and
  the transport's transpose. A table of the key each part plays for each
  held key sends the note-off to the right part and key whatever changed
  in between. Pedals (CC64/66/67) go to the four keyboard channels; every
  other message goes to Right 1's channel. Chords are recognised when a
  chord-zone key goes down (never on release; in single-finger and
  full-keyboard modes when the window after the last key-down ends, but a
  full triad in single finger at once, R81); with `left_hold` off,
  releasing every chord-zone key clears the chord.
- **Arpeggiators (R60).** A key on Right 1–3 with its arpeggiator on
  (`RenderCommand::SetArp`) goes to that part's `Arp` instead of
  sounding, and a bit set per part sends its release there too, whatever
  was switched in between; an arpeggiated Right 1 takes no harmony. The
  arpeggiators step after the echo in each pass, by the pass's length
  over a step's frames (`quarter_frames`: the song's tempo while it
  plays, else the transport's), and play at the pass's first frame; a
  note-off falling in the pass its note-on started in waits, in a list
  sized from `arpeggiator.max_notes`, for the next pass. Switching an
  arpeggiator off, Panic, and the part leaving the zones end its notes
  and the note-offs it left waiting. `RenderCommand::SetOrgan` calls
  `Synth::set_organ` on the part's channel (R59) and marks it in
  `Output`, so the sound map's adjustments of the part's sampler sound
  (transpose, key range, velocity zones) do not apply to the organ.
- **Panic (R27).** Reset-controllers, all-notes-off and all-sound-off on
  every channel of every group; the keyboard and the accompaniment
  release what sounds; the held keys and the chord are forgotten;
  settings stay.
- **Telemetry.** Voices, blocks, load (‰ of the block's duration), tempo,
  bar, beat, section (`Section::index`, `u32::MAX` when stopped), the
  pending section (from `Transport::next`, `u32::MAX` for none), chord
  (root · 64 + type + 1, 0 for none), the held input keys (`keys`, two
  `u64` bit sets), and counters: commands deferred past
  a block, events dropped, garbage waiting, retire overflows, style SysEx
  ignored, style events on foreign channels; and the song's state
  (`SongState`), tick, bar, beat and tempo (BPM × 100, ratio applied);
  the input's last pitch bend (`input_bend`, centred again by a panic),
  which turns the on-screen pitch wheel (`ui::wheel`);
  each held input key's note-on velocity and pressure (`key_velocity`,
  `key_pressure`, 0 for a key that is up; the pressure is the stronger of
  its polyphonic and the channel aftertouch), which move the on-screen
  keyboard's keys (`ui::keyboard::key_depth`);
  the volume each part mixer fader shows, a byte per channel
  (`style_volumes`, `song_volumes_low`, `song_volumes_high`);
  the chord loop's state (`chord_loop`, a `LoopView`);
  and, from the streaming reader, `stream_frames` and
  `stream_underruns`.
  Queue drops are counted by
  the producers (a full queue refuses the push). A new `Telemetry` reads
  as stopped (section and pending at `u32::MAX`) until the first block.
- **Event log.** `RenderSettings::event_log` pre-allocates a log of the
  messages sent to the synth (`LoggedEvent`: frame since the first frame,
  group, message, and `shifted_to` for a note moved without a new attack,
  R31), kept while it has room. Tests read it with
  `event_log()`.

### The microphone

`fk_engine::mic` holds `MicInput` (the `rtrb` queue of mono samples the
input stream fills), and the `MicDevice`/`MicStream` traits the conductor
opens it through (`CpalMic` over `CpalBackend::start_input`, which takes
`f32` or `i16` input at the output's rate, by `input_preference`). The
render takes the queue with `RenderCommand::SetMicInput` (the one it
replaces leaves as `Garbage::Mic`), switches the voice with `SetMicOn`
(resetting the chain when it comes on) and its settings with `SetVoice`,
and starts with `RenderSettings::voice`. Each pass, `mic_pass` reads
`len` samples before the master effects: it starts once half the queue
is filled, trims by the queue's lowest fill over a window of its length
(so bursty input is not mistaken for drift), and on a late input gives
silence, counts `mic_underruns` and waits for half again. `mic_level` is
the pass's input peak (‰), read whether the voice is on or not.

The conductor's `follow_mic` opens, reopens and closes the microphone as
`mic.*` and the audio host change, mutes the voice whenever a device is
changed or lost (rule 10), retries a refused or lost device every three
seconds, and ignores `ControlAction::Mic` while none is open.

## The audio device and the virtual clock

`fk_engine::audio::AudioOut` plays a shared render (`Arc<Mutex<Render>>`)
on a `Device` (`CpalDevice` in the app). The device's `DeviceCallback`
only `try_lock`s the render: on contention, a hand-over in progress, it
writes silence and counts it, so the audio thread never waits. The
conductor steps `AudioOut`: a stream that reports a loss, or that asks
for no block for `tuning.watchdog_ms` (`tuning.audio_start_grace_ms`
before its first block, as a device may take a while to wake), is
dropped, and a virtual-clock
thread (at the highest priority the system allows) renders the same
render at real-time pace, so the style keeps its place; the device is
retried every `tuning.reconnect_interval_ms`; the clock keeps playing
while the device opens and until it asks for its first block. A device that would play at another rate is
refused before it plays a block and not retried until audio is
restarted, and the status says why; a restart reopens at the render's
rate, so a device that only plays at another rate needs that rate chosen
in Settings › Audio and the app restarted. A render that panicked (a poisoned
lock) plays silence. `AudioOut` lets go of the stream before the render,
so the render is never freed on the audio thread; only the device
callback and the virtual clock ever lock it. `ClockMode::Manual` lets tests advance the clock themselves.
The status is logged on change only: one line when a stream starts
playing, one warning per distinct loss reason, and the refusal of
real-time priority once per process.

## Sound-map adjustments

`RenderCommand::SetInstrument` carries a `SoundAdjust`: the sound map's
transpose, its volume offset as a channel gain (`Synth::set_channel_gain`)
and a 128-entry velocity map built from the velocity zones (0 drops the
note). `Output::emit` applies it to every note-on of the channel and
records the key it played, so the note-off ends that key even after the
sound changes; a key sounding twice is ended at the current transpose.

## The part mixer

The faders on the style parts and the song channels (R69–R71,
`docs/superpowers/specs/2026-12-16-part-mixer-design.md`) work on CC7.
`Output` keeps a `fk_model::mixer::ChannelMix` per channel group: every
CC7 the style or song sends through `Output::emit` is recorded as that
channel's file volume, and replaced by the override while one is set
(`ChannelMix::file_volume`). `RenderCommand::SetMixVolume` sets or
clears an override (`Output::set_mix`) and plays the volume it gives at
once; the MIDI output gets the same mixed volume, so a group routed
only out follows its faders.
`Render::publish` packs the volume each fader shows into telemetry, one
byte per channel (`style_volumes`, `song_volumes_low`, `song_volumes_high`),
so a fader follows the file without the snapshot. The keyboard group
keeps its own CC7 path (`SetPartVolume`).

The conductor holds the overrides of the loaded style and song
(`style_overrides`, `song_overrides` in the snapshot) and the
`MixMemory` of every file (R70). A style or song that loads gets its
remembered overrides, or none, sent for every channel, so a preview and
its end, a registration's style and a library pick all go through the
same path. A change remembers the file's overrides at once; once the faders have
rested for `tuning.mix_save_delay_ms` (or at `Command::Shutdown` with
one still moving) the conductor publishes the memory in the snapshot
and bumps `mixes_revision`, so a controller moving a fader writes
`mixes.json` once and a large memory is not copied on every move; the
services thread saves on that revision. Nothing is published before
`SetMixes` has brought the memory read at start, and lowering
`mixer.remembered_files` trims the memory (`MixMemory::set_limit`). A registration's
`style_volumes` and `song_volumes` (`None` in files stored before the
mixer) become the remembered mix of its files on recall (R71). The
continuous actions `PartVolume`, `StyleVolume` and `SongVolume` come in
as `ControlEvent::Value` like the drawbars.

## The loader and the sound sources

`fk_engine::loader::Loader` runs `tuning.loader_threads` threads for
sound sources and one for styles, so a style never waits behind a
library (or runs inline on `poll`, in tests). Dropping it skips the
jobs still queued and does not join its threads, so a load in progress is
not waited for (quitting never waits for a large library). A style is read up to
`limits.max_style_file_bytes` and parsed; a sound file is an SF2/SF3
(read up to the sample budget plus the SFZ text limit) or an SFZ, loaded
within the memory left of `limits.max_sample_memory_bytes`. Errors, files
over their limit and parser panics come back as a typed `LoadError`: too
large, over the sample memory limit, not found, no permission, not a
sound file, unreadable, invalid, or (for state files) damaged.
`fk_engine::sounds::Sources` holds the loaded files in priority order and
is the sound map's `SoundCatalog`; sources are named by file name, case
ignored. The conductor loads sources one at a time, in the configured
order, each within the memory the ones before it left.
`resolve_sound` turns a request into an instrument, its
`SoundAdjust` and the fallback level.

## The conductor

`fk_engine::conductor::Conductor` owns the state between the UI, control
input, the loader and the render. `step(now)` drains the `Command`
channel (bounded, `tuning.conductor_queue_capacity`; a full channel
drops at the sender and counts in `ConductorHandle::commands_dropped`),
the control events from the input hub, the loader's results, the
render's events and its garbage (dropped here, but for a recorded chord
loop, which it keeps), steps the audio output,
and publishes an `AppSnapshot` through `ArcSwap` when something changed.
`spawn` runs it on a thread, woken by commands or every tick.

- **Songs.** `Command::OpenSong` loads a song on the loader's style lane
  (`Job::Song`, at most `limits.max_smf_bytes`); the last song asked for
  wins. Every (channel, bank, program) the song names is resolved
  through the sound map into a `SongSounds` table (channel 10 asks for a
  kit; a sound is a drum kit on channel 10 or a bank in
  `sound.drum_bank_msbs`), substitutions are reported as for styles, and
  the snapshot's `SongInfo` lists each channel with notes and its
  sound's name. Adding or removing a source, or editing the map,
  resolves the table again (`SetSongSounds`). `Command::Song` forwards a
  `SongRequest`, keeping the ratio (clamped to 25–400), mutes and solos
  for the snapshot.
- **In front** (`Front`): loading or playing the song puts it in front;
  opening a style, a style start request and, while no song plays, a
  section action or request put the style in front; `Command::ShowStyle`
  puts it in front without touching the transport, and `OpenSong` ends a
  style preview. With the song in
  front, `StartStop` becomes the song's `PlayPause` and `TempoUp`/
  `TempoDown` change its ratio by 1 %.
- **Program changes** of the style are resolved
  through the sound map; every request it could not answer exactly is
  reported once per style as a `Substitution`, and the snapshot lists
  the sound of each style part. Adding or removing a source resolves
  every part again.
- **Keyboard sounds** come from `sound.keyboard` (a source, bank and
  program per part) or, with none chosen, the General MIDI programs 0,
  48, 0 and 89 (piano, strings, piano, pad) through the sound map.
  Program changes from the keyboard itself are ignored.
- **Control actions** become transport requests from the transport the
  render publishes in its telemetry (accompaniment, sync start and stop,
  mutes, transpose: a start clears sync start, an ending restores it),
  and the snapshot shows that same state; tap tempo is timed here, and
  the spawned conductor wakes for control events as for commands.
- **Learn**: `Command::Learn(Some(action))` raises the learning flag the
  input hub reads; the next control pressed becomes the action's only
  binding and the control's only action (`fk_model::control::bind_control`),
  saved in `controls.bindings`. A control that another action has is
  not bound at once: it waits in the snapshot's `learn_offer` (the
  binding and the action that has the control) until
  `ConfirmLearn(true)` binds it or `ConfirmLearn(false)` or `Learn(None)`
  drops it. Computer keys change through `SetShortcuts`.
- **A full render queue**: a command waits in a retry list (as long as
  the command channel); past it the command is dropped (its assets with
  it, on this thread) and counted.
- **Messages**: a load that fails, a file over its limit, a source
  loaded without the samples past the memory limit, or a
  `Command::Notice` (a damaged state file at start) adds a `Notice` (the
  file name and its `LoadError`) to a list of at most `ui.max_messages`,
  oldest dropped first, which the status bar shows. The log gets English
  text; the app words each `LoadError` variant in the interface language
  (`notice_text`).
- **Keyboard sounds**: `config.sound.keyboard` holds what the player
  chose (`None` until then). The snapshot's `keyboard` and
  `keyboard_choices` hold the name and the preset each part really plays:
  the choice, or the part's General MIDI default.
- **Volumes and zones**: the snapshot keeps the zones (`SetZones`), the
  CC7 volume per part (`SetPartVolume`, default 100) and the volume per
  group (`SetGroupVolume`, default 1.0).
- **Audio restart**: `Command::RestartAudio` restarts the `AudioOut` on
  the configured host and device (`AudioOut::restart`); the virtual clock
  keeps the style's place meanwhile. `Command::SetAudioDevices` puts the
  hosts and devices the services thread listed in the snapshot
  (`audio_devices`).
- **Sound-map edits**: `Command::SetMapEntry` replaces (or adds) the entry
  with the same MSB, LSB and program, validates the map and resolves
  every part again; the snapshot holds the map (`sound_map`) and
  `sound_map_revision`, which the services thread watches to save it.
- **Shutdown**: `ConductorHandle::shutdown` (a stop flag, plus
  `Command::Shutdown` when the queue has room) ends the spawned conductor
  after the round that publishes everything sent before it.
- **Settings**: `Command::SetConfig` keeps the fields the conductor owns
  (the sources, the keyboard sounds, the bindings, the shortcuts, the
  split point, the library folders and the setlist in use), since the
  screen's copy may be older; they change through their own commands
  (`AddSource`, `RemoveSource`, `SetKeyboardSound`, `SetBindings`,
  `SetShortcuts`, `SetZones`, Learn,
  `AddLibraryFolder`, `RemoveLibraryFolder`; adding a folder already
  listed changes nothing).
- **Preview**: `Command::Preview(Some(path))` remembers the loaded style,
  loads `path`, then sends `LoadStyle`, `SetChord(C major)` (the render
  follows it as if the chord zone had played it) and Start; the snapshot
  shows `preview` once it plays. It is refused (logged) while the
  transport runs, unless a preview is what runs: a second preview replaces
  the first and keeps the style to go back to. `Preview(None)` sends
  Panic and `SetChord(None)` and loads the remembered style again, then
  sets back its tempo and Main variation (`TransportView::variation`).
  A preview whose style fails to load ends the same way.
  `OpenStyle` during a preview ends it the same way but keeps the new
  style.
- **Opening at a song's tempo**: `Command::OpenStyleAt { path, tempo }`
  loads the style and sends `SetTempo(tempo)` (BPM × 100) right after its
  `LoadStyle`.
- **Open the library**: the `OpenLibrary` action makes no request; it
  bumps the snapshot's `open_library` counter, which the UI watches.
- **Octaves**: `SetOctave` is remembered and published as the
  snapshot's `octaves`, so a registration can keep it.
- **The panel** (R74, `conductor/panel.rs`): `RestorePanel` at start,
  after the banks and the mixes, sends what `panel.json` kept, with the
  tempo and variation again once the style has loaded. From then on each
  round captures the panel and compares it with the last one; once it has
  rested for `tuning.mix_save_delay_ms`, or at `Command::Shutdown`, a
  changed panel is published (`panel`, `panel_revision`) for the services
  thread to save. Nothing is captured until the restored panel has loaded,
  the render has played a block since (the audio device may take a while
  to open) and the panel has rested, nor while a style or song loads, a preview plays or the
  style editor is open.
- **Registrations**: the conductor owns the banks (`SetBanks` at start;
  none gives one empty `Bank 1`) and the selected bank, and publishes
  them with `memory` and `banks_revision` (grows with every store and
  `AddBank`). `Registration(slot)` recalls the slot, or in store mode
  stores into it with the loaded style's name; the UI stores with a
  typed name through `StoreRegistration { slot, name, chord_loop }`. A slot at or
  past `registration.slots_per_bank` does nothing. `NextBank` and
  `PreviousBank` wrap. Capture reads the conductor's own state (style,
  telemetry tempo, the transport view, keyboard sounds, part volumes,
  octaves, zones, chord mode, effects, and the part mixer's overrides of
  the style and, with the song in front, of the song). Recall ends a preview, then
  sends what each group needs unless `registration.freeze` lists it,
  always as absolute requests (`SetMutes`, `SetTranspose`, so a second
  recall in the same round is not undone by the lagging transport view):
  Style (the registration's overrides made the remembered mix of its
  style and song, applied at once to a file already loaded (R71);
  `SetMutes`, then the style through `OpenStyle` with `SetTempo`
  and `Variation` once loaded, or at once when it is the loaded one, and `LoadChordLoop`), Sounds (`SetKeyboardSound`, volume, octave, parts on),
  Split (split point, left-hand chords, chord mode), Transpose
  (`SetTranspose`), Effects (through `SetConfig`). Sync
  start/stop and accompaniment are always recalled. Recall never sends
  Start or Stop; a style that fails to load is a notice and the rest
  applies. The last style asked for wins: `open_style` records it, a
  recall that keeps the loaded style records that one, and a load that
  finishes for any other style is dropped. A recall during a preview ends
  it, restoring the style from before it when the registration loads no
  style (Style frozen, or none stored). The Style group also covers the
  MIDI song: capture keeps the song path, ratio, mutes and solos when
  the song is in front (else none); recall (`recall_song`) opens the
  stored song and applies its settings once it has loaded
  (`on_song_load`), or at once when it is the loaded song (whose play
  state is kept), and puts it in front; a registration without a song
  puts the style in front unless a song plays. Each `Bank` carries its file (its
  identity on disk) and a `revision` the conductor bumps on change; the
  services thread saves only the banks whose revision moved.
- **Setlists**: the conductor owns the setlists (`SetSetlists` at start,
  the one in use found by `setlists.active`, else the first),
  `AddSetlist` (`Setlist N`, avoiding names and files in use),
  `SelectSetlist` (kept by name in `setlists.active`, which `SetConfig`
  never overwrites), and edits that name the setlist by its file, so an
  edit cannot land on another setlist: `RenameSetlist` (its file stays;
  a blank name is ignored, a name another setlist has, case ignored,
  gets ` (N)`), `SetSetlistNote`, `MoveSetlistEntry`,
  `RemoveSetlistEntry` and `AddSetlistEntry`; the current song follows
  its entry when entries move or are removed (none when it is the one
  removed). An entry is usable when a bank of its name exists
  and its slot, below `slots_per_bank`, holds a registration; a song
  entry (`SetlistEntry::song`) when its file exists. Going to a song
  entry loads that song cued (`open_song`; it comes to the front when it
  has loaded) and keeps the keyboard sounds.
  `SetlistNext` goes to the next usable entry (the first with no
  position) and stays at the end; `SetlistPrevious` the other way, doing
  nothing with no position; `SetlistSelect(n)` goes to entry n if
  usable. Going to an entry selects its bank and recalls its slot. The
  snapshot shows `setlists`, `setlist`, `setlist_entry`,
  `setlists_revision` and `recalled` (the bank name and slot last
  recalled, by any means). Each `Setlist` carries its file and a
  `revision`, like a bank.
- **Stage mode**: the `StageMode` action toggles `ui.stage_mode`.
- **Chord changes in time** (R81–R83): `Keyboard::reading` says whether the
  hand is landing on another chord; `Feel::wait` then makes the parts' note
  table (`Sounding`) hold back the transposed notes due, in storage made
  beforehand, until the chord is read or two windows have passed. Each sounding
  note has an age, which `chord_changed` compares with how long ago the
  hand's first key came (`KeyNews::read_after`) to correct the late ones.
- **The chord loop** (R75–R80): `ChordRecord` and `ChordLoop` become
  `RenderCommand::ChordLoop`. In the render the sequencer asks the
  `ChordLooper` for the chord at each segment of a pass and splits the pass
  where it changes, so a change lands on its frame; while the loop plays,
  `sync_zones` divides the keyboard as with the accompaniment off and
  `Keyboard::chord_locked` keeps the keys away from the chord. A finished
  recording comes back as `Garbage::RecordedLoop` (the garbage queue never
  loses one): the conductor keeps it for the registrations and the panel and
  sends the next `SetLoopBlank`. `LoadChordLoop` is numbered and the
  recording comes back with the last number the render had, so one that ended
  before a recall was applied does not replace the recalled loop. A recall sends `LoadChordLoop` unless the
  Style group is frozen. `LoopInfo::stores` is the default of a store:
  a loop recorded since the last recall (`fresh`), on, or already in that
  slot; `StoreRegistration`
  says it outright. `SuspendLoop` holds it while a preview or the style
  editor plays. `Telemetry::chord_loop` carries a `LoopView` for the screen;
  the snapshot's `chord_loop` the loop and `fresh`.
- **Auto fill**: the `AutoFill` action toggles
  `config.arranger.fill_on_change` through `set_config`, as `Harmony`
  toggles the harmony.
- **Insert effects**: `Command::SetInsert { part, settings }` sanitizes
  the settings, stores them in `config.sound.inserts` (a new revision)
  and sends `RenderCommand::SetInsert`; a `SetConfig` sends one for each
  insert it changes. `RotarySpeed` toggles `AppSnapshot::rotary_fast`
  and sends `RenderCommand::SetRotaryFast`. Capture keeps each part's
  insert and recall sets it with the Sounds group. While an FX slider
  is dragged the panel sends `PreviewInsert` (heard and shown, not
  saved), and one `SetInsert` when the drag ends saves it; `SetConfig`
  keeps the inserts like the keyboard sounds.
- **Song actions**: `SongPlayPause`, `SongStop`, `SongBarBack`,
  `SongBarForward`, `SongTempoUp` and `SongTempoDown` become the
  `SongRequest`s (the ratio ±1 %), doing nothing with no song;
  `OpenSongs` grows the snapshot's `open_songs`, which opens the browser
  on songs (as `open_library` does on styles).
- `config_revision` grows with every change to the config, so the
  services thread knows when to save it.

Nothing the conductor does at start makes a sound: it loads the
configured sources and installs sounds, and never sends Start.
