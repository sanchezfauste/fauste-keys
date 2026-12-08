//! Integration tests of `fk-synth` (one binary per crate).

// Every test binary checks allocations inside `assert_no_alloc` blocks.
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod channel;
mod dsp;
mod instrument;
mod sf2_read;
mod support;
mod synth;
mod voice;
