//! A MIDI channel's controller state (spec §4.2) with General MIDI
//! defaults, registered parameters (bend range, fine and coarse tuning)
//! and the controller resets.

use fk_midi::MidiMessage;

use crate::voice::VoiceMods;

/// What a message changed that the synth must act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelChange {
    None,
    Program,
    /// Release the channel's notes (the damper still holds them).
    NotesOff,
    /// Silence the channel at once.
    SoundOff,
    Damper,
    Sostenuto,
    /// CC121: the pedals were released among others.
    ResetControllers,
}

/// The selected registered parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Param {
    None,
    Rpn(u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelState {
    bank_msb: u8,
    bank_lsb: u8,
    program: u8,
    volume: u8,
    expression: u8,
    pan: u8,
    modulation: u8,
    pressure: u8,
    damper: u8,
    sostenuto: bool,
    soft: bool,
    reverb: u8,
    chorus: u8,
    bend: i16,
    bend_range_cents: f32,
    fine_tune_cents: f32,
    coarse_tune: i8,
    param: Param,
    data_msb: u8,
    data_lsb: u8,
    /// The last value of every controller, for region conditions.
    cc: [u8; 128],
}

impl Default for ChannelState {
    fn default() -> Self {
        ChannelState {
            bank_msb: 0,
            bank_lsb: 0,
            program: 0,
            volume: 100,
            expression: 127,
            pan: 64,
            modulation: 0,
            pressure: 0,
            damper: 0,
            sostenuto: false,
            soft: false,
            reverb: 40,
            chorus: 0,
            bend: 0,
            bend_range_cents: 200.0,
            fine_tune_cents: 0.0,
            coarse_tune: 0,
            param: Param::None,
            data_msb: 127,
            data_lsb: 127,
            cc: DEFAULT_CC,
        }
    }
}

/// Controller values before any message: volume, pan, expression and
/// reverb as the channel's own defaults.
const DEFAULT_CC: [u8; 128] = {
    let mut cc = [0; 128];
    cc[7] = 100;
    cc[10] = 64;
    cc[11] = 127;
    cc[91] = 40;
    cc
};

/// Controllers reset by CC 121, with their values after it.
const RESET_CC: [(usize, u8); 5] = [(1, 0), (11, 127), (64, 0), (66, 0), (67, 0)];

/// The threshold of a pedal used as a switch.
const PEDAL_ON: u8 = 64;

impl ChannelState {
    pub fn bank(&self) -> u16 {
        u16::from(self.bank_msb) * 128 + u16::from(self.bank_lsb)
    }
    pub fn bank_msb(&self) -> u8 {
        self.bank_msb
    }
    pub fn program(&self) -> u8 {
        self.program
    }
    pub fn volume(&self) -> u8 {
        self.volume
    }
    pub fn expression(&self) -> u8 {
        self.expression
    }
    pub fn pan(&self) -> u8 {
        self.pan
    }
    pub fn modulation(&self) -> u8 {
        self.modulation
    }
    pub fn pressure(&self) -> u8 {
        self.pressure
    }
    pub fn damper(&self) -> u8 {
        self.damper
    }
    pub fn sostenuto(&self) -> bool {
        self.sostenuto
    }
    pub fn soft(&self) -> bool {
        self.soft
    }
    pub fn reverb(&self) -> u8 {
        self.reverb
    }
    pub fn chorus(&self) -> u8 {
        self.chorus
    }
    pub fn bend_range_cents(&self) -> f32 {
        self.bend_range_cents
    }
    pub fn bend_cents(&self) -> f32 {
        f32::from(self.bend) / 8192.0 * self.bend_range_cents
    }
    pub fn fine_tune_cents(&self) -> f32 {
        self.fine_tune_cents
    }
    pub fn coarse_tune(&self) -> i8 {
        self.coarse_tune
    }

    /// The channel's influence on its voices.
    pub fn mods(&self) -> VoiceMods {
        let v = f32::from(self.volume) / 127.0;
        let e = f32::from(self.expression) / 127.0;
        VoiceMods {
            gain: v * v * e * e,
            pan: ((f32::from(self.pan) - 64.0) / 64.0).clamp(-1.0, 1.0),
            pitch_cents: self.bend_cents()
                + self.fine_tune_cents
                + f32::from(self.coarse_tune) * 100.0,
            vibrato_extra_cents: (f32::from(self.modulation) + f32::from(self.pressure)) / 127.0
                * 50.0,
            reverb: f32::from(self.reverb) / 127.0,
            chorus: f32::from(self.chorus) / 127.0,
        }
    }

    /// Applies a channel message (notes are the synth's business).
    pub fn apply(&mut self, msg: &MidiMessage) -> ChannelChange {
        match *msg {
            MidiMessage::ProgramChange { program, .. } => {
                self.program = program & 0x7F;
                ChannelChange::Program
            }
            MidiMessage::PitchBend { value, .. } => {
                self.bend = value.clamp(-8192, 8191);
                ChannelChange::None
            }
            MidiMessage::ChannelPressure { value, .. } => {
                self.pressure = value & 0x7F;
                ChannelChange::None
            }
            MidiMessage::ControlChange { cc, value, .. } => self.control(cc, value & 0x7F),
            _ => ChannelChange::None,
        }
    }

    /// The last value of controller `n` (its default before any message).
    pub fn controller(&self, n: u8) -> u8 {
        self.cc.get(usize::from(n)).copied().unwrap_or(0)
    }

    fn control(&mut self, cc: u8, value: u8) -> ChannelChange {
        if let Some(c) = self.cc.get_mut(usize::from(cc)) {
            *c = value;
        }
        match cc {
            0 => self.bank_msb = value,
            32 => self.bank_lsb = value,
            1 => self.modulation = value,
            7 => self.volume = value,
            10 => self.pan = value,
            11 => self.expression = value,
            91 => self.reverb = value,
            93 => self.chorus = value,
            6 => {
                // A new coarse value starts with a zero fine value.
                self.data_msb = value;
                self.data_lsb = 0;
                self.data_entry();
            }
            38 => {
                self.data_lsb = value;
                self.data_entry();
            }
            98 | 99 => self.param = Param::None,
            100 => self.param = Param::Rpn(self.param_msb(), value),
            101 => self.param = Param::Rpn(value, self.param_lsb()),
            64 => {
                if self.damper == value {
                    return ChannelChange::None;
                }
                self.damper = value;
                return ChannelChange::Damper;
            }
            66 => {
                let on = value >= PEDAL_ON;
                if on == self.sostenuto {
                    return ChannelChange::None;
                }
                self.sostenuto = on;
                return ChannelChange::Sostenuto;
            }
            67 => self.soft = value >= PEDAL_ON,
            120 => return ChannelChange::SoundOff,
            121 => {
                self.modulation = 0;
                self.pressure = 0;
                self.expression = 127;
                self.bend = 0;
                self.damper = 0;
                self.sostenuto = false;
                self.soft = false;
                self.param = Param::None;
                for (n, v) in RESET_CC {
                    if let Some(c) = self.cc.get_mut(n) {
                        *c = v;
                    }
                }
                return ChannelChange::ResetControllers;
            }
            123..=127 => return ChannelChange::NotesOff,
            _ => {}
        }
        ChannelChange::None
    }

    fn param_msb(&self) -> u8 {
        match self.param {
            Param::Rpn(m, _) => m,
            Param::None => 127,
        }
    }

    fn param_lsb(&self) -> u8 {
        match self.param {
            Param::Rpn(_, l) => l,
            Param::None => 127,
        }
    }

    /// Data entry (CC6 coarse, CC38 fine) for the selected parameter.
    fn data_entry(&mut self) {
        let (msb, lsb) = (self.data_msb, self.data_lsb);
        match self.param {
            Param::Rpn(0, 0) => {
                self.bend_range_cents = f32::from(msb) * 100.0 + f32::from(lsb.min(99));
            }
            Param::Rpn(0, 1) => {
                let v = (i32::from(msb) << 7 | i32::from(lsb)) - 8192;
                self.fine_tune_cents = v as f32 / 8192.0 * 100.0;
            }
            Param::Rpn(0, 2) => self.coarse_tune = (i16::from(msb) - 64).clamp(-64, 63) as i8,
            _ => {}
        }
    }
}
