//! Touch response: how the incoming key velocity is mapped before routing
//! (spec §3.2 R5).

use serde::{Deserialize, Serialize};

/// Number of entries of a user touch table: one per MIDI velocity.
pub const TABLE_LEN: usize = 128;

/// A velocity curve.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum VelocityCurve {
    /// Louder for a light touch: `127 · (v / 127)^0.6`.
    Soft,
    /// The velocity as played.
    #[default]
    Normal,
    /// Needs a firmer touch: `127 · (v / 127)^1.6`.
    Hard,
    /// Every note at this velocity (1..=127).
    Fixed(u8),
    /// A user table of exactly 128 entries, indexed by the played velocity.
    /// Built off the audio thread; the render only reads it.
    Table(Vec<u8>),
}
