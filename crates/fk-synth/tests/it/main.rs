//! Integration tests of `fk-synth` (one binary per crate).

// Every test binary checks allocations inside `assert_no_alloc` blocks.
// Release builds (the opt-in corpus runs) leave the check out: the
// workspace builds `assert_no_alloc` with `disable_release`.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod channel;
mod dsp;
mod instrument;
mod sf2_corpus;
mod sf2_load;
mod sf2_read;
mod support;
mod synth;
mod voice;
