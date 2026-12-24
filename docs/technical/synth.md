# Synth

The sampler (`fk-synth`): voices, the SoundFont and SFZ loaders, disk
streaming, the effects, the drawbar organ and the arpeggiator.

## Voices, channels and rendering

`Synth::new` allocates everything the render uses: `max_voices` voices,
`max_voices` fade slots, `groups × 16` channels, a retire list
with room for every voice, every fade slot and every channel's
instrument, and, when `SynthSettings::stream_buffer_frames` > 0, one
streaming ring per voice (`Synth::rings`, see Disk streaming). After that, `handle`, `shift_note`, `set_instrument` and
`render` never allocate (checked with `assert_no_alloc`).

- **Voices.** A `Voice` plays one region of one instrument: 4-point
  Hermite interpolation with loops wrapped inside the interpolation (a
  loop point never clicks), the amplitude envelope, an optional 2-pole
  low-pass filter with its own envelope, vibrato, constant-power pan, and
  sends to the reverb and chorus buses. Pitch and filter are updated every
  16 frames. Loop points outside the sample, or a loop end before its
  start, play as no loop. Send level = the region's send + the channel's
  CC91/CC93, clamped to 1.
- **Envelopes.** Linear attack; decay and release fall 96 dB over their
  time (linear in dB). Times in seconds; sustain is an amplitude 0–1.
- **Channels.** `ChannelState` keeps General MIDI defaults (volume 100,
  expression 127, pan 64, reverb 40, bend range 2 semitones), bank select,
  and the registered parameters 0 (bend range), 1 (fine tuning) and 2
  (coarse tuning); CC6 alone sets whole semitones. CC121 resets
  modulation, pressure, expression, bend, the pedals and the parameter
  selection; CC120 silences the channel (with the steal fade); CC123–127
  release its notes. Gain is `(volume/127)² · (expression/127)²`.
- **Pedals (R4).** With the damper at 64 or more, released notes are held
  until it goes below 64; a half pedal lengthens the release by
  `1 + 8 · damper/64`. Sostenuto holds only the keys down when it was
  pressed. The soft pedal lowers new notes by 3 dB. Held notes release
  even after their channel's instrument was swapped.
- **Groups and "off by".** A region has a `group` and an `off_by` (0 =
  none). A starting region of group G chokes the same channel's voices
  whose region is off by G (hi-hat choke), but not the other layers of
  the same note (a stereo pair), as their `off_mode`/`off_time` say (see
  Polyphony and note-off modes). An SF2 exclusive class c is group c, off
  by c.
- **Per-key state.** Each channel keeps, from `Synth::new`, every key's
  note-on velocity and time, the velocity and key-up time of a release
  waiting for the damper, a round-robin counter and its last key switch.
- **Shift (R31).** `shift_notes(group, ch, pairs)` (and `shift_note` for
  one pair) moves every voice of
  the channel playing a `from` to its `to` without a new attack, all
  pairs at once by each voice's key before the move (so chains and swaps
  keep their notes apart). The sample,
  envelopes and position go on, and the pitch moves by the region's key
  tracking. The key's record moves too, so a note-off of `to` releases
  the voice and one of `from` does nothing.
- **Key index and layers.** `Instrument::new` (and both loaders) list
  each key's regions, so a note-on looks only at those; an instrument
  built without it scans every region. One note starts at most
  `max_voices` layers.
- **Release triggers.** Release regions start on the key's note-off,
  only after a note-on, once per note-on, with the note-on velocity, at
  gain `10^(−rt_decay · t / 20)` (t = seconds the key was held, from
  note-on to note-off). A key released while the damper is down waits:
  its release regions start when the damper lifts (or controllers are
  reset), and a new strike of the key meanwhile drops the earlier one's.
  Release regions gated on the damper itself (`loccN`/`hiccN` with
  N = 64) never wait: they are judged and started at key-up, since such a
  library handles the pedal on its own.
  They play out like a one-shot, since no note-off will end them. CC120,
  CC123–127 and setting a different instrument forget the held and
  waiting keys, so no release sample plays for a note another sound
  started.
- **Trigger and controller conditions.** `First` regions play only with
  no other key of the channel down, `Legato` regions only with one (keys
  held by a pedal alone do not count). A region's `cc_ranges` must all
  hold for the channel's controller values (`ChannelState::controller`)
  when it starts: at note-on, or when its release fires.
- **Gain and pitch terms.** At start a voice's gain takes the region's
  crossfades (`Crossfade::gain`: in/out ramps over keys and velocities,
  equal-power `sqrt` or linear) and `(key − amp_keycenter) ·
  amp_keytrack` dB; its pitch takes `pitch_veltrack · vel / 127` cents.
- **Polyphony and note-off modes.** Before a region starts, the oldest
  voices of its `group` on the channel (of its key, for
  `note_polyphony`), released or not, fade with the steal fade until
  fewer than `polyphony` (`note_polyphony`) remain. Regions without a
  `group` share group 0, so a limit on one of them counts them all. A voice choked by
  `off_by` stops over `off_time` when its region gives one (its release
  scaled to it while it is not yet released; a fade of at least the
  steal fade when it has no release, is already releasing or
  `off_time` is 0), else with its own
  release (`off_mode=normal`, one-shots included) or the steal fade
  (`fast`).
- **Round robin and random.** A region with `seq = (n, p)`, n > 1, plays
  when `counter % n + 1 == p`; the counter counts the channel's note-ons.
  One value r in [0, 1) per note-on (xorshift32, seeded 0x9E3779B9 when
  the synth is built) picks the regions with `lo ≤ r < hi` (hi = 1
  includes 1).
- **Key switches.** Notes in the instrument's `keyswitch` range set the
  channel's switch (and play only regions that cover them); a region with
  `sw_last = Some(k)` plays only while the switch is k. Setting an
  instrument resets the switch to its default.
- **One-shot.** `LoopMode::OneShot` plays to the sample's end; note-off
  and the damper do not release it (all-sound-off and stealing still fade
  it).
- **Stealing.** With the pool full, the victim is the oldest released (or
  fading) voice, else the quietest, else the oldest. A voice in its delay,
  attack or hold counts at its peak level, so a note that just started is
  not taken for the quietest, and the other layers of the note being
  started are taken only when nothing else is left. The victim moves to a
  fade slot (one per voice, so a whole pool stolen at once still fades)
  and fades over `tuning.voice_steal_fade_ms`; if every fade slot is busy,
  the one closest to the end of its fade is reused, and with a fade of 0
  the victim is cut. A released voice (time held by a pedal does not
  count) still sounding after `tuning.release_tail_limit_ms` fades the
  same way.
- **Instruments in and out.** `set_instrument` returns the previous
  instrument for the caller to drop off the audio thread. Voices hold an
  `Arc<Instrument>`; when a voice ends its instrument goes to the retire
  list (once: an instrument already listed only has its count lowered).
  The render hands the list to its garbage queue after every batch of
  commands and input and after every render (`retire_into`, which stops
  when the queue is full and keeps the rest for the next block); `keep`
  puts an instrument the caller cannot drop into the list. If the list
  were ever full, the `Arc` would be dropped in place (freeing it on the
  audio thread if it was the last reference) and `retire_overflows`
  counts it.
- **Program changes.** `handle` returns `SynthEvent::ProgramChange` with
  the bank (`MSB · 128 + LSB`) and program; resolving that to a sound is
  the sound map's work (Plan 4).

## SoundFont loading

`read_sf2` reads the RIFF structure into raw records: the header lists
drop their terminal records (`EOP`, `EOI`, `EOS`), bags and generators
keep theirs (the terminal bag closes the last zone). A `pdta` chunk that is
not a whole number of records is an error; a RIFF size past the end of the
file reads what is there. `load_sf2` turns each preset into one
`Instrument`:

- The first zone of a preset or instrument without its link generator
  (instrument or sample) is the global zone, the default of the others.
  Preset generators are added to the instrument's; key and velocity
  ranges intersect (an empty intersection makes no region). Generators
  that only make sense in instruments (address offsets, sample modes,
  exclusive class, root key, fixed key and velocity) are ignored on
  presets.
- Units: timecents `2^(t/1200)` seconds; attenuation centibels → `−cB/10`
  dB; volume sustain centibels → `10^(−cB/200)`; modulation sustain in
  0.1 %; absolute cents → `8.176 · 2^(c/1200)` Hz; pan and sends in 0.1 %.
  The filter is off at 13500 cents or more (unless the modulation envelope
  lowers it). The default modulators are fixed: velocity → gain on the
  concave 96 dB curve (gain `(v/127)²`, so velocity 64 is about −12 dB), velocity → cutoff −2400 cents, CC1 and channel
  pressure → vibrato depth (50 cents at full), CC7/CC11/CC10/CC91/CC93 and
  the pitch wheel through the channel.
- Reported, not applied: the modulation LFO, modulation envelope to
  pitch, key-number envelope scaling, fixed key and velocity (one
  `IgnoredGenerator` per operator) and modulators beyond the defaults
  (`IgnoredModulators`).
- Samples are mono, loaded once per file and shared by the instruments
  that use them, counted against `limits.max_sample_memory_bytes`; past
  it, their regions are dropped (`MemoryLimit`). A sample past the sample
  data or in ROM (`SamplePastData`) drops its regions. An SF3 sample (kind
  bit `0x10`) holds Ogg Vorbis bytes at byte offsets `start..end` and is
  decoded at load; its loop points count from the decoded sample's start.
  One that does not decode is `CompressedSample` and drops its regions.
- A preset whose bags or generators run backwards or past their lists is
  dropped (`BadZone`); since a range ends at the next record's index, a
  lying index can take the preset before it too. A preset with no
  playable region is dropped without a warning of its own, as are presets
  with an SF2 bank above 128 or a program above 127 and zones naming a
  sample that does not exist.
- A file makes at most `limits.max_sfz_regions` regions (the limit covers
  every sound file format). A preset that would pass it is dropped and
  counted in one `RegionLimit` warning, so a small file whose zones
  multiply cannot exhaust memory.
- `Preset::bank` is the SF2 bank · 128, so General MIDI banks read as
  `MSB · 128` and the percussion bank 128 as 16384.

## Sample decoding

`decode_audio(bytes, ext, max_bytes)` decodes WAV (PCM 8–32 bit and
float), FLAC and Ogg Vorbis through symphonia, with only those formats
enabled. It returns interleaved `f32` values, the rate, one or two
channels (more keep the first two) and a WAV `smpl` chunk's first loop as
`(start, end_exclusive)`. Non-finite values become 0. Decoding stops with
`TooLarge` once the decoded values pass `max_bytes`, so a header
announcing a huge length cannot exhaust memory. Any bytes give samples or
an error (`Unsupported`, `Corrupt`, `Empty`, `TooLarge`).

## Disk streaming

A PCM WAV sample (16-, 24-, 32-bit integer or 32-bit float, mono or
stereo) whose decoded size passes `sound.stream_threshold_bytes` (0
never streams) keeps only its first `sound.stream_preload_frames` frames
in memory, counted against `limits.max_sample_memory_bytes`; FLAC, Ogg
and SoundFont samples always load fully.

- **Loading.** `stream::wav_layout` walks the RIFF chunks through
  `FileSource::read_range` (`DiskFiles` seeks) without reading the data;
  `decode_pcm` turns the preload's bytes into values. The sample's
  `stream` (`StreamSource`: path, layout, preload) is registered under a
  process-wide id (`register`, `lookup`; the entry stops answering when
  the last sample holding it drops, and is pruned when the next source
  registers: never in a drop, which may run on the render). `Sample::frames` counts the whole file,
  `resident_frames` the preload. A region that loops (continuous or
  until release) past the preload loads its sample fully instead, so a
  loop never waits on the disk.
- **Rings.** With `sound.stream_buffer_frames` > 0 the synth builds one
  ring per voice slot (`Rings`, `max_voices` × buffer × 2 values of 4
  bytes). A voice starting a streamed sample takes a ring no other
  active or fading voice holds and asks for frames from
  `max(preload, start − 2)` to the end, with a new generation (`Ring::ask`,
  all atomics: the request is published last with Release). Frames
  before the preload come from memory; later ones from the ring, only
  when the reader serves that generation and has written them (Acquire);
  anything else is silence and one underrun per block, except after the
  reader failed that request (the file is gone or short): then it is
  the end of the sample, not an underrun. A WAV whose data size runs
  past the file is clamped to the file. The rings are reserved with
  `try_reserve` (none when memory is short) and limited by the config to
  256 MiB together. After each block
  the voice releases the frames it no longer needs. With no ring free a
  voice plays its preload, then silence.
- **Reader.** `stream::serve(rings, files, failed)` is one pass: each
  ring with a request gets up to 4 096 frames, never more than the
  buffer ahead of the voice; a request that changed restarts from
  nothing; a short or failed read stops that request and reports the path
  once per request. `fk-engine`'s `StreamReader` runs it on the `fk-stream` thread
  (sleeping 1 ms when a pass reads nothing), logs each failed path once, and
  publishes `stream_frames` and `stream_underruns` in the telemetry. The
  render starts it with the synth (`RenderHandle::stream`, kept in the
  conductor's link) and it is joined on drop.

## SFZ loading

`parse_sfz(root, include, max_bytes)` turns text into one opcode list per
region:

- Comments `//` to the end of the line and `/* … */` (across lines);
  headers `<control> <global> <master> <group> <region>`; any other header
  is reported (`UnknownHeader`) and its opcodes ignored. A value runs to
  the next `name=`, header or the end of the line, so paths may hold
  spaces. Text that is neither is a `BadLine` (the first 64 reported).
- `#define $NAME value` replaces the whole identifier `$NAME` in later
  lines; an undefined `$X` stays as written. `#include "path"` reads
  through the caller's function, in place, at most 16 levels deep
  (`IncludeTooDeep`, which also stops a cycle). An include that cannot be
  read, or that `load_sfz` finds larger than the text limit, is reported
  as `IncludeMissing` and skipped.
- A region's opcodes are control ← global ← master ← group ← region, each
  name once at its most specific value. A new `<global>` resets the
  master and group values, a new `<master>` the group values.
- Bounds: all text read counts against `limits.max_sfz_text_bytes`; the
  bytes inheritance copies into regions and `$` substitution adds count
  against four times it (`TooLarge`; the rest is not read). Repeated
  warnings are reported once, in linear time.

`load_sfz(path, files, opts)` reads the file and its includes through a
`FileSource` (`DiskFiles`, or `MemFiles` in tests) and makes one preset
(bank 0, program 0, named after the file stem):

- Units: `volume` dB; `pan` −100..100 → −1..1; `ampeg_*` seconds,
  `ampeg_sustain` % → /100; `pitch_keytrack` cents per key; `transpose`
  semitones plus `tune` cents; `cutoff` Hz; `resonance` dB; `fil_veltrack`
  cents at velocity 127 (the cutoff is raised by it and lowered back as
  velocity falls); `loop_end` inclusive; `offset` → start. Keys are
  numbers or note names (`c4` = 60, `#` sharp, `b` flat, octave −1..9).
- Articulations (Phase 4): `trigger=first|legato`; `loccN`/`hiccN`
  (N and value 0–127; one range per controller, lo 0 and hi 127 by
  default); `xfin_lokey`/`xfin_hikey`, `xfout_lokey`/`xfout_hikey` (keys),
  `xfin_lovel`/`xfin_hivel`, `xfout_lovel`/`xfout_hivel`, `xf_keycurve`
  and `xf_velcurve` (`power` by default, or `gain`); `amp_keytrack` dB per
  key (±96) around `amp_keycenter` (default 60); `pitch_veltrack` cents
  (±9600); `polyphony` and `note_polyphony` (1–256); `off_mode`
  (`fast` by default, `normal`) and `off_time` (0–100 s).
- Defaults: keys 0–127, `pitch_keycenter` 60, `pitch_keytrack` 100,
  `amp_veltrack` 100; `loop_mode` is `loop_continuous` when the sample
  file declares a loop, else `no_loop`. `amp_velcurve_N` points make a
  velocity table, interpolated linearly, with 0 → 0 and 127 → 1 where the
  file gives none.
- Samples: backslashes become slashes; paths resolve from the `.sfz`
  file's folder plus `default_path`. Each file is decoded once and shared
  by its regions, counted against `limits.max_sample_memory_bytes`
  (regions past it are counted in one `MemoryLimit`). A file that cannot
  be read (`MissingSample`) or decoded (`UndecodableSample`) is reported
  once and its regions dropped.
- Reported: unknown opcodes once per name with how many regions used them
  (`UnknownOpcode`), values this version cannot use once each
  (`UnsupportedValue`: `fil_type` other than `lpf_2p`, which leaves the
  region unfiltered; generated samples such as `*sine` and
  `on_locc*`/`on_hicc*` controller triggers, whose regions are dropped).
  `release_key` plays as release.
  A region with `key=-1` or `hikey=-1` (kept off the keyboard) is dropped
  without a warning before its sample loads; `lokey=-1` reads as 0.
  Regions past `limits.max_sfz_regions` are dropped (`TooManyRegions`).
- Errors: the file cannot be read or is larger than the text limit
  (`Unreadable`), or no region is left (`NoRegions`).

## Effects

The `Effects` rack takes the synth's three buses and writes the output:
dry + reverb return + chorus return, times the master volume, then the
master EQ, the compressor and the limiter. Every unit is allocation-free
in `process` and `set_*`, sized at construction for its largest setting,
and flushes recursive state below 1e-20. Non-finite input values become 0
at the rack's input.

- **Reverb.** An 8-line feedback-delay network: a Householder feedback
  matrix, a one-pole damping low-pass in each line, a pre-delay, and
  decorrelated stereo input and output taps (Hadamard rows). Line lengths
  are `[29.7, 37.1, 41.1, 43.7, 47.3, 53.9, 59.3, 67.1]` ms × size, line
  gain `10^(−3 · len / T60)`. Types (T60 s, damping Hz, pre-delay ms,
  size): Room (0.6, 6000, 5, 0.45), Hall (2.2, 5000, 20, 1.0), Stage (1.5,
  7000, 12, 0.75), Plate (1.8, 9000, 0, 0.55). A new type glides the line
  lengths there over about 0.1 s (fractional reads), so it never clicks;
  a type set before any audio applies at once. Once the lines stay below
  −120 dB with silent input for a whole buffer length, they are cleared:
  the tail ends in exact zeros and silence costs nothing.
- **Chorus.** One modulated delay line per side, sine LFOs 90° apart,
  linear interpolation. Chorus: base 12 ms, depth 2 ms, 0.5 Hz, no
  feedback (at most about 11 cents of detune: a deeper or faster sweep
  sounds out of tune). Flanger: base 2 ms, depth 1.5 ms, 0.25 Hz, feedback 0.5. A
  new type glides the delay there.
- **Master EQ.** A 200 Hz low shelf, a 1 kHz peak (Q 0.7) and a 5 kHz
  high shelf, in the standard biquad cookbook forms, gains
  `sound.eq_*_db`; skipped when flat.
- **Compressor.** Threshold −12 dBFS, ratio 3:1, attack 10 ms, release
  100 ms, stereo-linked peak detector.
- **Limiter.** 1.5 ms look-ahead, 50 ms release; the output never passes
  `sound.limiter_ceiling_db`. The window's minimum gain is a monotonic
  deque in a ring: O(1) per frame whatever the sample rate.

The dynamics constants are engine tuning, not user settings.
`EffectSettings::from_config` gathers the user's values.

### Insert effects

`fx::Insert` is one keyboard part's insert (`fk_model::insert`:
`InsertKind`, `InsertSettings { kind, params: [f32; 4], mix }`). `new`
allocates every kind's state (2 s delay lines, 4 ms Doppler lines, 8
all-pass stages per side); `set` clears the new kind's state when the
kind changes (in constant time: a `DelayLine` reads silence past the
values written since its clear) and crossfades from the old kind to the
new over 10 ms, running both; it never allocates. `process(l, r, fast)`
writes `dry·(1−mix) + wet·mix` in place, flushing denormals and
non-finite values. `silence` (all sound off, CC 120 on the part's
channel, so Panic too) fades the output out over 10 ms and then forgets
the tail.

- **Rotary.** A drive stage (`tanh`), an 800 Hz one-pole crossover, then
  the horn (highs) and the drum (lows) each modulate amplitude and a
  short Doppler delay; slow/fast 0.8/6.7 Hz (horn) and 0.7/5.8 Hz (drum),
  easing over time constants of 1 s and 3 s; the right side is a quarter
  turn later. Parameters: drive, horn/drum balance, depth.
- **Amp.** Bass shelf (200 Hz) and treble shelf (3 kHz), ±12 dB, then a
  1–40× gain into `tanh`, a 5 kHz cabinet low-pass and an output level up
  to 1.5×.
- **Delay.** 10–2000 ms (linear; a new time glides there like tape, at
  most ±50 % in pitch), feedback up to 0.95 through a soft
  clipper, a one-pole tone low-pass (1–12 kHz) in the loop, optional
  ping-pong.
- **Distortion.** 1–100× drive into `tanh`, or a hard clip at ±1, a
  one-pole tone low-pass (1–12 kHz) and a level.
- **Phaser.** 4 or 8 first-order all-pass stages swept between 200 Hz
  and 4 kHz by a 0.05–5 Hz LFO (right side a quarter turn later),
  feedback up to 0.9 through a soft clipper; the mix adds the swept copy
  to the input.

**Routing.** `SynthSettings::insert_channels` (4 from the config) gives
group 0's first channels an `InsertSlot`: the insert and stereo dry,
reverb and chorus buffers of `max_block`. In `render`, a voice on a
channel whose slot is active renders into the slot's buffers; after
every voice, each active slot runs its insert (fast when
`set_rotary_fast` is on or the channel's CC 1 is 64 or above) and adds
the result to the dry bus and, at the channel's CC 91/CC 93 levels, to
the reverb and chorus buses (the voices' own sends on that channel are
dropped). A channel without an insert renders exactly as before.
`Synth::set_insert(channel, settings)` and `set_rotary_fast` change
them; the render applies `RenderCommand::SetInsert { part, settings }`
and `SetRotaryFast` and starts with `RenderSettings::inserts`.

### Organ and arpeggiator

The drawbar organ (R59) is `fk_synth::organ::Organ`, one per insert
channel of group 0, made with the synth: per key nine phase
accumulators at the drawbar footages (a pitch above 5.9 kHz folds down
by octaves), a 3 ms linear ramp at key down and up, a decaying noise
burst for the key click, a percussion sine struck when no other key is
down (one shared envelope, 0.3 s or 1.5 s to −60 dB), and a delay line
of 4 ms swept at 6.9 Hz for vibrato or chorus. `Synth::set_organ`
switches a channel to it: its notes, CC 123 and CC 120 go to the organ,
which renders after the voices into the channel's insert buffer when
the insert is on, else into the dry, reverb and chorus buses at the
channel's volume, expression, pan and sends.

The arpeggiator (R60) is `fk_model::arpeggio::Arp`: a held set in the
order pressed (its capacity is `arpeggiator.max_notes`), a bitset of
keys down for latch, a time in steps and the pattern's origin, so the
first step sounds at the first press. `advance(settings, steps, out)`
emits each note-on and note-off with its offset in steps; swing moves
odd steps late, the gate ends each note at its share of the time to the
next step. The render's `Keyboard` owns one per right-hand part (see
[The render](audio-engine.md#the-render)).

## The voice chain

`fx::VoiceChain` is the microphone's (Phase 6): input gain, a
second-order Butterworth low cut, a peak compressor (5 ms attack, 150 ms
release), an echo whose 2 s line is allocated in `new`, then the voice
added to both sides of the dry bus and, at its send levels, to the reverb
and chorus buses. A non-finite input sample is taken as silence.
`set(&VoiceSettings)` (a `Copy` view of `MicConfig`) and `reset()`
(forgets the repeats, the envelope and the filter) never allocate.
