//! Integration tests of `fk-model` (one binary per crate).

// Every test binary checks allocations inside `assert_no_alloc` blocks.
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod chord;
mod config;
mod recognize;
mod section;
mod transport;
mod zones;
