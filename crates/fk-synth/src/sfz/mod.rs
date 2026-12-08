//! SFZ instruments (spec §4.4): the text parser here; the loader turns
//! its regions into an [`Instrument`](crate::Instrument).

mod parse;

pub use parse::{MAX_INCLUDE_DEPTH, SfzRegion, SfzText, SfzWarning, parse_sfz};
