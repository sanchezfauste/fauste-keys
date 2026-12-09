//! Style files and folders for the tests.

use std::path::{Path, PathBuf};

use fk_midi::testing::{SmfWriter, meta};

/// A sub-chunk: tag, big-endian length, body.
fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = tag.to_vec();
    v.extend((body.len() as u32).to_be_bytes());
    v.extend_from_slice(body);
    v
}

/// The bytes of a small valid style at `tempo_us` per quarter, with an
/// `FNRc` chunk of `songs` (title, genre) at 90 BPM when any.
pub fn style_file(tempo_us: u32, songs: &[(&str, &str)]) -> Vec<u8> {
    let tpq: u16 = 480;
    let bar = u32::from(tpq) * 4;
    let t = tempo_us.to_be_bytes();
    let events: Vec<(u32, Vec<u8>)> = vec![
        (0, meta(0x51, &[t[1], t[2], t[3]])),
        (0, meta(0x58, &[3, 2, 24, 8])),
        (0, meta(0x06, b"SFF1")),
        (0, meta(0x06, b"SInt")),
        (bar, meta(0x06, b"Main A")),
        (0, vec![0x99, 36, 100]),
        (240, vec![0x89, 36, 0]),
        (bar - 240, meta(0x01, b"")),
    ];
    let mut w = SmfWriter::new(0, tpq).track(&events);
    if !songs.is_empty() {
        let mut body = Vec::new();
        for (title, genre) in songs {
            let mut data = 666_667u32.to_be_bytes()[1..].to_vec();
            data.extend([4, 4]);
            data.extend(chunk(b"Mnam", title.as_bytes()));
            data.extend(chunk(b"Gnam", genre.as_bytes()));
            body.extend(chunk(b"FNRP", &data));
        }
        w = w.chunk(*b"FNRc", &body);
    }
    w.build()
}

/// Writes `bytes` at `dir/rel`, making the folders (a failure shows up as
/// a missing file in the test).
pub fn put(dir: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(rel);
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&p, bytes);
    p
}

/// A plain valid style.
pub fn plain() -> Vec<u8> {
    style_file(500_000, &[])
}
