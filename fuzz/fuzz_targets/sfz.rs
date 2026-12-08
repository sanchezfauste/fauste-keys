//! The SFZ text parser must accept any text without panicking (spec §4.4);
//! every include reads the input again, so includes nest to the limit.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = fk_synth::sfz::parse_sfz(&text, &mut |_| Some(text.to_string()), 1 << 20);
});
