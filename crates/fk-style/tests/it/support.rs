//! Builders of style files for tests.

use fk_midi::testing::{SmfWriter, meta};

pub const TPQ: u16 = 1920;
pub const BAR: u32 = TPQ as u32 * 4;

/// One event of a test track at an absolute tick.
pub enum Ev {
    Marker(&'static str),
    Tempo(u32),
    TimeSig(u8, u8),
    NoteOn(u8, u8, u8),
    NoteOff(u8, u8),
    Program(u8, u8),
    SysEx(&'static [u8]),
}

fn bytes(ev: &Ev) -> Vec<u8> {
    match ev {
        Ev::Marker(name) => meta(0x06, name.as_bytes()),
        Ev::Tempo(us) => meta(0x51, &us.to_be_bytes()[1..]),
        Ev::TimeSig(num, denom) => meta(0x58, &[*num, denom.trailing_zeros() as u8, 24, 8]),
        Ev::NoteOn(ch, key, vel) => vec![0x90 | ch, *key, *vel],
        Ev::NoteOff(ch, key) => vec![0x80 | ch, *key, 0],
        Ev::Program(ch, p) => vec![0xC0 | ch, *p],
        Ev::SysEx(data) => {
            let mut v = vec![0xF0, data.len() as u8];
            v.extend_from_slice(data);
            v
        }
    }
}

/// The delta-timed events of a track given at absolute ticks; the last
/// entry's tick is where the end of track goes (pass a `None` event).
pub fn track(events: &[(u32, Option<Ev>)]) -> Vec<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    let mut last = 0;
    let mut pending = 0;
    for (tick, ev) in events {
        let delta = tick - last + pending;
        last = *tick;
        match ev {
            Some(ev) => {
                out.push((delta, bytes(ev)));
                pending = 0;
            }
            // Carried into the end of track's delta: encode as a text event.
            None => out.push((delta, meta(0x01, b""))),
        }
    }
    out
}

/// A format-0 style file with `chunks` after the track.
pub fn style(events: &[(u32, Option<Ev>)], chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut w = SmfWriter::new(0, TPQ).track(&track(events));
    for (tag, body) in chunks {
        w = w.chunk(*tag, body);
    }
    w.build()
}

/// The usual head of a generation-2 style: markers and setup at tick 0.
pub fn head() -> Vec<(u32, Option<Ev>)> {
    vec![
        (0, Some(Ev::Tempo(500_000))),
        (0, Some(Ev::TimeSig(4, 4))),
        (0, Some(Ev::Marker("SFF2"))),
        (0, Some(Ev::Marker("SInt"))),
        (0, Some(Ev::Program(8, 0))),
        (0, Some(Ev::SysEx(&[0x7E, 0x7F, 0x09, 0x01, 0xF7]))),
    ]
}
