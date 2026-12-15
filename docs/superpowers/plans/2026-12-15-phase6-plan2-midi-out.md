# MIDI Output and Local Echo Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Any channel group can be sent to one MIDI output port, heard inside or not, and the keyboard input can be echoed there.

**Spec:** `docs/superpowers/specs/2026-12-11-phase6-record-connect-design.md` §6.2 (R44–R47).

## Global Constraints

- The render only pushes into a preallocated `rtrb` queue (`midi_out.queue`, 4096, 256..=65 536); a full queue drops and counts (`midi_out_dropped`).
- `midi_out.port` (none), `midi_out.groups` (`[Off; 3]`), `midi.local_echo` (false).
- Strings in en-US and es-ES.

## Review Focus

- A port unplugged and plugged in again while notes are held.
- A group switched to `Off` or `OutOnly` while notes sound.
- R31 moves without an attack on a routed group.
- Quitting with notes held on the module.
- The keyboard and a song both routed to one port.

### Task 1: Sender (`fk-control::output`)
`OutConnection`, `MidiOutSystem`, `MidiOut` (`new`, `step`, `spawn`, `control`), `MidiOutControl` (`set_port`, `ports`, `stop`), `MidirOutput`; `InputHub::set_echo`. Tests `output::*`, `input::r47_local_echo_forwards_what_reaches_the_render`.

### Task 2: Render routing
`MidiOutRoute`, `MidiOutConfig`, `RenderCommand::SetMidiOut`, `RenderHandle::midi_out`, `Output::set_routes`, out messages in `emit` and `shift`; the conductor sends the routes at start and on a change. Tests `midi_out::*`, `parts::r31_a_moved_note_goes_out_as_a_new_note`.

### Task 3: Session and interface
`Devices::midi_out`, the output thread in the session, the services thread following the port, local echo and the port list (`Command::SetOutPorts`, `AppSnapshot::out_ports`); Settings › MIDI. Tests `session::midi_output_lists_ports_echoes_the_keyboard_and_is_silenced_on_quit`, `ui_settings::midi_output_port_routes_and_local_echo`. User guide, spec as built.
