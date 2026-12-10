# Style presets Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Offer the four keyboard setups a style file carries (`OTSc`) as buttons and a bindable action.

**Spec:** `docs/superpowers/specs/2026-12-10-phase5-musicality-design.md` §5.2.

## Global Constraints

- Parsing is total (rule 9); the style fuzz target covers it through `parse_style`.
- No preset is applied when a style loads.
- Strings in en-US and es-ES.

## Review Focus

- A truncated or junk `OTSc` chunk must give no presets and no panic.
- Running status and system exclusive inside a preset track.
- A preset on a part playing a plugin.
- Pressing a preset the style lacks.

### Task 1: Parser (`fk-style`)
`parse_presets(bytes) -> Vec<StylePreset>`, `StylePreset { parts: [Option<PresetPart>; 4] }`, `PresetPart { bank, program, volume, pan, reverb, chorus }`; `Style::presets`. Tests `presets::*`; the corpus report counts styles with presets.

### Task 2: Conductor (`fk-model`, `fk-engine`)
`ControlAction::StylePreset(u8)`, `Conductor::apply_preset`, `Sources::choice`, `StyleInfo::presets`. Tests `presets::*` in `fk-engine`.

### Task 3: Interface and docs (`fk-app`)
PRESET 1–4 buttons after the endings, the action in the bindings list, `action-style-preset` and `section-group-preset` strings, user guide and architecture. Test `style_presets_offer_what_the_style_has`.
