//! MIDI channel messages.

/// A MIDI channel message. Channels are 0..=15; data values 0..=127.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MidiMessage {
    NoteOff {
        ch: u8,
        key: u8,
        vel: u8,
    },
    NoteOn {
        ch: u8,
        key: u8,
        vel: u8,
    },
    PolyPressure {
        ch: u8,
        key: u8,
        value: u8,
    },
    ControlChange {
        ch: u8,
        cc: u8,
        value: u8,
    },
    ProgramChange {
        ch: u8,
        program: u8,
    },
    ChannelPressure {
        ch: u8,
        value: u8,
    },
    /// −8192..=8191, 0 = centre.
    PitchBend {
        ch: u8,
        value: i16,
    },
}

/// Number of data bytes after a channel status byte.
pub(crate) fn data_len(status: u8) -> usize {
    match status & 0xF0 {
        0xC0 | 0xD0 => 1,
        _ => 2,
    }
}

impl MidiMessage {
    /// Parses one complete channel message (live input). A note-on with
    /// velocity 0 becomes a note-off. System messages, missing or invalid
    /// data bytes give `None`.
    pub fn parse(bytes: &[u8]) -> Option<MidiMessage> {
        let (&status, data) = bytes.split_first()?;
        Self::from_status(status, data)
    }

    /// Builds a message from a channel status byte (0x80..=0xEF) and its
    /// data bytes.
    pub(crate) fn from_status(status: u8, data: &[u8]) -> Option<MidiMessage> {
        if !(0x80..=0xEF).contains(&status) {
            return None;
        }
        let ch = status & 0x0F;
        let d0 = *data.first()?;
        if d0 > 0x7F {
            return None;
        }
        if data_len(status) == 1 {
            return Some(match status & 0xF0 {
                0xC0 => Self::ProgramChange { ch, program: d0 },
                _ => Self::ChannelPressure { ch, value: d0 },
            });
        }
        let d1 = *data.get(1)?;
        if d1 > 0x7F {
            return None;
        }
        Some(match status & 0xF0 {
            0x80 => Self::NoteOff {
                ch,
                key: d0,
                vel: d1,
            },
            0x90 if d1 == 0 => Self::NoteOff {
                ch,
                key: d0,
                vel: 0,
            },
            0x90 => Self::NoteOn {
                ch,
                key: d0,
                vel: d1,
            },
            0xA0 => Self::PolyPressure {
                ch,
                key: d0,
                value: d1,
            },
            0xB0 => Self::ControlChange {
                ch,
                cc: d0,
                value: d1,
            },
            _ => Self::PitchBend {
                ch,
                value: ((i16::from(d1) << 7) | i16::from(d0)) - 8192,
            },
        })
    }

    /// The channel of the message.
    pub fn channel(&self) -> u8 {
        match *self {
            Self::NoteOff { ch, .. }
            | Self::NoteOn { ch, .. }
            | Self::PolyPressure { ch, .. }
            | Self::ControlChange { ch, .. }
            | Self::ProgramChange { ch, .. }
            | Self::ChannelPressure { ch, .. }
            | Self::PitchBend { ch, .. } => ch,
        }
    }

    /// The wire bytes and how many of them are used.
    pub fn to_bytes(&self) -> ([u8; 3], usize) {
        let c = |kind: u8, ch: u8| kind | (ch & 0x0F);
        match *self {
            Self::NoteOff { ch, key, vel } => ([c(0x80, ch), key, vel], 3),
            Self::NoteOn { ch, key, vel } => ([c(0x90, ch), key, vel], 3),
            Self::PolyPressure { ch, key, value } => ([c(0xA0, ch), key, value], 3),
            Self::ControlChange { ch, cc, value } => ([c(0xB0, ch), cc, value], 3),
            Self::ProgramChange { ch, program } => ([c(0xC0, ch), program, 0], 2),
            Self::ChannelPressure { ch, value } => ([c(0xD0, ch), value, 0], 2),
            Self::PitchBend { ch, value } => {
                let v = (i32::from(value) + 8192).clamp(0, 16383) as u16;
                ([c(0xE0, ch), (v & 0x7F) as u8, (v >> 7) as u8], 3)
            }
        }
    }
}
