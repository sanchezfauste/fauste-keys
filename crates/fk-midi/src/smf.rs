//! The Standard MIDI File reader (spec §5.2). Total: any input gives a value
//! or a typed error, never a panic, and never allocates more than the bytes
//! actually present.

use crate::error::{SmfError, SmfWarning};
use crate::message::{MidiMessage, data_len};

/// Time base of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Division {
    TicksPerQuarter(u16),
    Smpte { fps: i8, ticks_per_frame: u8 },
}

/// A parsed file.
#[derive(Clone, Debug, PartialEq)]
pub struct Smf {
    pub format: u16,
    pub division: Division,
    pub tracks: Vec<Track>,
    pub warnings: Vec<SmfWarning>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub events: Vec<TrackEvent>,
}

/// An event at an absolute tick.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackEvent {
    pub tick: u64,
    pub kind: EventKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EventKind {
    Channel(MidiMessage),
    /// The bytes after `F0` (or the `F7` escape), as stored.
    SysEx(Vec<u8>),
    Meta(MetaEvent),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MetaEvent {
    /// Microseconds per quarter note.
    Tempo(u32),
    TimeSignature {
        num: u8,
        denom_pow2: u8,
        clocks: u8,
        thirty_seconds: u8,
    },
    KeySignature {
        sharps: i8,
        minor: bool,
    },
    Marker(Vec<u8>),
    /// Text (1), copyright (2), instrument name (4), cue point (7).
    Text {
        kind: u8,
        bytes: Vec<u8>,
    },
    Lyric(Vec<u8>),
    TrackName(Vec<u8>),
    EndOfTrack,
    Other {
        kind: u8,
        data: Vec<u8>,
    },
}

/// A bounds-checked reader over a byte slice.
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn u8(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.bytes.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }

    fn u16(&mut self) -> Option<u16> {
        let s = self.take(2)?;
        Some(u16::from_be_bytes([*s.first()?, *s.get(1)?]))
    }

    fn u32(&mut self) -> Option<u32> {
        let s = self.take(4)?;
        Some(u32::from_be_bytes([
            *s.first()?,
            *s.get(1)?,
            *s.get(2)?,
            *s.get(3)?,
        ]))
    }

    /// A variable-length quantity of at most 4 bytes.
    fn vlq(&mut self) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..4 {
            let b = self.u8()?;
            v = (v << 7) | u32::from(b & 0x7F);
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
}

/// A chunk: its tag, its body (cut to the bytes present) and whether the
/// declared length ran past the end.
struct Chunk<'a> {
    tag: [u8; 4],
    body: &'a [u8],
    truncated: bool,
}

fn read_chunk<'a>(c: &mut Cursor<'a>) -> Option<Chunk<'a>> {
    let t = c.take(4)?;
    let tag = [*t.first()?, *t.get(1)?, *t.get(2)?, *t.get(3)?];
    let len = usize::try_from(c.u32()?).ok()?;
    let rest = c.bytes.len().saturating_sub(c.pos);
    let truncated = len > rest;
    let body = c.take(len.min(rest))?;
    Some(Chunk {
        tag,
        body,
        truncated,
    })
}

/// Parses a Standard MIDI File of format 0 or 1.
pub fn parse_smf(bytes: &[u8], max_bytes: usize) -> Result<Smf, SmfError> {
    if bytes.len() > max_bytes {
        return Err(SmfError::TooLarge {
            len: bytes.len(),
            max: max_bytes,
        });
    }
    if !bytes.starts_with(b"MThd") {
        return Err(SmfError::NotSmf);
    }
    let mut c = Cursor::new(bytes);
    let header = read_chunk(&mut c).ok_or(SmfError::BadHeader)?;
    let mut h = Cursor::new(header.body);
    let (format, ntrks, div) = match (h.u16(), h.u16(), h.u16()) {
        (Some(f), Some(n), Some(d)) => (f, n, d),
        _ => return Err(SmfError::BadHeader),
    };
    match format {
        0 | 1 => {}
        2 => return Err(SmfError::Format2Unsupported),
        _ => return Err(SmfError::BadHeader),
    }
    let division = if div & 0x8000 != 0 {
        Division::Smpte {
            fps: (div >> 8) as u8 as i8,
            ticks_per_frame: (div & 0xFF) as u8,
        }
    } else {
        Division::TicksPerQuarter(div)
    };
    let mut smf = Smf {
        format,
        division,
        tracks: Vec::new(),
        warnings: Vec::new(),
    };
    while smf.tracks.len() < usize::from(ntrks) && !c.at_end() {
        let Some(chunk) = read_chunk(&mut c) else {
            break;
        };
        if &chunk.tag != b"MTrk" {
            continue;
        }
        let index = smf.tracks.len();
        let (track, warning) = read_track(chunk.body, chunk.truncated, index);
        smf.tracks.push(track);
        smf.warnings.extend(warning);
    }
    Ok(smf)
}

fn read_track(body: &[u8], truncated: bool, index: usize) -> (Track, Option<SmfWarning>) {
    let mut c = Cursor::new(body);
    let mut track = Track::default();
    let mut tick = 0u64;
    let mut running: Option<u8> = None;
    let cut = SmfWarning::TruncatedTrack { track: index };
    while !c.at_end() {
        let start = c.pos;
        let Some(delta) = c.vlq() else {
            return (track, Some(cut));
        };
        tick = tick.saturating_add(u64::from(delta));
        let Some(first) = c.peek() else {
            return (track, Some(cut));
        };
        let kind = match first {
            0xFF => {
                c.pos += 1;
                let (Some(kind), Some(len)) = (c.u8(), c.vlq()) else {
                    return (track, Some(cut));
                };
                let Some(data) = c.take(len as usize) else {
                    return (track, Some(cut));
                };
                let meta = meta_event(kind, data);
                if meta == MetaEvent::EndOfTrack {
                    track.events.push(TrackEvent {
                        tick,
                        kind: EventKind::Meta(meta),
                    });
                    break;
                }
                EventKind::Meta(meta)
            }
            0xF0 | 0xF7 => {
                c.pos += 1;
                let Some(len) = c.vlq() else {
                    return (track, Some(cut));
                };
                let Some(data) = c.take(len as usize) else {
                    return (track, Some(cut));
                };
                EventKind::SysEx(data.to_vec())
            }
            0x80..=0xEF => {
                c.pos += 1;
                running = Some(first);
                match channel_event(&mut c, first) {
                    Some(m) => EventKind::Channel(m),
                    None if c.at_end() => return (track, Some(cut)),
                    None => {
                        return (
                            track,
                            Some(SmfWarning::BadEvent {
                                track: index,
                                offset: start,
                            }),
                        );
                    }
                }
            }
            0x00..=0x7F => {
                let Some(status) = running else {
                    return (
                        track,
                        Some(SmfWarning::BadEvent {
                            track: index,
                            offset: start,
                        }),
                    );
                };
                match channel_event(&mut c, status) {
                    Some(m) => EventKind::Channel(m),
                    None if c.at_end() => return (track, Some(cut)),
                    None => {
                        return (
                            track,
                            Some(SmfWarning::BadEvent {
                                track: index,
                                offset: start,
                            }),
                        );
                    }
                }
            }
            _ => {
                return (
                    track,
                    Some(SmfWarning::BadEvent {
                        track: index,
                        offset: start,
                    }),
                );
            }
        };
        track.events.push(TrackEvent { tick, kind });
    }
    (track, truncated.then_some(cut))
}

fn channel_event(c: &mut Cursor<'_>, status: u8) -> Option<MidiMessage> {
    let data = c.take(data_len(status))?;
    MidiMessage::from_status(status, data)
}

fn meta_event(kind: u8, data: &[u8]) -> MetaEvent {
    let b = |i: usize| data.get(i).copied();
    match kind {
        0x51 => match (b(0), b(1), b(2)) {
            (Some(x), Some(y), Some(z)) => MetaEvent::Tempo(u32::from_be_bytes([0, x, y, z])),
            _ => MetaEvent::Other {
                kind,
                data: data.to_vec(),
            },
        },
        0x58 => match (b(0), b(1), b(2), b(3)) {
            (Some(num), Some(denom_pow2), Some(clocks), Some(thirty_seconds)) => {
                MetaEvent::TimeSignature {
                    num,
                    denom_pow2,
                    clocks,
                    thirty_seconds,
                }
            }
            _ => MetaEvent::Other {
                kind,
                data: data.to_vec(),
            },
        },
        0x59 => match (b(0), b(1)) {
            (Some(sf), Some(mi)) => MetaEvent::KeySignature {
                sharps: sf as i8,
                minor: mi != 0,
            },
            _ => MetaEvent::Other {
                kind,
                data: data.to_vec(),
            },
        },
        0x2F => MetaEvent::EndOfTrack,
        0x03 => MetaEvent::TrackName(data.to_vec()),
        0x05 => MetaEvent::Lyric(data.to_vec()),
        0x06 => MetaEvent::Marker(data.to_vec()),
        0x01 | 0x02 | 0x04 | 0x07 => MetaEvent::Text {
            kind,
            bytes: data.to_vec(),
        },
        _ => MetaEvent::Other {
            kind,
            data: data.to_vec(),
        },
    }
}

/// The complete chunks that follow the tracks the header declares (a style
/// file's `CASM`, `OTSc`, `MDB `…). Stops at the first chunk whose declared
/// length runs past the end of the file.
pub fn trailing_chunks(bytes: &[u8]) -> TrailingChunks<'_> {
    let mut c = Cursor::new(bytes);
    let mut done = true;
    if bytes.starts_with(b"MThd")
        && let Some(header) = read_chunk(&mut c)
    {
        let mut h = Cursor::new(header.body);
        let ntrks = h.u16().and_then(|_format| h.u16());
        if let Some(ntrks) = ntrks {
            let mut seen = 0u16;
            done = false;
            while seen < ntrks {
                match read_chunk(&mut c) {
                    Some(chunk) if !chunk.truncated => {
                        if &chunk.tag == b"MTrk" {
                            seen += 1;
                        }
                    }
                    _ => {
                        done = true;
                        break;
                    }
                }
            }
        }
    }
    TrailingChunks { cursor: c, done }
}

/// Iterator returned by [`trailing_chunks`].
pub struct TrailingChunks<'a> {
    cursor: Cursor<'a>,
    done: bool,
}

impl<'a> Iterator for TrailingChunks<'a> {
    type Item = ([u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        if self.done || self.cursor.at_end() {
            return None;
        }
        match read_chunk(&mut self.cursor) {
            Some(chunk) if !chunk.truncated => Some((chunk.tag, chunk.body)),
            _ => {
                self.done = true;
                None
            }
        }
    }
}
