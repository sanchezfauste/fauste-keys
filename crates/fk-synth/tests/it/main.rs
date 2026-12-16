//! Integration tests of `fk-synth` (one binary per crate).

// Every test binary checks allocations inside `assert_no_alloc` blocks.
// Release builds (the opt-in corpus runs) leave the check out: the
// default feature `disable_release` of `assert_no_alloc` removes it there.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod channel;
mod decode;
mod dsp;
mod fx;
mod instrument;
mod mic;
mod organ;
mod sf2_corpus;
mod sf2_load;
mod sf2_read;
mod sfz_corpus;
mod sfz_load;
mod sfz_parse;
mod stream;
mod support;
mod synth;
mod voice;
