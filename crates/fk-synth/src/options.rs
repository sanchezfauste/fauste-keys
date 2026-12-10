//! How a sound file is loaded: the limits every loader applies.

use fk_model::config::{Config, SampleStorage};

/// How a file is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadOptions {
    pub storage: SampleStorage,
    /// Samples past this total are not loaded; their regions are dropped.
    pub max_sample_bytes: u64,
    /// Regions over the whole file: an SF2 preset that would pass the
    /// limit is dropped; an SFZ instrument keeps its first regions.
    pub max_regions: u32,
    /// SFZ text read, includes counted.
    pub max_sfz_text_bytes: u64,
    /// A PCM WAV sample larger than this once decoded streams from disk;
    /// 0 never streams.
    pub stream_threshold_bytes: u64,
    /// Frames of a streamed sample kept in memory.
    pub preload_frames: usize,
}

impl LoadOptions {
    pub fn from_config(cfg: &Config) -> LoadOptions {
        LoadOptions {
            storage: cfg.sound.sample_storage,
            max_sample_bytes: cfg.limits.max_sample_memory_bytes,
            max_regions: cfg.limits.max_sfz_regions,
            max_sfz_text_bytes: cfg.limits.max_sfz_text_bytes,
            stream_threshold_bytes: cfg.sound.stream_threshold_bytes,
            preload_frames: cfg.sound.stream_preload_frames as usize,
        }
    }
}
