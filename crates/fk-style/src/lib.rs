//! Style file parsing (spec §5.1): an SMF track split into sections, plus
//! the `CASM` chord tables, into an immutable [`Style`]. Total: any byte
//! sequence gives a `Style` or a [`StyleError`].
#![deny(clippy::indexing_slicing)]

mod casm;
pub mod edit;
mod error;
mod mdb;
mod presets;
mod style;
mod write;

pub use casm::{ChordTableGroup, RawChordTable, TableKind, default_channels};
pub use error::{StyleError, StyleWarning};
pub use mdb::{SongEntry, parse_mdb};
pub use presets::{MAX_PRESETS, PresetPart, StylePreset, parse_presets};
pub use style::{Generation, SectionData, Style, StyleEvent, StyleEventKind, parse_style};
pub use write::write_style;
