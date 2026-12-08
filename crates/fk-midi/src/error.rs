//! Errors and warnings of the SMF reader.

/// Why a file is not usable at all.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SmfError {
    #[error("the file is {len} bytes; the limit is {max}")]
    TooLarge { len: usize, max: usize },
    #[error("not a Standard MIDI File")]
    NotSmf,
    #[error("format 2 MIDI files are not supported")]
    Format2Unsupported,
    #[error("the MIDI file header is damaged")]
    BadHeader,
}

/// Damage that still leaves a usable file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SmfWarning {
    /// The track ended before its declared length or mid-event; the events
    /// read so far are kept.
    TruncatedTrack { track: usize },
    /// An invalid event; the rest of the track is dropped.
    BadEvent { track: usize, offset: usize },
}
