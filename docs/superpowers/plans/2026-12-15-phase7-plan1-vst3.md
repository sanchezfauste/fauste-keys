# VST3 Instruments Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** A keyboard part plays a VST3 instrument exactly as it plays a CLAP one.

**Architecture:** The helper process gains a `vst3` module beside `clap`, with the same `Instance`/`Processor` surface; an `Instrument` enum picks one by the plugin path (a path with a `.vst3` component is VST3). The link, the client, the engine and the UI stay format-blind.

**Tech Stack:** Rust, `vst3` 0.3 bindings (MIT OR Apache-2.0), `libloading`, `core-foundation` on macOS for the bundle reference.

**Spec:** `docs/superpowers/specs/2026-12-15-phase7-advanced-design.md` §7.1 (R51–R54).

## Global Constraints

- `unsafe` only in `fk-plugins` and `test-sine`, each with `#[allow(unsafe_code)]` and `// SAFETY:`.
- The helper's audio thread does not allocate per block (events, parameter changes and buffers preallocated).
- A VST3 plugin is stored by its bundle path (or the single-file module on Windows); the module inside is found by the helper.

## Review Focus

- A bundle with no module for this system's architecture.
- A plugin whose controller is a separate class, and one whose component is also the controller.
- A plugin whose `process` is called before `setProcessing(true)` would fail.
- State of a plugin that writes nothing for the controller.
- A plugin with an event bus count of zero (no notes accepted).

### Task 1: Test Sine as a VST3 module
`test-sine` exports `GetPluginFactory` (and the per-system entry and exit) with one "Audio Module Class" ("Instrument" sub-category through `IPluginFactory2`) whose component is its own controller: a sine per key, the misbehaving keys 1–4 as for CLAP, a one-byte state, no view. `testing::vst3_bundle(dir)` lays the built library out as a `.vst3` bundle for this system.

### Task 2: `fk_plugins::vst3`
`scan_file(bundle)`, `Instance::load(bundle, id, rate, block)` (module entry, factory, component, controller, connection points, buses, `setupProcessing`, `setActive`), `processor()` (`setProcessing` on the first block; notes as events; controllers, pitch bend and pressure through `IMidiMapping`), `save_state`/`load_state` (component and controller in one container), views (`createView`, platform type, `IPlugFrame`, `IRunLoop` on Linux). Tests `vst3::*`: scan, sine pitch and level, state round trip, a plugin without a view.

### Task 3: Helper, client and folders
`plugin::Instrument` (CLAP or VST3, by path) in the helper; `client::system_folders` adds the VST3 folders, `find_plugin_files` takes `.vst3` bundles. Tests `host::vst3_*`: a folder scan finds the bundle, a part plays it through the helper, a crash costs only the part, state through the protocol. Docs: user guide, architecture, spec as built.
