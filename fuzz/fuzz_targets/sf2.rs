//! The SoundFont reader must accept any bytes without panicking (spec §4.4).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = fk_synth::sf2::read_sf2(data);
    let opts = fk_synth::sf2::LoadOptions {
        storage: fk_model::config::SampleStorage::I16,
        max_sample_bytes: 1 << 26,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 20,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    };
    let _ = fk_synth::sf2::load_sf2(data, &opts);
});
