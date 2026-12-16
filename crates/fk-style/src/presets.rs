//! The `OTSc` chunk: up to four keyboard presets, one `MTrk` each, whose
//! channels 0–3 set up Right 1, Right 2, Right 3 and Left (Phase 5 design
//! §5.2). Total: damage ends a track's read with what was read; system
//! exclusive and meta events are skipped.

use crate::casm::{chunk_at, find, track_end};

/// The most presets a style offers.
pub const MAX_PRESETS: usize = 4;

/// How one keyboard part is set up by a preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresetPart {
    /// Bank MSB · 128 + LSB.
    pub bank: u16,
    pub program: u8,
    /// CC7.
    pub volume: u8,
    /// CC10.
    pub pan: u8,
    /// CC91.
    pub reverb: u8,
    /// CC93.
    pub chorus: u8,
}

/// One preset: Right 1, Right 2, Right 3, Left; `None` = the part is off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StylePreset {
    pub parts: [Option<PresetPart>; 4],
}

/// A channel's settings while its track is read.
#[derive(Clone, Copy)]
struct Channel {
    msb: u8,
    lsb: u8,
    program: Option<u8>,
    volume: u8,
    pan: u8,
    reverb: u8,
    chorus: u8,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            msb: 0,
            lsb: 0,
            program: None,
            volume: 100,
            pan: 64,
            reverb: 40,
            chorus: 0,
        }
    }
}

/// The presets of a style file's `OTSc` chunk; empty without one.
pub fn parse_presets(bytes: &[u8]) -> Vec<StylePreset> {
    let Some(body) = body(bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut pos = 0;
    while out.len() < MAX_PRESETS
        && let Some((tag, data, next)) = chunk_at(body, pos)
    {
        if &tag != b"MTrk" {
            break;
        }
        // A track without sounds still holds its number.
        out.push(preset(data).unwrap_or_default());
        pos = next;
    }
    out
}

/// The body of the `OTSc` chunk: by walking the chunks after the track,
/// else by looking for its tag.
pub(crate) fn body(bytes: &[u8]) -> Option<&[u8]> {
    let start = track_end(bytes).unwrap_or(0);
    let mut pos = start;
    while let Some((tag, body, next)) = chunk_at(bytes, pos) {
        if &tag == b"OTSc" {
            return Some(body);
        }
        if !tag.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
            break;
        }
        pos = next;
    }
    let at = find(bytes, start, bytes.len(), b"OTSc")?;
    chunk_at(bytes, at).map(|(_, body, _)| body)
}

/// A variable-length quantity at `pos`; the value and the next position.
fn varlen(data: &[u8], mut pos: usize) -> Option<(usize, usize)> {
    let mut v = 0usize;
    for _ in 0..4 {
        let b = *data.get(pos)?;
        pos += 1;
        v = (v << 7) | usize::from(b & 0x7F);
        if b & 0x80 == 0 {
            return Some((v, pos));
        }
    }
    None
}

/// One track's preset; `None` when it sets up no part.
fn preset(data: &[u8]) -> Option<StylePreset> {
    let mut ch = [Channel::default(); 4];
    let mut pos = 0;
    let mut running = 0u8;
    while pos < data.len() {
        let Some((_, p)) = varlen(data, pos) else {
            break;
        };
        pos = p;
        let Some(&first) = data.get(pos) else {
            break;
        };
        let status = if first & 0x80 != 0 {
            pos += 1;
            first
        } else {
            running
        };
        match status {
            0xF0 | 0xF7 => {
                let Some((len, p)) = varlen(data, pos) else {
                    break;
                };
                pos = p.saturating_add(len);
                running = 0;
                continue;
            }
            0xFF => {
                let Some((len, p)) = varlen(data, pos + 1) else {
                    break;
                };
                if data.get(pos) == Some(&0x2F) {
                    break;
                }
                pos = p.saturating_add(len);
                running = 0;
                continue;
            }
            s if s & 0x80 == 0 => break,
            _ => running = status,
        }
        let kind = status & 0xF0;
        let size = if matches!(kind, 0xC0 | 0xD0) { 1 } else { 2 };
        let Some(args) = data.get(pos..pos + size) else {
            break;
        };
        pos += size;
        let Some(c) = ch.get_mut(usize::from(status & 0x0F)) else {
            continue;
        };
        match (kind, args) {
            (0xB0, [0, v]) => c.msb = *v,
            (0xB0, [32, v]) => c.lsb = *v,
            (0xB0, [7, v]) => c.volume = *v,
            (0xB0, [10, v]) => c.pan = *v,
            (0xB0, [91, v]) => c.reverb = *v,
            (0xB0, [93, v]) => c.chorus = *v,
            (0xC0, [p]) => c.program = Some(*p),
            _ => {}
        }
    }
    let parts = ch.map(|c| {
        c.program.map(|program| PresetPart {
            bank: u16::from(c.msb & 0x7F) * 128 + u16::from(c.lsb & 0x7F),
            program: program & 0x7F,
            volume: c.volume & 0x7F,
            pan: c.pan & 0x7F,
            reverb: c.reverb & 0x7F,
            chorus: c.chorus & 0x7F,
        })
    });
    parts
        .iter()
        .any(Option::is_some)
        .then_some(StylePreset { parts })
}
