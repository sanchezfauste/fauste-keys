//! The style parser must accept any bytes without panicking (spec §5.1),
//! and what parses must survive the writer unchanged (R65).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(mut first) = fk_style::parse_style(data, 1 << 20) {
        first.warnings.clear();
        let written = fk_style::write_style(&first);
        let mut back = fk_style::parse_style(&written, 1 << 22).expect("written style parses");
        back.warnings.clear();
        assert_eq!(back, first);
    }
    let _ = fk_style::parse_mdb(data);
    let _ = fk_style::parse_presets(data);
});
