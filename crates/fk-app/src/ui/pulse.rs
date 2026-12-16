//! The beat the panel's lamps blink with, as an arranger's lamps do: the
//! style's own beats while it plays, and its tempo while it waits.

/// The tempo the lamps blink at before a style gives one, BPM.
const DEFAULT_BPM: f64 = 120.0;

/// Where the lamps are within the beat, kept between frames.
#[derive(Default)]
pub struct Pulse {
    /// The bar and beat last seen, and when that beat began.
    beat: Option<(u32, u32, f64)>,
}

impl Pulse {
    /// The phase within the beat at `now` (seconds), in [0, 1). Playing
    /// (`bar` and `beat` from 1), it restarts at each new beat and waits at
    /// the end of a beat that comes late; stopped (both 0), it runs on
    /// the clock at `tempo` (BPM × 100).
    pub fn update(&mut self, now: f64, bar: u32, beat: u32, tempo: u32) -> f32 {
        let bpm = if tempo == 0 {
            DEFAULT_BPM
        } else {
            f64::from(tempo) / 100.0
        };
        let per_beat = 60.0 / bpm;
        if bar == 0 || beat == 0 {
            self.beat = None;
            return ((now / per_beat).fract()) as f32;
        }
        let began = match self.beat {
            Some((b, n, at)) if b == bar && n == beat => at,
            _ => {
                self.beat = Some((bar, beat, now));
                now
            }
        };
        (((now - began) / per_beat).clamp(0.0, 0.999)) as f32
    }

    /// Whether the style plays the first beat of a bar.
    pub fn downbeat(&self) -> bool {
        self.beat.is_some_and(|(_, beat, _)| beat == 1)
    }
}

/// Whether a blinking lamp is lit at `phase`: the first half of each beat.
pub fn lamp(phase: f32) -> bool {
    phase < 0.5
}
