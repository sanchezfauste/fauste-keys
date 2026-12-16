//! The style writer (Phase 7 design §7.4, R65): a format-0 Standard MIDI
//! File with the generation marker, the setup and the section markers,
//! then the chord tables and the other chunks the style was read with.
//! Reading back what it writes gives the same [`Style`] (but warnings).

use crate::casm::TableKind;
use crate::style::{Generation, Style, StyleEvent, StyleEventKind};

fn vlq(mut v: u32, out: &mut Vec<u8>) {
    let mut buf = [0u8; 5];
    let mut n = 0;
    loop {
        if let Some(b) = buf.get_mut(n) {
            *b = (v & 0x7F) as u8;
        }
        n += 1;
        v >>= 7;
        if v == 0 || n == buf.len() {
            break;
        }
    }
    for i in (0..n).rev() {
        let b = buf.get(i).copied().unwrap_or(0);
        out.push(if i > 0 { b | 0x80 } else { b });
    }
}

/// The track being written: absolute ticks turned into deltas.
struct Track {
    data: Vec<u8>,
    at: u64,
}

impl Track {
    fn delta(&mut self, tick: u64) {
        let d = tick.saturating_sub(self.at);
        // A delta past what a quantity holds is split with empty text.
        let mut d = d;
        while d > 0x0FFF_FFFF {
            vlq(0x0FFF_FFFF, &mut self.data);
            self.data.extend([0xFF, 0x01, 0x00]);
            d -= 0x0FFF_FFFF;
        }
        vlq(d as u32, &mut self.data);
        self.at = self.at.max(tick);
    }

    fn meta(&mut self, tick: u64, kind: u8, data: &[u8]) {
        self.delta(tick);
        self.data.extend([0xFF, kind]);
        vlq(data.len() as u32, &mut self.data);
        self.data.extend_from_slice(data);
    }

    fn event(&mut self, tick: u64, ev: &StyleEvent) {
        match &ev.kind {
            StyleEventKind::Channel(m) => {
                self.delta(tick);
                let (b, n) = m.to_bytes();
                self.data.extend_from_slice(b.get(..n).unwrap_or(&[]));
            }
            StyleEventKind::SysEx(bytes) => {
                self.delta(tick);
                self.data.push(0xF0);
                vlq(bytes.len() as u32, &mut self.data);
                self.data.extend_from_slice(bytes);
            }
        }
    }
}

fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(tag);
    out.extend((body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
}

/// The style as a file.
pub fn write_style(style: &Style) -> Vec<u8> {
    let (num, denom) = style.time_signature;
    let bar =
        u64::from(style.ticks_per_quarter) * 4 * u64::from(num.max(1)) / u64::from(denom.max(1));
    let mut t = Track {
        data: Vec::new(),
        at: 0,
    };
    let us = (6_000_000_000u64 + u64::from(style.tempo.max(1)) / 2) / u64::from(style.tempo.max(1));
    let us = us.min(0xFF_FFFF) as u32;
    t.meta(0, 0x51, us.to_be_bytes().get(1..).unwrap_or(&[]));
    t.meta(0, 0x58, &[num, denom.max(1).trailing_zeros() as u8, 24, 8]);
    match style.generation {
        Generation::Sff1 => t.meta(0, 0x06, b"SFF1"),
        Generation::Sff2 => t.meta(0, 0x06, b"SFF2"),
        Generation::Unmarked => {}
    }
    t.meta(0, 0x06, b"SInt");
    // Setup ticks count from the last marker: one going back starts a new
    // `SInt` where the track is.
    let mut base = 0u64;
    let mut prev = 0u32;
    for ev in &style.setup {
        if ev.tick < prev {
            base = t.at;
            t.meta(base, 0x06, b"SInt");
        }
        prev = ev.tick;
        t.event(base + u64::from(ev.tick), ev);
    }
    // The setup lasts whole bars, at least one, past its last event.
    let last = t.at + u64::from(!style.setup.is_empty());
    let bar = bar.max(1);
    let mut start = last.div_ceil(bar).max(1) * bar;
    for s in &style.sections {
        t.meta(start, 0x06, s.section.name().as_str().as_bytes());
        // An event at the very end (a note-off) stays before the next marker.
        for ev in s.events.iter().filter(|e| e.tick <= s.length_ticks) {
            t.event(start + u64::from(ev.tick), ev);
        }
        start += u64::from(s.length_ticks);
    }
    t.delta(start);
    t.data.extend([0xFF, 0x2F, 0x00]);

    let mut out = Vec::new();
    let mut head = Vec::new();
    head.extend(0u16.to_be_bytes());
    head.extend(1u16.to_be_bytes());
    head.extend(style.ticks_per_quarter.to_be_bytes());
    chunk(&mut out, b"MThd", &head);
    chunk(&mut out, b"MTrk", &t.data);
    if !style.chord_tables.is_empty() {
        let mut casm = Vec::new();
        for g in &style.chord_tables {
            let mut cseg = Vec::new();
            let mut sdec = Vec::new();
            for (i, s) in g.sections.iter().enumerate() {
                if i > 0 {
                    sdec.push(b',');
                }
                sdec.extend_from_slice(s.name().as_str().as_bytes());
            }
            chunk(&mut cseg, b"Sdec", &sdec);
            for table in &g.tables {
                let tag = match table.kind {
                    TableKind::Ctab => b"Ctab",
                    TableKind::Ctb2 => b"Ctb2",
                };
                chunk(&mut cseg, tag, &table.body);
            }
            for table in &g.tables {
                if let Some(c) = table.cntt {
                    chunk(&mut cseg, b"Cntt", &c);
                }
            }
            chunk(&mut casm, b"CSEG", &cseg);
        }
        chunk(&mut out, b"CASM", &casm);
    }
    for (tag, body) in &style.extra_chunks {
        chunk(&mut out, tag, body);
    }
    out
}
