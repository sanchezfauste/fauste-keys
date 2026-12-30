//! Domain types, configuration and the pure, allocation-free arranger logic
//! of Fauste Keys (spec §3). No I/O, no threads.
#![deny(clippy::indexing_slicing)]
pub mod arpeggio;
pub mod chord;
pub mod chord_loop;
pub mod config;
pub mod control;
pub mod harmony;
pub mod insert;
pub mod mixer;
pub mod note;
pub mod organ;
pub mod pads;
pub mod panel;
pub mod recognize;
pub mod registration;
pub mod score;
pub mod section;
pub mod setlist;
pub mod soundmap;
pub mod tap;
pub mod touch;
pub mod transport;
pub mod transpose;
pub mod zones;
