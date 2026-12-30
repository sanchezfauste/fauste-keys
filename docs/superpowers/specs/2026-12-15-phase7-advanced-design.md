# Phase 7 — Advanced

The design for Phase 7 of
[`2026-12-08-fauste-keys-design.md`](2026-12-08-fauste-keys-design.md)
(roadmap items 22, 33, 16 and 9). The main spec's rules hold throughout:
real-time safety (rule 5), no hardcoded product limits (rule 4), a UI
that never blocks (rule 8), never crash on bad data (rule 9), and nothing
plays by itself (rule 10).

## Intent

Once the arranger, the player and the stage are solid, Phase 7 adds what
a player grows into: VST3 instruments beside the CLAP ones, a score to
read while playing, an arpeggiator and a built-in drawbar organ, and a
style editor to make styles of one's own.

The maintainer decided:
- **The score shows both** the MIDI song being played (one channel at a
  time, the melody by default) and what the player plays, live.
- **The style editor is complete**: record parts from the keyboard,
  combine parts of other styles, edit note by note on a grid, and edit
  each part's transposition rules. It saves a style file the app (and the
  style format's other readers) load like any other.
- **The order is the roadmap's**: VST3, score, arpeggiator and organ,
  style editor.

Non-goals:
- VST2, AU, LV2 hosting; plugin effects (instruments only, as for CLAP).
- Printing or exporting the score; editing notes on the score.
- Audio phrases in styles; editing the style's keyboard presets or song
  database chunks (they are carried over unchanged when present).
- A drawbar organ emulating a specific instrument's flaws beyond the
  common ones listed in R59.

Anti-goal: nothing here may put the audio thread at risk. A plugin runs
in the helper process as CLAP plugins do; the score and the editor work
on copies off the render; the arpeggiator and the organ are
allocation-free render code sized from configuration.

## 7.1 VST3 instruments (`fk-plugins`, `fk-engine`, `fk-app`)

- **R51** The plugin scan finds VST3 instruments as well as CLAP ones:
  `.vst3` bundles (and single-file modules) in the system's standard VST3
  folders and in `plugins.folders`. The helper's `scan` prints one line
  per instrument class (category "Instrument") with its id (the class
  id as 32 hex digits), name and vendor; the format follows from the
  path.
- **R52** A keyboard part plays a VST3 instrument exactly as a CLAP one:
  the same helper process, the same shared-memory link and timing, the
  sampler sound as fallback, and a crash or stall costing only its part.
  `PluginSound` gains `format` (`Clap` by default, so saved choices load
  unchanged).
- **R53** The instrument's state (component and controller) is saved
  with the part and restored on load, through the helper's `state` and
  `load` commands.
- **R54** The plugin's editor opens in the helper's window, as for CLAP
  (`IPlugView` attached to the platform's window type; resizes both
  ways).
- Notes and channel messages reach the plugin as VST3 note-on/off
  events and, for controllers, pitch bend and channel pressure, through
  the controller's MIDI mapping when it has one (others are dropped).
- The VST3 bindings come from a crate under a licence compatible with
  `GPL-3.0-or-later`; `cargo deny` checks it. The test plugin gains a
  VST3 entry point so tests cover scan, play, state and crash without
  any third-party plugin.

### As built (plan 7.1)

- `PluginSound` gains no `format` field: the format follows from the
  plugin's path (a `.vst3` component), so saved choices load unchanged
  and a part needs nothing new. *(call.)*
- The host makes no objects for a plugin (`IHostApplication::
  createInstance` answers not implemented); plugins that message between
  their component and controller through host-made messages fall back to
  their own means or lose that messaging. *(call.)*
- Test Sine's VST3 entry has no view, so the view code (frame, resizes,
  Linux run loop) is exercised only by real plugins, as CLAP's embedded
  views are.
- The plugin list keeps its format-blind entries; the Sound settings
  title names both formats.

## 7.2 Score (`fk-model`, `fk-app`)

- **R55** A Score view shows one channel of the loaded MIDI song as
  standard notation: a treble staff, a bass staff, or both joined when
  the channel's range needs it; clefs, key and time signatures from the
  song (key estimated from its notes when it has none); notes quantised
  to the nearest of sixteenths and eighth-note triplets *(call)*; rests,
  ties across bar lines and beats, accidentals by the key, beams per
  beat, chords stacked.
- **R56** The channel is chosen in the view; by default the melody: the
  channel the lyrics come from when the song has lyrics, else the
  non-drum channel with the highest average pitch among channels with
  notes in at least a quarter of the bars *(call)*.
- **R57** While the song plays, the current bar is highlighted and the
  view keeps it on screen, a line of bars at a time, turning before the
  last bar of a line ends. Stopped, the view scrolls freely and a click
  on a bar moves the song there.
- **R58** A Live staff shows what the player plays: the keyboard parts'
  notes on a grand staff split at middle C, the recognised chord's name
  above, held notes as they sound, the last `score.live_bars` bars
  (default 4) scrolling past in time with the tempo (or a free scroll of
  one bar per two seconds when nothing is playing).
- Notation is a pure function in `fk-model` (`score`: from timed notes,
  meter, key and quantum to bars of positioned symbols), tested symbol
  by symbol; the UI only draws it, with a notation font (SMuFL, under the
  SIL Open Font Licence) bundled with the app.

### As built (plan 7.2)

- The notation font is Noto Music (SIL OFL 1.1), which draws the
  Unicode musical symbols rather than SMuFL's private code points: it is
  small (124 KB), covers every glyph the score uses, and its staff space
  is a quarter of its em. *(call.)*
- Quantising picks, per quarter-long window of each bar, the straight or
  the triplet grid of `score.quantum`, whichever moves the notes there
  less. The quanta's triplets: eighth-note triplets for `Eighth` and
  `Sixteenth`, sixteenth-note triplets for `ThirtySecond`. *(call.)*
- Staff choice: treble when no note is under A3, bass when none is over
  E4, else grand. *(call.)*
- `score.show_song` and `score.show_live` keep the two views shown
  across starts; `score.quantum` and `score.live_bars` are in Interface
  settings.
- The live staff is written in C with no key signature, and its time
  runs on the interface's clock from the telemetry's held keys (its
  bars do not line up with the style's bars). *(call.)*
- The score writes at most `score.max_bars` bars (a damaged file's
  length cannot make it build millions); past them the view says so and
  logs it. *(review fix.)*
- Paused counts as stopped for R57: the view scrolls freely and a
  click on a bar seeks. *(call.)*

## 7.3 Arpeggiator and drawbar organ (`fk-model`, `fk-synth`, `fk-engine`, `fk-app`)

- **R59 Drawbar organ.** A built-in instrument a keyboard part can play
  instead of a sampler sound or a plugin:
  - nine drawbars (16′, 5⅓′, 8′, 4′, 2⅔′, 2′, 1⅗′, 1⅓′, 1′), 0–8 each;
  - percussion on/off, second or third harmonic, fast or slow decay,
    soft or normal, on the first note of a legato phrase only;
  - key click (0–100 %), vibrato and chorus (off, three depths each);
  - tone generation by additive sines with the top octave folded back,
    note on and off without an envelope beyond a short anti-click ramp;
  - it pairs with the rotary insert of Phase 4.
  The drawbars are kept with the part (registrations), and nine MIDI
  controllers can be bound to them (`ControlAction` gains continuous
  targets for drawbars).
- **R60 Arpeggiator.** On the right-hand parts (Right 1–3), off by
  default and switched like a part:
  - patterns: up, down, up-down, down-up, as played, random, chord
    (all notes repeated);
  - rate: 1/4 to 1/32 with triplets, following the tempo (the style's,
    the song's or the internal one);
  - range 1–4 octaves, gate 10–100 %, swing 0–75 %, latch (the
    pattern keeps playing after the keys are released, until new keys
    or a stop);
  - velocity as played or fixed.
  Its step logic is a pure, allocation-free function in `fk-model`; its
  held-note set is sized from `arpeggiator.max_notes`.
- Both switch off at every start except as recalled by a registration
  (rule 10 holds: a latched pattern never resumes by itself).

### As built (plan 7.3)

- `fk_model::organ` holds `OrganSettings` (drawbars, `Percussion`,
  `click`, `Scanner`), `FOOTAGES`, `FOOTAGE_RATIOS` and `drawbar_gain`
  (3 dB a step). `fk_model::arpeggio` holds `ArpSettings`, `ArpPattern`,
  `ArpRate` and `Arp`, which takes key presses and releases and is
  advanced by a number of steps, giving each note on and off with its
  time; its random pattern is a fixed xorshift sequence.
  `PartSettings` gains `organ: Option<OrganSettings>` and
  `arp: ArpSettings` (missing in older files: none and off).
- `fk_synth::organ::Organ` renders one part's organ: nine sines per key
  (pitches above 5.9 kHz fold down by octaves), a 3 ms ramp at key down
  and up, a 1 ms noise burst for the click, percussion struck when no
  other key is down and decaying over 0.3 s or 1.5 s, and a 6.9 Hz swept
  delay line for vibrato (wet only) or chorus (wet and dry).
  `Synth::set_organ(channel, settings)` gives a part's channel its organ:
  the channel's notes go there, its sampler voices fade, and the organ
  renders at the channel's volume, pan and sends, or into its insert.
- The render's `Keyboard` keeps an `Arp` per right-hand part. A key on a
  part with its arpeggiator on goes to the arpeggiator instead of
  sounding, and its release follows it there even if the arpeggiator was
  switched since; an arpeggiated Right 1 takes no harmony or echo. Each
  pass steps the arpeggiators at the song's tempo while it plays, else
  the style's, and plays their notes at the pass's first frame, as the
  echo does; a note-off due in the pass its note starts in waits for the
  next pass. Panic and switching the arpeggiator off end its notes.
- The conductor keeps the parts' organs and arpeggiators (snapshot
  `organs`, `arps`), captures and recalls them with the Sounds group, and
  starts with both off (since R74, as they were left). `ControlAction::Drawbar(n)` is continuous: a
  binding to it sends `ControlEvent::Value` with every controller value,
  rounded to 0–8 on every part playing the organ.
- The parts band shows an **ARP** button on Right 1 and Right 2; the
  sound picker lists the drawbar organ first, and the sound button of a
  part playing it opens its drawbar panel (with a way back to the picker).

## 7.4 Style editor: recording, combining and saving (`fk-style`, `fk-engine`, `fk-app`)

- **R61** A Style editor screen opens a new style (empty, with a tempo,
  meter and section lengths) or a copy of a loaded one. The original file
  is never written unless the player saves over it explicitly.
- **R62** Recording: choose a section and a part (the eight accompaniment
  parts: two rhythm, bass, two chord, pad, two phrase); the section loops
  with a click (count-in of one bar), the keyboard plays the part's
  sound, and what is played is recorded in the part's source chord
  (default C major seventh, editable), quantised on input to
  `editor.quantise` (default sixteenths, or off), replacing or adding to
  the part. Drum parts take every key.
- **R63** Combining: copy a part, or a whole section, from another
  style's section into the edited one; delete a part or a section; set
  section lengths in bars.
- **R64** Per part: sound (bank and program), volume, pan, reverb and
  chorus send, in the style's setup.
- **R65** Saving writes a style file (a Standard MIDI File with the
  section markers and the generation-2 marker, then the chord-table
  chunk; other chunks of a copied style are kept). `fk-style` gains the
  writer; reading back what it wrote gives the same `Style`
  (round-trip tested, and fuzzed with the parser).

### As built (plan 7.4)

- `fk_style::write_style` writes a style back (format 0, the setup under
  `SInt`, a marker per section on a bar line, then `CASM` and the file's
  other chunks, kept in `Style::extra_chunks`); the style corpus reads
  back unchanged and the style fuzz target checks the round trip.
- `fk_style::edit` holds the edits as pure functions (R61–R64);
  `RawChordTable::encode` writes a generation-2 record. A new style
  starts with drum kits on the rhythm parts and General MIDI sounds on
  the others, so its click and drums sound as drums.
- The conductor owns the editor (`Command::EditorNew`, `EditorCopy`,
  `EditorClose`, `Editor(EditorEdit)`, `EditorOpenSource`,
  `EditorRecord`, `EditorSave`; snapshot `editor`). Recording plays the
  section alone as a looping Main A after the count-in as Intro A, with
  a click on every beat while it loops too (on Rhythm 2, or Rhythm 1
  while Rhythm 2 records); the whole keyboard plays the part. Notes snap
  to `editor.quantise` (any of nine grids or off) at start and end; one
  held over the loop's end ends with the section.
- Saving writes a temporary file beside the target and renames it into
  place; Save on a new style or a copy asks for a file first.
- The screen is a view of its own, opened from a pencil button in the
  top bar.

## 7.5 Style editor: notes and rules (`fk-style`, `fk-model`, `fk-app`)

- **R66** A grid editor (piano roll; drum lanes for drum parts) for one
  section and part: add, delete, move, lengthen and shorten notes, change
  velocity, select several, snap to the grid (off, 1/4 … 1/32, triplets),
  zoom, and hear the edit while it plays.
- **R67** Each part's transposition rules are editable with the main
  spec's terms: the source chord and root, how notes follow the chord
  (bypass, melody, chord, bass, melodic minor, harmonic minor), whether
  the root transposes or stays, the high key, the note range, and
  retriggering on a chord change. The section plays with the edited
  rules at once.
- **R68** Undo and redo cover every editor change since the editor
  opened.

### As built (plan 7.5)

- `fk_style::edit` gains `set_part_notes`, `part_rules` and `set_rules`;
  a section whose rules change gets a chord table of its own.
- The editor keeps the style before each change, up to
  `editor.undo_steps`; undo and redo cover notes, rules, sounds,
  sections, copies and recordings (a recording is one step).
- Hearing edits (R66, R67): **Play** loops the chosen section on its own
  with the keyboard playing as usual, starting on a C major seventh;
  each change while it plays swaps the style in at once
  (`RenderCommand::ReplaceStyle`), from the position reached, ending
  the notes that were sounding.
- The grid snaps moves and new notes to `editor.quantise` (a sixteenth
  when off); a gesture sends the part's whole note list. Drum lanes are
  labelled with the General MIDI percussion names.
- The rules panel edits the middle range and each range's root rule,
  note table (the guitar tables under the guitar rule), bass note, high
  key, note range and chord-change rule; note and chord mutes are kept
  as read.

## Configuration

| Field | Default | Range |
|---|---|---|
| `score.live_bars` | 4 | 1..=16 |
| `score.quantum` | `Sixteenth` | `Eighth`, `Sixteenth`, `ThirtySecond` (each with its triplets) |
| `score.max_bars` | 5000 | 100..=100 000 |
| `score.show_song`, `score.show_live` | `false` | (whether the views are shown) |
| `arpeggiator.max_notes` | 16 | 4..=64 |
| `editor.quantise` | `Sixteenth` | off, 1/4 … 1/32, triplets |
| `editor.undo_steps` | 200 | 10..=10000 |
| `editor.count_in_bars` | 1 | 0..=4 |

The arpeggiator's and the organ's settings are part settings (kept by
registrations), not configuration.

## Plans

1. **7.1 VST3 instruments**: R51–R54.
2. **7.2 Score**: R55–R58.
3. **7.3 Drawbar organ and arpeggiator**: R59–R60.
4. **7.4 Style editor: recording, combining, saving**: R61–R65.
5. **7.5 Style editor: notes and rules**: R66–R68.

## Testing

- VST3: the test plugin's VST3 entry scanned, played (a sine at the
  expected pitch through the link), its state saved and restored, and a
  crash costing only its part — on all three systems in CI.
- Score: notation from synthetic note lists (each rule: quantum, ties,
  rests, accidentals, staff choice, beams), the melody guess, the line
  turning; a UI test that the view follows the song.
- Organ: spectrum of one key for each drawbar, percussion's decay and
  retrigger rule, foldback, no allocation in the render.
- Arpeggiator: one test per pattern and option against the tempo grid,
  latch, release, no allocation.
- Editor: the writer's round trip on generated styles and on every style
  of the opt-in corpus (the written style parses to the same model and
  plays the same events), recording with quantise and source chord,
  copy between styles, rules edited and heard, undo and redo.

## What is left to the builder

The editor's layout, the drawing of the score, the organ's exact tone
(within R59), and the names of the views follow the existing UI's
patterns.
