//! Setlists (Phase 2 design §2.3, Phase 3 §3.3): an ordered list of
//! registrations and MIDI songs for a gig, each with a free-text note.

use serde::{Deserialize, Serialize};

use crate::registration::safe_file_name;

/// One song of a setlist: a registration slot of a bank, by the bank's
/// name, or a MIDI song file; and a note.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetlistEntry {
    pub bank: String,
    /// Slot index, from 0.
    pub slot: u8,
    pub note: String,
    /// A MIDI song file: the entry loads it (bank and slot are then
    /// ignored).
    pub song: Option<String>,
    /// Lyrics, chords or cues, shown large in stage mode (Phase 5).
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setlist {
    pub name: String,
    pub entries: Vec<SetlistEntry>,
    /// The file it is kept in (its identity on disk), not saved inside it.
    #[serde(skip)]
    pub file: String,
    /// Grows with every change, so only changed setlists are saved.
    #[serde(skip)]
    pub revision: u64,
}

impl Setlist {
    /// An empty setlist kept in the file its name gives.
    pub fn new(name: impl Into<String>) -> Setlist {
        let name = name.into();
        Setlist {
            file: setlist_file_name(&name),
            name,
            entries: Vec::new(),
            revision: 0,
        }
    }
}

/// The file a setlist called `name` is saved in (the rule of
/// `bank_file_name`).
pub fn setlist_file_name(name: &str) -> String {
    safe_file_name(name, "setlist")
}
