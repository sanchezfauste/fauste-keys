//! The Standard MIDI File reader, the song and lyrics built from it, and the trailing-chunk iterator must accept
//! any bytes without panicking (spec §5.2).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(smf) = fk_midi::parse_smf(data, 1 << 24) {
        let song = fk_midi::Song::from_smf(&smf);
        let _ = (song.bars(), song.programs(), song.position(song.length));
        let lyrics = fk_midi::Lyrics::from_smf(&smf);
        let _ = lyrics.line_at(song.length / 2);
    }
    let _ = fk_midi::trailing_chunks(data).count();
});
