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

impl VelocityCurve {
    /// Maps a played velocity. 0 (a note-off) stays 0; every other input
    /// gives 1..=127.
    pub fn apply(&self, velocity: u8) -> u8 {
        if velocity == 0 {
            return 0;
        }
        let v = velocity.min(127);
        let out = match self {
            Self::Normal => v,
            Self::Soft => power(v, 0.6),
            Self::Hard => power(v, 1.6),
            Self::Fixed(f) => *f,
            Self::Table(t) => t.get(usize::from(v)).copied().unwrap_or(v),
        };
        out.clamp(1, 127)
    }
}

fn power(v: u8, exponent: f32) -> u8 {
    let x = f32::from(v) / 127.0;
    (127.0 * x.powf(exponent)).round() as u8
}
