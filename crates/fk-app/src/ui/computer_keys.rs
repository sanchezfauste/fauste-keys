//! The computer keyboard as a piano: the usual letter layout, white keys
//! on the home row (A S D F G H J K L ;), black keys on the row above
//! (W E T Y U O P), Z and X an octave down and up.

use egui::Key;
use fk_midi::MidiMessage;

/// The note each letter plays, in semitones above the octave's C.
const LAYOUT: [(Key, u8); 18] = [
    (Key::A, 0),
    (Key::W, 1),
    (Key::S, 2),
    (Key::E, 3),
    (Key::D, 4),
    (Key::F, 5),
    (Key::T, 6),
    (Key::G, 7),
    (Key::Y, 8),
    (Key::H, 9),
    (Key::U, 10),
    (Key::J, 11),
    (Key::K, 12),
    (Key::O, 13),
    (Key::L, 14),
    (Key::P, 15),
    (Key::Semicolon, 16),
    (Key::Quote, 17),
];

/// The velocity of a computer key (it has no touch).
const VELOCITY: u8 = 100;
/// The octave of A at start: middle C (C4, note 60).
const START_OCTAVE: i8 = 4;

/// Semitones above C for `key`, if it is a note key.
pub fn offset(key: Key) -> Option<u8> {
    LAYOUT.iter().find(|(k, _)| *k == key).map(|(_, o)| *o)
}

/// A key the computer keyboard uses while it plays (notes and octave).
pub fn is_taken(key: Key) -> bool {
    offset(key).is_some() || matches!(key, Key::Z | Key::X)
}

/// What the computer keyboard holds between frames.
pub struct ComputerKeys {
    /// Each held letter and the note it started, so its release ends that
    /// note whatever the octave became.
    held: Vec<(Key, u8)>,
    octave: i8,
}

impl Default for ComputerKeys {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            octave: START_OCTAVE,
        }
    }
}

impl ComputerKeys {
    /// The octave A plays in (4 = middle C).
    pub fn octave(&self) -> i8 {
        self.octave
    }

    /// The messages one key event gives.
    pub fn key(&mut self, key: Key, pressed: bool, repeat: bool, out: &mut Vec<MidiMessage>) {
        if repeat {
            return;
        }
        match (key, pressed) {
            (Key::Z, true) => self.octave = (self.octave - 1).max(0),
            (Key::X, true) => self.octave = (self.octave + 1).min(8),
            (_, true) => {
                let Some(o) = offset(key) else {
                    return;
                };
                if self.held.iter().any(|(k, _)| *k == key) {
                    return;
                }
                let note = (i16::from(self.octave) + 1) * 12 + i16::from(o);
                let Ok(note) = u8::try_from(note) else {
                    return;
                };
                if note > 127 {
                    return;
                }
                self.held.push((key, note));
                out.push(MidiMessage::NoteOn {
                    ch: 0,
                    key: note,
                    vel: VELOCITY,
                });
            }
            (_, false) => {
                if let Some(i) = self.held.iter().position(|(k, _)| *k == key) {
                    let (_, note) = self.held.swap_remove(i);
                    out.push(MidiMessage::NoteOff {
                        ch: 0,
                        key: note,
                        vel: 0,
                    });
                }
            }
        }
    }

    /// Ends the notes of held keys that are no longer down.
    pub fn sweep(&mut self, down: &std::collections::HashSet<Key>, out: &mut Vec<MidiMessage>) {
        self.held.retain(|(k, note)| {
            let keep = down.contains(k);
            if !keep {
                out.push(MidiMessage::NoteOff {
                    ch: 0,
                    key: *note,
                    vel: 0,
                });
            }
            keep
        });
    }

    /// Forgets what is held (the hub lets the notes go).
    pub fn clear(&mut self) {
        self.held.clear();
    }
}
