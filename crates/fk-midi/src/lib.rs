//! MIDI messages and a total Standard MIDI File reader (spec §5.2).

mod error;
mod message;
mod smf;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::{SmfError, SmfWarning};
pub use message::MidiMessage;
pub use smf::{
    Division, EventKind, MetaEvent, Smf, Track, TrackEvent, TrailingChunks, parse_smf,
    trailing_chunks,
};
