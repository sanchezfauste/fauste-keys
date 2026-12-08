//! The `CASM` chunk: chord tables per section group (spec §3.5, §5.1).
//! Records are kept raw here; their fields are decoded in Plan 2b.

use fk_model::section::{Section, SectionSet};

use crate::error::StyleWarning;

/// The chord tables that apply to a group of sections.
#[derive(Clone, Debug, PartialEq)]
pub struct ChordTableGroup {
    pub sections: Vec<Section>,
    pub tables: Vec<RawChordTable>,
}

/// One part's chord-table record.
#[derive(Clone, Debug, PartialEq)]
pub struct RawChordTable {
    pub kind: TableKind,
    /// Byte 0: the source channel (0–15).
    pub source_channel: u8,
    /// Bytes 1–8: the part's name.
    pub name: [u8; 8],
    /// The whole record.
    pub body: Vec<u8>,
    pub cntt: Option<[u8; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    /// Generation 1.
    Ctab,
    /// Generation 2: three key ranges.
    Ctb2,
}

/// Reads the chord tables of a style file (Task 5).
pub(crate) fn read_chord_tables(
    _bytes: &[u8],
    _available: SectionSet,
    _warnings: &mut Vec<StyleWarning>,
) -> Vec<ChordTableGroup> {
    Vec::new()
}
