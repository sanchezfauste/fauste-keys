//! The insert effect of a keyboard part: one effect on the part's own
//! signal before the shared reverb and chorus.

use serde::{Deserialize, Serialize};

/// The effect an insert runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InsertKind {
    /// No effect: the part plays as before.
    #[default]
    None,
    /// Rotating-speaker simulation (a horn and a drum, slow or fast).
    Rotary,
    /// Guitar-amplifier simulation: preamp, tone stack, cabinet.
    Amp,
    /// Echo with feedback, optionally ping-pong.
    Delay,
    /// Overdrive or hard clipping with a tone control.
    Distortion,
    /// A swept chain of all-pass stages.
    Phaser,
}

/// One insert's settings. Parameters are 0–1; their meaning depends on
/// the kind (see [`InsertSettings::for_kind`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertSettings {
    pub kind: InsertKind,
    /// Rotary: drive, horn/drum balance, depth. Amp: drive, bass, treble,
    /// level. Delay: time (10–2000 ms, exponential), feedback, ping-pong
    /// (≥ 0.5), tone. Distortion: drive, tone, level, hard (≥ 0.5).
    /// Phaser: rate, depth, feedback, 8 stages (≥ 0.5, else 4).
    pub params: [f32; 4],
    /// Wet share of the output, 0–1.
    pub mix: f32,
}

impl Default for InsertSettings {
    fn default() -> Self {
        Self::for_kind(InsertKind::None)
    }
}

impl InsertSettings {
    /// The defaults of `kind`.
    pub fn for_kind(kind: InsertKind) -> InsertSettings {
        let (params, mix) = match kind {
            InsertKind::None => ([0.0; 4], 0.0),
            InsertKind::Rotary => ([0.2, 0.5, 0.7, 0.0], 1.0),
            InsertKind::Amp => ([0.5, 0.5, 0.5, 0.7], 1.0),
            InsertKind::Delay => ([0.15, 0.35, 0.0, 0.7], 0.3),
            InsertKind::Distortion => ([0.6, 0.5, 0.6, 0.0], 1.0),
            InsertKind::Phaser => ([0.2, 0.7, 0.4, 0.0], 0.5),
        };
        InsertSettings { kind, params, mix }
    }

    /// Brings every value into 0–1; a value that is not a number takes
    /// the kind's default. Returns whether anything changed.
    pub fn sanitize(&mut self) -> bool {
        let d = Self::for_kind(self.kind);
        let mut changed = false;
        let fix = |x: &mut f32, default: f32, changed: &mut bool| {
            let v = if x.is_finite() {
                x.clamp(0.0, 1.0)
            } else {
                default
            };
            if v.to_bits() != x.to_bits() {
                *changed = true;
            }
            *x = v;
        };
        for (x, def) in self.params.iter_mut().zip(d.params) {
            fix(x, def, &mut changed);
        }
        fix(&mut self.mix, d.mix, &mut changed);
        changed
    }
}

/// How many of `kind`'s parameters mean something.
pub fn param_count(kind: InsertKind) -> usize {
    match kind {
        InsertKind::None => 0,
        InsertKind::Rotary => 3,
        InsertKind::Amp | InsertKind::Delay | InsertKind::Distortion | InsertKind::Phaser => 4,
    }
}
