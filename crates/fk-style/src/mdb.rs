//! The `FNRc` chunk: the songs a style suits, with their tempo, meter,
//! genre and keywords (Phase 2 design §2.1). Total: bad lengths end the
//! read with what was read.

use crate::casm::{chunk_at, find, track_end};

/// One song record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SongEntry {
    pub title: String,
    pub genre: String,
    pub keywords: [String; 2],
    pub tempo_bpm: Option<f32>,
    /// (beats, beat unit).
    pub time_signature: Option<(u8, u8)>,
}

/// The songs of a style file's `FNRc` chunk; empty without one.
pub fn parse_mdb(bytes: &[u8]) -> Vec<SongEntry> {
    let Some(body) = mdb_body(bytes) else {
        return Vec::new();
    };
    let mut songs = Vec::new();
    let mut pos = 0;
    while let Some((tag, data, next)) = chunk_at(body, pos) {
        if &tag != b"FNRP" || next > body.len() {
            break;
        }
        if let Some(song) = record(data) {
            songs.push(song);
        }
        pos = next;
    }
    songs
}

/// The body of the `FNRc` chunk: by walking the chunks after the track,
/// else by looking for its tag.
fn mdb_body(bytes: &[u8]) -> Option<&[u8]> {
    let start = track_end(bytes).unwrap_or(0);
    let mut pos = start;
    while let Some((tag, body, next)) = chunk_at(bytes, pos) {
        if &tag == b"FNRc" {
            return Some(body);
        }
        if !tag.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
            break;
        }
        pos = next;
    }
    let at = find(bytes, start, bytes.len(), b"FNRc")?;
    chunk_at(bytes, at).map(|(_, body, _)| body)
}

fn record(data: &[u8]) -> Option<SongEntry> {
    let head = data.get(..5)?;
    let (t, beats, unit) = (head.get(..3)?, *head.get(3)?, *head.get(4)?);
    let us = u32::from_be_bytes([0, *t.first()?, *t.get(1)?, *t.get(2)?]);
    let mut song = SongEntry {
        tempo_bpm: (us > 0).then(|| 60_000_000.0 / us as f32),
        time_signature: (beats > 0 && unit > 0).then_some((beats, unit)),
        ..SongEntry::default()
    };
    let mut pos = 5;
    while let Some((tag, text, next)) = chunk_at(data, pos) {
        if next > data.len() {
            break;
        }
        let slot = match &tag {
            b"Mnam" => &mut song.title,
            b"Gnam" => &mut song.genre,
            b"Kwd1" => &mut song.keywords[0],
            b"Kwd2" => &mut song.keywords[1],
            _ => {
                pos = next;
                continue;
            }
        };
        *slot = latin1(text);
        pos = next;
    }
    Some(song)
}

/// Latin-1 text, trimmed of spaces and NULs.
fn latin1(bytes: &[u8]) -> String {
    let s: String = bytes.iter().map(|&b| char::from(b)).collect();
    s.trim_matches(|c: char| c == ' ' || c == '\0').to_owned()
}
