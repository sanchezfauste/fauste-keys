//! The style library (Phase 2 design §2.1): a SQLite cache of every style
//! file under the configured folders, an incremental scanner, the search,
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
pub use scan::{STYLE_EXTENSIONS, ScanProgress, ScanReport};
pub use search::{Query, SongHit, StyleHit};
pub use thread::{LibraryHandle, LibraryRequest, LibraryView, spawn_library};
