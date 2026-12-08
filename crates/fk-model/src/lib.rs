//! Domain types, configuration and the pure, allocation-free arranger logic
//! of Fauste Keys (spec §3). No I/O, no threads.
#![deny(clippy::indexing_slicing)]
pub mod config;
pub mod touch;
