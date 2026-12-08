//! Builders of MIDI files for tests (this crate's and other crates').

/// Writes a variable-length quantity.
pub fn vlq(mut v: u32) -> Vec<u8> {
    let mut out = vec![(v & 0x7F) as u8];
    v >>= 7;
    while v > 0 {
        out.push(((v & 0x7F) as u8) | 0x80);
        v >>= 7;
    }
    out.reverse();
    out
}

/// The bytes of a meta event (`FF kind len data`).
pub fn meta(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, kind];
    out.extend(vlq(data.len() as u32));
    out.extend_from_slice(data);
    out
}

/// Builds a Standard MIDI File chunk by chunk.
pub struct SmfWriter {
    format: u16,
    division: u16,
    tracks: u16,
    body: Vec<u8>,
}

impl SmfWriter {
    pub fn new(format: u16, division: u16) -> Self {
        Self {
            format,
            division,
            tracks: 0,
            body: Vec::new(),
        }
    }

    /// Adds a track from `(delta ticks, raw event bytes)`; raw bytes may omit
    /// the status byte (running status). An end-of-track event is appended.
    pub fn track(self, events: &[(u32, Vec<u8>)]) -> Self {
        let mut data = Vec::new();
        for (delta, bytes) in events {
            data.extend(vlq(*delta));
            data.extend_from_slice(bytes);
        }
        data.extend([0x00, 0xFF, 0x2F, 0x00]);
        let len = data.len() as u32;
        self.raw_track(len, &data)
    }

    /// Adds an `MTrk` chunk with a declared length that may lie.
    pub fn raw_track(mut self, declared_len: u32, body: &[u8]) -> Self {
        self.tracks += 1;
        self.body.extend(b"MTrk");
        self.body.extend(declared_len.to_be_bytes());
        self.body.extend_from_slice(body);
        self
    }

    /// Adds a chunk after the tracks (it does not count as a track).
    pub fn chunk(mut self, tag: [u8; 4], body: &[u8]) -> Self {
        self.body.extend(tag);
        self.body.extend((body.len() as u32).to_be_bytes());
        self.body.extend_from_slice(body);
        self
    }

    pub fn build(self) -> Vec<u8> {
        let mut out = Vec::from(*b"MThd");
        out.extend(6u32.to_be_bytes());
        out.extend(self.format.to_be_bytes());
        out.extend(self.tracks.to_be_bytes());
        out.extend(self.division.to_be_bytes());
        out.extend(self.body);
        out
    }
}
