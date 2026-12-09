//! Errors and warnings of the style parser.

use fk_midi::{SmfError, SmfWarning};
use fk_model::section::Section;

/// Why a file is not a usable style.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StyleError {
    #[error(transparent)]
    Smf(#[from] SmfError),
    #[error("the style uses SMPTE time, not ticks per quarter note")]
    SmpteDivision,
    #[error("the style has no sections")]
    NoSections,
}

/// Damage or oddities that still leave a usable style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StyleWarning {
    Smf(SmfWarning),
    /// A marker that names no known section; its events are dropped.
    UnknownSection(String),
    /// A second marker for a section already read; the first one is kept.
    RepeatedSection(Section),
    /// A section whose length is not a whole number of bars.
    NotWholeBars(Section),
    /// The chunks after the track started `offset` bytes away from where
    /// the track's declared length put them.
    ChunksResynced {
        offset: i64,
    },
    /// No `CASM` chunk: every part uses the default chord table.
    NoChordTables,
    UnknownChunk([u8; 4]),
    /// A `Cntt` with no chord table for its source channel before it.
    OrphanCntt,
    /// A chord-table record too short to hold its fields.
    ShortChordTable,
    /// `Sdec` names a section the track does not have.
    ChordTableForMissingSection(Section),
    /// `Sdec` names something that is not a section.
    UnknownSectionName(String),
    /// A chord-table field holds a value the format does not define; a
    /// fallback is used (once per field and value per style).
    ChordTableValue {
        field: &'static str,
        value: u8,
    },
    /// A chord table sends its channel to a channel that is not one of the
    /// parts (9–16); the channel is not played.
    ChordTableDestination(u8),
}

/// Longest name quoted in a warning, in characters.
pub(crate) const MAX_QUOTED: usize = 32;

/// `bytes` as text for a warning, lossy and cut to [`MAX_QUOTED`].
pub(crate) fn quoted(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .take(MAX_QUOTED)
        .collect()
}
