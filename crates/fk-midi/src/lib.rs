//! MIDI messages, a total Standard MIDI File reader (spec §5.2), and the
//! song and lyrics a file plays as.

mod error;
mod lyrics;
mod message;
mod smf;
mod song;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::{SmfError, SmfWarning};
pub use lyrics::{LyricLine, Lyrics, Syllable, decode_text};
pub use message::MidiMessage;
pub use smf::{
    Division, EventKind, MetaEvent, Smf, Track, TrackEvent, TrailingChunks, parse_smf,
    trailing_chunks,
};
pub use song::{
    CHASE_STRIDE, ChannelInfo, Chase, KeyChange, MeterChange, Song, SongEvent, TempoChange,
    Timebase,
};
