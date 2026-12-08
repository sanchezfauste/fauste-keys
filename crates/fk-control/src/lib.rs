//! Control input (spec §4.6): MIDI input ports, the hub every port feeds
//! (bindings, pedals as switches, learn, forwarding to the render), and
//! the port service that opens, watches and reopens ports.
#![deny(clippy::indexing_slicing)]

pub mod input;

pub use input::{InputHub, Sink};
