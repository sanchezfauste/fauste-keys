//! Integration tests of `fk-model` (one binary per crate).

// Every test binary checks allocations inside `assert_no_alloc` blocks.
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

mod arpeggio;
mod chord;
mod chord_loop;
mod chord_timing;
mod config;
mod control;
mod harmony;
mod insert;
mod mixer;
mod organ;
mod pads;
mod recognize;
mod registration;
mod score;
mod section;
mod setlist;
mod soundmap;
mod transport;
mod transpose;
mod zones;
