//! The style parser must accept any bytes without panicking (spec §5.1).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = fk_style::parse_style(data, 1 << 20);
    let _ = fk_style::parse_mdb(data);
    let _ = fk_style::parse_presets(data);
});
