//! The accompaniment parts' sounding notes (spec §4.5): a fixed table per
//! part, so stop, section changes, mutes and chord changes can release
//! what sounds. Allocation-free after construction.

use fk_midi::MidiMessage;

use crate::ACCOMPANIMENT;
use crate::output::Output;

/// Accompaniment parts (channels 9–16).
pub(crate) const PARTS: usize = 8;
/// The first accompaniment channel (0-based).
pub(crate) const FIRST_CHANNEL: u8 = 8;

/// A sounding note: the key the style wrote and the key that plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Entry {
    source: u8,
    played: u8,
}

pub(crate) struct Sounding {
    entries: Vec<Entry>,
    len: [usize; PARTS],
    per_part: usize,
}

impl Sounding {
    pub fn new(per_part: usize) -> Sounding {
        let per_part = per_part.max(1);
        Sounding {
            entries: vec![Entry::default(); per_part * PARTS],
            len: [0; PARTS],
            per_part,
        }
    }

    fn part(&mut self, part: usize) -> Option<(&mut [Entry], &mut usize)> {
        let start = part.checked_mul(self.per_part)?;
        let slice = self.entries.get_mut(start..start + self.per_part)?;
        let len = self.len.get_mut(part)?;
        Some((slice, len))
    }

    /// Plays `played` for the style's `source` key on `part`. A full table
    /// releases its oldest note first.
    pub fn note_on(
        &mut self,
        part: usize,
        source: u8,
        played: u8,
        vel: u8,
        frame: usize,
        out: &mut Output,
    ) {
        let ch = FIRST_CHANNEL + part as u8;
        let Some((slice, len)) = self.part(part) else {
            return;
        };
        if *len == slice.len() {
            if let Some(oldest) = slice.first().copied() {
                out.emit(
                    frame,
                    ACCOMPANIMENT,
                    MidiMessage::NoteOff {
                        ch,
                        key: oldest.played,
                        vel: 0,
                    },
                );
            }
            slice.copy_within(1.., 0);
            *len -= 1;
        }
        if let Some(e) = slice.get_mut(*len) {
            *e = Entry { source, played };
            *len += 1;
        }
        out.emit(
            frame,
            ACCOMPANIMENT,
            MidiMessage::NoteOn {
                ch,
                key: played,
                vel,
            },
        );
    }

    /// Ends the oldest note started for `source` on `part`.
    pub fn note_off(&mut self, part: usize, source: u8, frame: usize, out: &mut Output) {
        let ch = FIRST_CHANNEL + part as u8;
        let Some((slice, len)) = self.part(part) else {
            return;
        };
        let used = slice.get_mut(..*len).unwrap_or(&mut []);
        let Some(i) = used.iter().position(|e| e.source == source) else {
            return;
        };
        let played = used.get(i).map_or(source, |e| e.played);
        used.copy_within(i + 1.., i);
        *len -= 1;
        out.emit(
            frame,
            ACCOMPANIMENT,
            MidiMessage::NoteOff {
                ch,
                key: played,
                vel: 0,
            },
        );
    }

    /// Releases every note of `part`.
    pub fn release_part(&mut self, part: usize, frame: usize, out: &mut Output) {
        let ch = FIRST_CHANNEL + part as u8;
        let Some((slice, len)) = self.part(part) else {
            return;
        };
        for e in slice.get(..*len).unwrap_or(&[]) {
            out.emit(
                frame,
                ACCOMPANIMENT,
                MidiMessage::NoteOff {
                    ch,
                    key: e.played,
                    vel: 0,
                },
            );
        }
        *len = 0;
    }

    pub fn release_all(&mut self, frame: usize, out: &mut Output) {
        for part in 0..PARTS {
            self.release_part(part, frame, out);
        }
    }
}
