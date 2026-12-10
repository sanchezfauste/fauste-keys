//! The library (Phase 2 design §2.1, Phase 3 §3.3): a SQLite cache of
//! every style file and MIDI song under the configured folders, an incremental scanner, the search,
//! and the thread that runs them off the UI. The index is a cache: losing
//! it loses no user data.
#![deny(clippy::indexing_slicing)]

mod fold;
mod index;
mod scan;
mod search;
mod thread;

pub use fold::fold;
pub use index::{Index, SCHEMA_VERSION};
pub use scan::{FileKind, SONG_EXTENSIONS, STYLE_EXTENSIONS, ScanLimits, ScanProgress, ScanReport};
pub use search::{Query, SongHit, StyleHit};
pub use thread::{LibraryHandle, LibraryRequest, LibraryView, spawn_library};
