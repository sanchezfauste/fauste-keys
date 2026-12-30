//! Integration tests of `fk-engine` (one binary per crate).

// Allocations inside `assert_no_alloc` blocks fail the test (debug builds).
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod arp;
mod audio;
mod bindings;
mod chord_loop;
mod chord_timing;
mod conductor;
mod editor;
mod keyboard;
mod loader;
mod mic;
mod midi_out;
mod mixer;
mod pad_files;
mod pads;
mod panel;
mod parts;
mod plugins;
mod presets;
mod recording;
mod registrations;
mod render;
mod score;
mod sequencer;
mod setlists;
mod song;
mod sounds;
mod stress;
mod support;
