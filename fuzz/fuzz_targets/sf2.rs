//! The SoundFont reader must accept any bytes without panicking (spec §4.4).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = fk_synth::sf2::read_sf2(data);
});
