# Styles

Reading, writing, editing and playing style files.

## Style files

`parse_style` reads the first track with `parse_smf`. Each section runs
from its marker (`Main A`, `Fill In BA`, …) to the next marker or the end
of the track. Events before the first section go to `setup` (R33). Unknown
markers (`Triplet`, `Break AA`) and repeated ones drop their events with a
warning. Meta events inside sections are dropped; the first tempo and time
signature of the track are kept. After the track, the top-level chunks are
walked by their declared lengths. In about 4 % of real files the track's
declared length is off by a few bytes, so when the bytes at the declared
end are not a known chunk tag, `CASM` is searched for 8 bytes before to
16 bytes after that point. Inside `CASM`, every `CSEG` holds an `Sdec`
(the comma-separated sections it applies to) and the `Ctab` (generation 1)
or `Ctb2` (generation 2) records, each optionally followed by a 2-byte
`Cntt` (all of a group's `Cntt` records follow its last table; each belongs to the table of its source channel). Records keep their source channel (byte 0) and part name
(bytes 1–8) and their whole body.

`RawChordTable::decode` turns a record into `ChannelRules` (byte layout
from the community style-format guide, §4.6.3):

- **Shared part.** The destination part (byte 9; outside 9–16 the
  channel is dropped with `ChordTableDestination`), the note mute (bytes
  11–12, bit *i* = root pitch class *i*), the chord mute (bytes 13–17
  big-endian, bit *i* = `ChordType::ALL[i]`, the format's order), and the
  source chord (bytes 18–19).
- **`Ctab` (generation 1).** One set of NTR, NTT, high key, limits and
  RTR (bytes 20–25), used for every source note. NTT 3 ("bass") reads as
  melody with `bass_on`. A following `Cntt` replaces the NTT, in the
  generation-2 encoding.
- **`Ctb2` (generation 2).** The middle range's lowest and highest
  source note (bytes 20–21) and three sets, for the source notes below,
  inside and above it (bytes 22–39). Bit 7 of each NTT byte is "bass on",
  and NTR 2 is the guitar rule. Bytes 40–46 are unknown and ignored.
- **Fallbacks.** A value the guide does not define gets one: NTR becomes
  root transposition; NTT becomes melody, or bypass on the rhythm parts;
  RTR becomes pitch shift; a source type becomes CM7; pitch classes wrap
  mod 12. Each fallback warns once per style (`ChordTableValue`).
- **Routing.** Each section's `channels[source channel]` holds the first
  table of the groups whose `Sdec` names it. A channel those groups do
  not route is not played. A section no group names, or a style without
  `CASM`, uses `default_channels()`: channels 9–16 on their own parts,
  written in CM7, with each part role's usual rules.

On the reference collection, 1,606,805 of 1,612,543 records decode
without a fallback.

## Style editor

`fk_style::write_style` writes a `Style` back as a style file: format 0,
the tempo and time signature, the generation marker, the setup from tick
0 under `SInt` (a later `SInt` restarts it when a setup event goes back
in time), each section after its marker on a bar line, events up to and
including its last tick, then the `CASM` chunk (one `CSEG` per group of
sections sharing chord tables, each record as read) and the other chunks
of the file (`Style::extra_chunks`: presets, song records, unknown ones).
Parsing what it writes gives the same `Style` but its warnings; the
style corpus round trip and the style fuzz target check it.

`fk_style::edit` holds the edits, pure functions on an owned `Style`:
`new_style` (default chord tables, source chord C major seventh, and a
default setup: drum kits on the rhythm parts), `record` (replace or add,
notes ended inside the section, a note-off before a note-on at one
tick), `set_source_chord`, `copy_part`, `copy_section`, `delete_part`,
`delete_section`, `set_bars` (a shorter section drops what lay past its
end and ends the notes still sounding there), `part_setup` and
`set_part_setup` (bank, program, volume, pan, reverb, chorus at setup
tick 0), `part_notes` and `quantise`. A section whose chord table
changes gets a chord-table group of its own (`own_group`), and every
edit routes the sections again from the tables, so what plays is what
is saved.

In the engine, `editor::Editor` (owned by the conductor) keeps the
edited style, an optional source style and the recording; the snapshot
carries an `EditorView` rebuilt after each change. Every edit sends the
whole edited style to the render as a `LoadStyle`. Recording builds a
loop style (the target section alone as Main A, with a click on every
beat on Rhythm 2, or Rhythm 1 while Rhythm 2 records, and the count-in
as Intro A), holds the part's source chord, and sends
`RenderCommand::SetEditorTap(Some(part))`: the render then sends every
input note to that accompaniment part's channel instead of the keyboard
parts, and reports it as `RenderEvent::EditorNote { tick, msg }` with
the tick reached in the Main section and the number of times it came
round (`Sequencer::tick`; none during the count-in). `editor::Recording`
places them on an absolute timeline (lap × length + tick), snaps starts
and ends to `editor.quantise` there (a start snapped to the loop's end
is the next lap's downbeat), and ends a note held over the loop's end
with the section. A key-up the part does not hold (pressed before the
tap) goes to the keyboard parts. Stopping sends `SetEditorTap(None)`;
the render answers `RenderEvent::EditorTapEnded` with where playing
stopped, where held keys end, and the conductor then writes the notes
with `edit::record` and loads the edited style again. `copy_part` and
`copy_section` scale ticks to the edited style's division. While the
editor is open, `open_style` and previews are refused and a library
load already on its way arrives stale; no song opens while recording. Saving (`Command::EditorSave`) writes beside the target
and renames into place; a failure is the notice
`LoadError::StyleNotSaved`. The interface asks for the file on the
services thread (`ServiceRequest::EditorSaveAs`, `EditorOpenSource`).

Plan 7.5 adds `edit::set_part_notes`, `part_rules` and `set_rules`
(R66, R67) and `EditorEdit::{SetNotes, SetRules}`. `Editor` keeps the
style before each change in a bounded history (`editor.undo_steps`,
oldest dropped first; a new change clears the redo list; a recording is
one change; each step is kept as the bytes `write_style` gives, so it
takes about what the file takes), walked by `Command::EditorUndo` and
`EditorRedo` (R68). A stop that does not come from the editor (Start/Stop,
a pedal, a song) ends Play and loads the whole edited style again.
`Command::EditorPlay(Some(section))` loops the section as the loop
style without click or tap, with the C major seventh preview chord until
the player plays one; while it plays, every change reaches the render as
`RenderCommand::ReplaceStyle`: `Sequencer::replace` ends the sounding
notes, takes the new style at once (the old one to the garbage queue),
finds the playing section again, keeps the position and resumes from
the first event at or after it, and sends the setup again. The app's
note grid is `ui/grid.rs` (one `SetNotes` per gesture) and the rules
panel `ui/rules.rs`; the editor screen consumes Ctrl/Cmd+Z (undo),
Ctrl/Cmd+Shift+Z and Ctrl/Cmd+Y (redo) when no text field has the
keyboard.

## Style sequencer

The sequencer walks the playing section's events at
`tempo / 6000 · ticks_per_quarter / sample_rate` ticks per frame; an event
at tick *t* sounds at the first frame whose position reaches *t*. A bar
is `ticks_per_quarter · 4 · numerator / denominator` ticks, and a section
plays its written length rounded to whole bars, at least one; events past
that length are not played. Tempo changes keep the tick position (R24).

At each bar line the transport decides (`Transport::bar_line`): continue,
switch to another section (sounding notes are released and the new
section starts at tick 0 on that frame), or stop. A transport action
from a command or a key applies at once: `Start` plays from tick 0,
`Enter` (an early fill, R20) starts at the bar fraction and skips the
events before it, `Stop` releases everything. A style loaded while
running is queued and takes over at the next bar-line section change or
stop (an early fill still plays from the style that is playing). A
transpose change moves the chord the accompaniment follows (R25).

Each accompaniment part keeps a table of `tuning.sounding_notes_per_part`
sounding notes, each with its source channel, the key the style wrote, the
key that plays, the velocity and its age. A full table releases its oldest note.
Stop, section changes, a part's mute (R26) and accompaniment off (R2b)
release from it. A style note-off releases the note of the same source
channel and key, at the key it plays; for a note still held back it sets
the length it will have when it plays (R82).

- **Routing.** An event on source channel *c* follows the playing
  section's `channels[c]`. Its notes play on that table's part, and its
  other messages go to that part's channel. An unrouted channel counts as
  a foreign channel event.
- **Rhythm parts** (destination channels 9 and 10) play as written and
  without a chord. The other parts play only with accompaniment on and a
  chord, at `transpose_note`'s key; a `None` drops the note. A note-on
  whose chord table mutes the current chord does not play (R29).
- **Chord changes (R29, R31, R81–R83).** The render calls `Sequencer::chord_changed`
  whenever it reports a new chord. Every sounding note is then released,
  kept, shifted or struck again as its table's mutes and `retrigger` say;
  when the hand changed the chord, a note that attacked at most
  `arranger.late_chord_ms` before its first key follows `correct` instead
  (R83). While a chord is being read, the transposed notes due are held
  back, two chord windows at most (R82).
  A shift goes through `Output::shift`, which maps both keys through the
  channel's sound-map transpose, moves the synth voice
  (`Synth::shift_note`) and logs a note-off of the old key with
  `shifted_to` set.
- **Setup (R33).** The style's setup bar (controllers, banks and programs)
  reaches the accompaniment channels when the style loads (or takes over)
  and at every start. Each source channel goes to the part of the first
  section that routes it (channels 9–16 without one keep their part).
  Notes in the setup bar are skipped; SysEx is counted, not applied.
