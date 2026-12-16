# Drawbar Organ and Arpeggiator Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** A built-in drawbar organ a keyboard part can play, and an arpeggiator on the right-hand parts.

**Architecture:** Both are part settings in `fk-model` (`PartSettings::organ: Option<OrganSettings>`, `PartSettings::arp: ArpSettings`), kept by registrations and held by the conductor (never in the configuration: off at every start). The organ is an engine of the synth per keyboard channel, beside the insert slots, so its audio takes the channel's levels and the part's insert (the rotary); its notes go to it instead of the sampler voices. The arpeggiator's step logic is a pure, allocation-free `fk_model::arpeggio::Arp` the render's keyboard feeds with the held keys and steps once per pass at the tempo in force (the song's while it plays, else the style's).

**Spec:** `docs/superpowers/specs/2026-12-15-phase7-advanced-design.md` §7.3 (R59–R60).

## Global Constraints

- `arpeggiator.max_notes` 16 (4..=64) sizes the held set; nothing in the render allocates.
- Drawbars 0–8; footages 16′ 5⅓′ 8′ 4′ 2⅔′ 2′ 1⅗′ 1⅓′ 1′ (ratios 0.5, 1.5, 1, 2, 3, 4, 5, 6, 8 of the key).
- Arpeggiator rates 1/4 … 1/32 with triplets; range 1–4 octaves; gate 10–100 %; swing 0–75 %.
- Strings in en-US and es-ES; docs updated.

## Review Focus

- A latched pattern across a registration recall, Panic, the part switched off and the arpeggiator switched off: no stuck notes.
- Tempo changes and a song starting or stopping while a pattern runs.
- More keys held than `arpeggiator.max_notes`.
- The organ switched on or off while keys are held, and with the rotary insert.
- Nine full drawbars on many keys at once: no clipping beyond the sampler's own levels, and no denormals or NaN.

### Task 1: Model (`fk-model`)
`organ` (`OrganSettings`, `Percussion`, `Harmonic`, `Decay`, `Scanner`, `FOOTAGE_RATIOS`, `drawbar_gain`), `arpeggio` (`ArpSettings`, `ArpPattern`, `ArpRate`, `Arp`), `PartSettings::{organ, arp}`, `ControlAction::Drawbar(u8)` (continuous), `ControlEvent::Value`, `arpeggiator.max_notes`. One test per pattern and option (`r60_…`).

### Task 2: Organ (`fk-synth`)
`organ::Organ` (additive sines with foldback, anti-click ramp, key click, percussion on the first note of a legato phrase, vibrato and chorus by a modulated delay), `Synth::set_organ`. Tests (`r59_…`): spectrum per drawbar, foldback, percussion decay and retrigger, no allocation.

### Task 3: Engine (`fk-engine`, `fk-control`)
`RenderCommand::{SetOrgan, SetArp}`, the keyboard's arpeggiators, the conductor's part state, registrations, the snapshot, the drawbar controllers. Tests through the render and the conductor.

### Task 4: Interface (`fk-app`)
The part's sound picker offers the organ; an organ panel (drawbars and switches) and an arpeggiator panel per right-hand part; the drawbar actions in Controls. UI tests; user guide, architecture, spec as built.
