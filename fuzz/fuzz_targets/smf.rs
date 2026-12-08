//! The Standard MIDI File reader and the trailing-chunk iterator must accept
//! any bytes without panicking (spec §5.2).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = fk_midi::parse_smf(data, 1 << 24);
    let _ = fk_midi::trailing_chunks(data).count();
});
