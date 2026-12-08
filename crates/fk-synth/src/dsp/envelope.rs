//! DAHDSR envelope: linear attack; decay and release linear in dB at
//! 96 dB per their time (the SoundFont convention).

use crate::dsp::SILENCE;
use crate::instrument::Envelope;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Delay,
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
    Done,
}

/// A running envelope.
#[derive(Clone, Copy, Debug)]
pub struct EnvelopeState {
    stage: Stage,
    level: f32,
    /// Frames left in the current timed stage.
    left: u32,
    attack: u32,
    hold: u32,
    /// Per-frame factor of the decay.
    decay_factor: f32,
    sustain: f32,
    release_secs: f32,
    release_factor: f32,
    rate: f32,
}

fn frames(secs: f32, rate: f32) -> u32 {
    let f = (secs.max(0.0) * rate).round();
    if f.is_finite() {
        f.min(u32::MAX as f32) as u32
    } else {
        0
    }
}

/// The per-frame factor of a 96 dB fall over `secs`.
fn fall_factor(secs: f32, rate: f32) -> f32 {
    let n = secs * rate;
    if n.is_finite() && n >= 1.0 {
        10f32.powf(-96.0 / (20.0 * n))
    } else {
        0.0
    }
}

impl EnvelopeState {
    pub fn new(e: &Envelope, rate: f32) -> EnvelopeState {
        let mut s = EnvelopeState {
            stage: Stage::Delay,
            level: 0.0,
            left: frames(e.delay, rate),
            attack: frames(e.attack, rate),
            hold: frames(e.hold, rate),
            decay_factor: fall_factor(e.decay, rate),
            sustain: if e.sustain.is_finite() {
                e.sustain.clamp(0.0, 1.0)
            } else {
                1.0
            },
            release_secs: if e.release.is_finite() {
                e.release.max(0.0)
            } else {
                0.0
            },
            release_factor: 0.0,
            rate,
        };
        s.skip_empty();
        s
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn finished(&self) -> bool {
        self.stage == Stage::Done
    }

    /// Moves past stages of zero length.
    fn skip_empty(&mut self) {
        loop {
            match self.stage {
                Stage::Delay if self.left == 0 => {
                    self.stage = Stage::Attack;
                    self.left = self.attack;
                }
                Stage::Attack if self.left == 0 => {
                    self.level = 1.0;
                    self.stage = Stage::Hold;
                    self.left = self.hold;
                }
                Stage::Hold if self.left == 0 => {
                    self.stage = Stage::Decay;
                    if self.decay_factor == 0.0 {
                        self.level = self.sustain;
                        self.stage = if self.sustain <= SILENCE {
                            Stage::Done
                        } else {
                            Stage::Sustain
                        };
                    }
                }
                _ => return,
            }
        }
    }

    /// The level of the next frame.
    #[inline]
    pub fn tick(&mut self) -> f32 {
        match self.stage {
            Stage::Delay => {
                self.left -= 1;
                self.skip_empty();
                0.0
            }
            Stage::Attack => {
                let done = self.attack - self.left + 1;
                self.level = done as f32 / self.attack.max(1) as f32;
                self.left -= 1;
                let out = self.level;
                self.skip_empty();
                out
            }
            Stage::Hold => {
                self.left -= 1;
                self.skip_empty();
                1.0
            }
            Stage::Decay => {
                self.level *= self.decay_factor;
                if self.level <= self.sustain {
                    self.level = self.sustain;
                    self.stage = Stage::Sustain;
                }
                if self.level <= SILENCE {
                    self.level = 0.0;
                    self.stage = Stage::Done;
                }
                self.level
            }
            Stage::Sustain => self.level,
            Stage::Release => {
                self.level *= self.release_factor;
                self.left = self.left.saturating_sub(1);
                if self.left == 0 {
                    self.level = 0.0;
                    self.stage = Stage::Done;
                }
                self.level
            }
            Stage::Done => 0.0,
        }
    }

    /// Starts the release from the current level; `time_scale` lengthens
    /// it (half pedal).
    pub fn release(&mut self, time_scale: f32) {
        if matches!(self.stage, Stage::Release | Stage::Done) {
            return;
        }
        let scale = if time_scale.is_finite() {
            time_scale.max(0.0)
        } else {
            1.0
        };
        let secs = self.release_secs * scale;
        let from_db = if self.level > SILENCE {
            20.0 * self.level.log10()
        } else {
            -96.0
        };
        let span = ((96.0 + from_db) / 96.0).clamp(0.0, 1.0);
        self.left = frames(secs * span, self.rate);
        if self.left == 0 {
            self.level = 0.0;
            self.stage = Stage::Done;
            return;
        }
        self.release_factor = fall_factor(secs, self.rate);
        self.stage = Stage::Release;
    }
}
