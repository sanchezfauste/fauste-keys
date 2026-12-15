//! Control input (spec §4.6): MIDI input ports, the hub every port feeds
//! (bindings, pedals as switches, learn, forwarding to the render), and
//! the port service that opens, watches and reopens ports.
#![deny(clippy::indexing_slicing)]

pub mod input;
mod midir_system;
pub mod output;
pub mod ports;

pub use input::{InputHub, Sink};
pub use midir_system::{MidirOutput, MidirSystem};
pub use ports::{MidiSystem, PortConnection, PortId, Ports};
