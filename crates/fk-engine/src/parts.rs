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
    /// Frames since its attack, from the start of the pass.
    pub age: i32,
    /// Frames it has left, for a note the style ended while it was held
    /// back; `None` until the style ends it.
    pub left: Option<i32>,
    /// How late it attacked for having been held back.
    pub delay: i32,
    /// It attacked again already for a late chord (R83).
    pub corrected: bool,
}

/// A note due while the chord is being read (R82).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    pub src: u8,
    pub key: u8,
    pub vel: u8,
    /// Frames since it was due, from the start of the pass.
    waited: i32,
    /// Its length, once the style ended it.
    length: Option<i32>,
}

impl Held {
    /// A note that does not wait.
    pub fn now(src: u8, key: u8, vel: u8) -> Held {
        Held {
            src,
            key,
            vel,
            waited: 0,
            length: None,
        }
    }
}

pub(crate) struct Sounding {
    entries: Vec<Entry>,
    len: [usize; PARTS],
    per_part: usize,
    /// One part's chord-change decisions and shifts (sized per part).
    decisions: Vec<Retrigger>,
    shifts: Vec<(u8, u8)>,
    held: Vec<Held>,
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
            held: Vec::with_capacity(per_part),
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
                age: -(frame as i32),
                left: None,
                delay: 0,
                corrected: false,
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
    /// `part`, one the style has not ended yet.
    pub fn note_off(&mut self, part: usize, src: u8, source: u8, frame: usize, out: &mut Output) {
        let found = self.part(part).and_then(|(slice, len)| {
            let mut used = slice.iter().take(*len);
            used.position(|e| e.src == src && e.source == source && e.left.is_none())
        });
        let Some(i) = found else {
            return;
        };
        // One held back that has hardly sounded keeps its length (R82).
        if let Some(e) = self.part(part).and_then(|(slice, _)| slice.get_mut(i))
            && e.age.saturating_add(frame as i32) < e.delay
        {
            e.left = Some(e.delay.saturating_add(frame as i32));
            return;
        }
        self.end(part, i, frame, out);
    }

    /// Ends the note at `i` of `part`.
    fn end(&mut self, part: usize, i: usize, frame: usize, out: &mut Output) {
        let ch = FIRST_CHANNEL + part as u8;
        let Some((slice, len)) = self.part(part) else {
            return;
        };
        let used = slice.get_mut(..*len).unwrap_or(&mut []);
        let Some(played) = used.get(i).map(|e| e.played) else {
            return;
        };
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

    /// Holds back a note due at `frame`; `false` without room.
    pub fn hold(&mut self, src: u8, key: u8, vel: u8, frame: usize) -> bool {
        if self.held.len() >= self.held.capacity() {
            return false;
        }
        self.held.push(Held {
            src,
            key,
            vel,
            waited: -(frame as i32),
            length: None,
        });
        true
    }

    /// The style ends `key` of `src` at `frame`: `true` when it is one held
    /// back, which then keeps its length. One sounding ends first.
    pub fn end_held(&mut self, part: usize, src: u8, key: u8, frame: usize) -> bool {
        let sounds = self.part(part).is_some_and(|(slice, len)| {
            slice
                .iter()
                .take(*len)
                .any(|e| e.src == src && e.source == key && e.left.is_none())
        });
        if sounds {
            return false;
        }
        let Some(h) = self
            .held
            .iter_mut()
            .find(|h| h.src == src && h.key == key && h.length.is_none())
        else {
            return false;
        };
        h.length = Some(h.waited.saturating_add(frame as i32).max(1));
        true
    }

    /// The next note that need not wait any more: every one without `wait`,
    /// else those that waited so many frames.
    pub fn next_due(&mut self, wait: Option<u32>) -> Option<Held> {
        let first = self.held.first()?;
        if wait.is_some_and(|w| i64::from(first.waited) < i64::from(w)) {
            return None;
        }
        Some(self.held.remove(0))
    }

    /// The note of `h`, the last to play on `part`, ends after its length.
    pub fn end_later(&mut self, part: usize, h: &Held) {
        if let Some((slice, len)) = self.part(part)
            && let Some(e) = len.checked_sub(1).and_then(|i| slice.get_mut(i))
        {
            e.left = h.length;
            e.delay = h.waited.max(0);
        }
    }

    /// Ends the notes whose length is over, at the start of a pass.
    pub fn end_due(&mut self, out: &mut Output) {
        for part in 0..PARTS {
            while let Some(i) = self.part(part).and_then(|(slice, len)| {
                let mut used = slice.iter().take(*len);
                used.position(|e| e.left.is_some_and(|l| l <= 0))
            }) {
                self.end(part, i, 0, out);
            }
        }
    }

    /// A pass of `frames` is over.
    pub fn tick(&mut self, frames: usize) {
        let n = frames as i32;
        for part in 0..PARTS {
            if let Some((slice, len)) = self.part(part) {
                for e in slice.iter_mut().take(*len) {
                    e.age = e.age.saturating_add(n);
                    e.left = e.left.map(|l| l.saturating_sub(n));
                }
            }
        }
        for h in &mut self.held {
            h.waited = h.waited.saturating_add(n);
        }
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
                    e.corrected = true;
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
        self.held.clear();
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

/// The hand changed the chord: which notes are corrected, and how (R83).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Late {
    /// Those at most so many frames old.
    pub frames: u32,
    /// The hand may still be landing: they move without a new attack.
    pub landing: bool,
}

/// What the accompaniment follows while it plays.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Feel {
    pub chord: Option<fk_model::chord::Chord>,
    /// Muted parts, one bit each (R26).
    pub mutes: u8,
    pub accompaniment: bool,
    /// A chord is being read: how many frames a note may wait for it (R82).
    pub wait: Option<u32>,
}
