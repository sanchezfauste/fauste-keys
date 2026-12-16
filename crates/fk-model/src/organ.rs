//! The drawbar organ's settings (Phase 7 design §7.3, R59), kept with a
//! keyboard part. The tone itself is `fk_synth::organ`.

use serde::{Deserialize, Serialize};

/// The drawbars' footages, low to high, as written on them.
pub const FOOTAGES: [&str; 9] = ["16′", "5⅓′", "8′", "4′", "2⅔′", "2′", "1⅗′", "1⅓′", "1′"];

/// Each drawbar's pitch over the key's.
pub const FOOTAGE_RATIOS: [f32; 9] = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];

/// A drawbar's highest setting.
pub const DRAWBAR_MAX: u8 = 8;

/// A drawbar's gain: 0 is silent, each step below 8 is 3 dB softer.
pub fn drawbar_gain(level: u8) -> f32 {
    if level == 0 {
        return 0.0;
    }
    let below = f32::from(DRAWBAR_MAX.saturating_sub(level));
    10f32.powf(-3.0 * below / 20.0)
}

/// The percussion's pitch: the second or the third harmonic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Harmonic {
    #[default]
    Second,
    Third,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decay {
    #[default]
    Fast,
    Slow,
}

/// A short tone struck with the first note of a legato phrase.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Percussion {
    pub on: bool,
    pub harmonic: Harmonic,
    pub decay: Decay,
    pub soft: bool,
}

/// Vibrato or chorus, each at one of three depths (1..=3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scanner {
    #[default]
    Off,
    Vibrato(u8),
    Chorus(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrganSettings {
    /// 16′ to 1′, 0..=8 each.
    pub drawbars: [u8; 9],
    pub percussion: Percussion,
    /// Key click, 0..=100 %.
    pub click: u8,
    pub scanner: Scanner,
}

impl Default for OrganSettings {
    /// The first three drawbars out: a full, plain tone.
    fn default() -> Self {
        Self {
            drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
            percussion: Percussion::default(),
            click: 30,
            scanner: Scanner::Off,
        }
    }
}

impl OrganSettings {
    /// Brings every value into its range.
    pub fn sanitize(&mut self) {
        for d in &mut self.drawbars {
            *d = (*d).min(DRAWBAR_MAX);
        }
        self.click = self.click.min(100);
        self.scanner = match self.scanner {
            Scanner::Vibrato(d) => Scanner::Vibrato(d.clamp(1, 3)),
            Scanner::Chorus(d) => Scanner::Chorus(d.clamp(1, 3)),
            Scanner::Off => Scanner::Off,
        };
    }
}
