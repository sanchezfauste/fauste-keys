//! The accompaniment parts' sounding notes (spec §4.5): a fixed table per
//! part, so stop, section changes, mutes and chord changes can release
//! what sounds. Allocation-free after construction.

use fk_midi::MidiMessage;
use fk_model::transpose::Retrigger;

use crate::ACCOMPANIMENT;
use crate::output::Output;

/// Accompaniment parts (channels 9–16).
pub(crate) const PARTS: usize = 8;
/// The first accompaniment channel (0-based).
pub(crate) const FIRST_CHANNEL: u8 = 8;

/// A sounding note: the source channel and key the style wrote, the key
/// that plays and its velocity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Entry {
    pub src: u8,
    pub source: u8,
    pub played: u8,
    pub vel: u8,
}

pub(crate) struct Sounding {
    entries: Vec<Entry>,
    len: [usize; PARTS],
    per_part: usize,
    /// One part's chord-change decisions and shifts (sized per part).
    decisions: Vec<Retrigger>,
    shifts: Vec<(u8, u8)>,
}

impl Sounding {
    pub fn new(per_part: usize) -> Sounding {
        let per_part = per_part.max(1);
        Sounding {
            entries: vec![Entry::default(); per_part * PARTS],
            len: [0; PARTS],
            per_part,
            decisions: vec![Retrigger::Keep; per_part],
            shifts: Vec::with_capacity(per_part),
        }
    }

    fn part(&mut self, part: usize) -> Option<(&mut [Entry], &mut usize)> {
        let start = part.checked_mul(self.per_part)?;
        let slice = self.entries.get_mut(start..start + self.per_part)?;
        let len = self.len.get_mut(part)?;
        Some((slice, len))
    }

    /// Plays `played` for the style's `source` key of source channel `src`
    /// on `part`. A full table releases its oldest note first.
    #[allow(clippy::too_many_arguments)]
    pub fn note_on(
        &mut self,
        part: usize,
        src: u8,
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
            let shared = |key: u8| slice.iter().skip(1).any(|e| e.played == key);
            if let Some(oldest) = slice.first().copied()
                && !shared(oldest.played)
            {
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
            *e = Entry {
                src,
                source,
                played,
                vel,
            };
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

    /// Ends the oldest note started for `source` of source channel `src` on
    /// `part`.
    pub fn note_off(&mut self, part: usize, src: u8, source: u8, frame: usize, out: &mut Output) {
        let ch = FIRST_CHANNEL + part as u8;
        let Some((slice, len)) = self.part(part) else {
            return;
        };
        let used = slice.get_mut(..*len).unwrap_or(&mut []);
        let Some(i) = used.iter().position(|e| e.src == src && e.source == source) else {
            return;
        };
        let played = used.get(i).map_or(source, |e| e.played);
        used.copy_within(i + 1.., i);
        *len -= 1;
        // Two source notes can land on one key: the key ends with the last.
        if used
            .get(..*len)
            .unwrap_or(&[])
            .iter()
            .any(|e| e.played == played)
        {
            return;
        }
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

    /// A chord change (R29, R31): `decide` says what each sounding note of
    /// `part` does. All notes change at once: first every decision, then
    /// the note-offs (releases and the keys restrikes leave), then the
    /// shifts together, then the restrikes' note-ons, so notes that move
    /// onto each other's keys stay apart.
    pub fn retune(
        &mut self,
        part: usize,
        frame: usize,
        out: &mut Output,
        mut decide: impl FnMut(&Entry) -> Retrigger,
    ) {
        let ch = FIRST_CHANNEL + part as u8;
        let Some(start) = part.checked_mul(self.per_part) else {
            return;
        };
        let Some(len) = self.len.get_mut(part) else {
            return;
        };
        let Some(slice) = self.entries.get_mut(start..start + self.per_part) else {
            return;
        };
        let used = slice.get_mut(..*len).unwrap_or(&mut []);
        for (e, d) in used.iter().zip(self.decisions.iter_mut()) {
            *d = decide(e);
        }
        let decisions = self.decisions.get(..used.len()).unwrap_or(&[]);
        for (i, (e, d)) in used.iter().zip(decisions).enumerate() {
            // A key another note keeps sounding stays down.
            let kept = used.iter().zip(decisions).enumerate().any(|(j, (o, od))| {
                j != i && o.played == e.played && matches!(od, Retrigger::Keep)
            });
            if !kept && matches!(d, Retrigger::Release | Retrigger::Restrike(_)) {
                let off = MidiMessage::NoteOff {
                    ch,
                    key: e.played,
                    vel: 0,
                };
                out.emit(frame, ACCOMPANIMENT, off);
            }
        }
        self.shifts.clear();
        for (e, d) in used.iter().zip(decisions) {
            if let Retrigger::Shift(k) = d
                && self.shifts.len() < self.shifts.capacity()
            {
                self.shifts.push((e.played, *k));
            }
        }
        if !self.shifts.is_empty() {
            out.shift(frame, ACCOMPANIMENT, ch, &self.shifts);
        }
        let mut kept = 0;
        for i in 0..used.len() {
            let (Some(mut e), Some(d)) = (used.get(i).copied(), decisions.get(i)) else {
                break;
            };
            match *d {
                Retrigger::Keep => {}
                Retrigger::Release => continue,
                Retrigger::Shift(k) => e.played = k,
                Retrigger::Restrike(k) => {
                    e.played = k;
                    let on = MidiMessage::NoteOn {
                        ch,
                        key: k,
                        vel: e.vel,
                    };
                    out.emit(frame, ACCOMPANIMENT, on);
                }
            }
            if let Some(slot) = used.get_mut(kept) {
                *slot = e;
            }
            kept += 1;
        }
        *len = kept;
    }

    pub fn release_all(&mut self, frame: usize, out: &mut Output) {
        for part in 0..PARTS {
            self.release_part(part, frame, out);
        }
    }
}

/// The rhythm parts (rhythm sub, rhythm main) are never transposed (R32)
/// and play without a chord (R2b).
pub(crate) fn is_rhythm(part: usize) -> bool {
    part < 2
}

/// What the accompaniment follows while it plays.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Feel {
    pub chord: Option<fk_model::chord::Chord>,
    /// Muted parts, one bit each (R26).
    pub mutes: u8,
    pub accompaniment: bool,
}
