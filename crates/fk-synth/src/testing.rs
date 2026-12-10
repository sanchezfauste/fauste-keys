//! Writers for test fixtures (feature `testing`).

/// A generator: operator and amount.
pub type GenRecord = (u16, [u8; 2]);

struct SampleSpec {
    name: String,
    data: Vec<i16>,
    rate: u32,
    root: u8,
    looped: Option<(u32, u32)>,
    /// SF3: Ogg Vorbis bytes stored instead of `data`.
    compressed: Option<Vec<u8>>,
}

struct Header {
    name: String,
    bank: u16,
    program: u16,
    zones: Vec<Vec<GenRecord>>,
}

/// Builds a minimal SoundFont 2 file. Samples are followed by 46 frames of
/// silence, loops are given relative to their sample, and every list ends
/// with its terminal record.
#[derive(Default)]
pub struct Sf2Writer {
    name: String,
    samples: Vec<SampleSpec>,
    instruments: Vec<Header>,
    presets: Vec<Header>,
}

fn name20(name: &str) -> [u8; 20] {
    let mut out = [0u8; 20];
    for (o, b) in out.iter_mut().zip(name.bytes().take(19)) {
        *o = b;
    }
    out
}

fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(tag);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

fn list(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut inner = kind.to_vec();
    inner.extend_from_slice(body);
    let mut out = Vec::new();
    chunk(&mut out, b"LIST", &inner);
    out
}

/// Writes headers, bags and generators; returns (headers, bags, mods, gens).
fn zones(
    headers: &[Header],
    header: impl Fn(&Header, u16, &mut Vec<u8>),
    terminal: &str,
) -> [Vec<u8>; 4] {
    let (mut hdr, mut bags, mut gens) = (Vec::new(), Vec::new(), Vec::new());
    let (mut bag_i, mut gen_i) = (0u16, 0u16);
    for h in headers {
        header(h, bag_i, &mut hdr);
        for z in &h.zones {
            bags.extend_from_slice(&gen_i.to_le_bytes());
            bags.extend_from_slice(&0u16.to_le_bytes());
            bag_i += 1;
            for (oper, amount) in z {
                gens.extend_from_slice(&oper.to_le_bytes());
                gens.extend_from_slice(amount);
                gen_i += 1;
            }
        }
    }
    header(
        &Header {
            name: terminal.into(),
            bank: 0,
            program: 0,
            zones: Vec::new(),
        },
        bag_i,
        &mut hdr,
    );
    bags.extend_from_slice(&gen_i.to_le_bytes());
    bags.extend_from_slice(&0u16.to_le_bytes());
    gens.extend_from_slice(&[0; 4]);
    [hdr, bags, vec![0; 10], gens]
}

impl Sf2Writer {
    pub fn new() -> Sf2Writer {
        Sf2Writer {
            name: "Test".into(),
            ..Sf2Writer::default()
        }
    }

    pub fn name(mut self, name: &str) -> Self {
        self.name = name.into();
        self
    }

    pub fn sample(
        mut self,
        name: &str,
        data: &[i16],
        rate: u32,
        root: u8,
        looped: Option<(u32, u32)>,
    ) -> Self {
        self.samples.push(SampleSpec {
            name: name.into(),
            data: data.to_vec(),
            rate,
            root,
            looped,
            compressed: None,
        });
        self
    }

    /// An SF3 sample: `ogg` is a whole Ogg Vorbis file; `looped` counts
    /// decoded frames.
    pub fn compressed_sample(
        mut self,
        name: &str,
        ogg: &[u8],
        rate: u32,
        root: u8,
        looped: Option<(u32, u32)>,
    ) -> Self {
        self.samples.push(SampleSpec {
            name: name.into(),
            data: Vec::new(),
            rate,
            root,
            looped,
            compressed: Some(ogg.to_vec()),
        });
        self
    }

    pub fn instrument(mut self, name: &str, zones: &[&[GenRecord]]) -> Self {
        let zones = zones.iter().map(|z| z.to_vec()).collect();
        self.instruments.push(Header {
            name: name.into(),
            bank: 0,
            program: 0,
            zones,
        });
        self
    }

    pub fn preset(mut self, name: &str, bank: u16, program: u16, zones: &[&[GenRecord]]) -> Self {
        let zones = zones.iter().map(|z| z.to_vec()).collect();
        self.presets.push(Header {
            name: name.into(),
            bank,
            program,
            zones,
        });
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let mut info = Vec::new();
        chunk(&mut info, b"ifil", &[2, 0, 4, 0]);
        let mut inam = self.name.as_bytes().to_vec();
        inam.push(0);
        chunk(&mut info, b"INAM", &inam);

        let mut smpl = Vec::new();
        let mut shdr = Vec::new();
        let mut at = 0u32;
        for s in &self.samples {
            // Uncompressed positions count frames; an SF3 sample's start
            // and end are byte offsets, its loop relative to its start.
            let (start, len, kind) = match &s.compressed {
                Some(bytes) => {
                    smpl.extend_from_slice(bytes);
                    if bytes.len() % 2 == 1 {
                        smpl.push(0);
                    }
                    let start = at * 2;
                    at += (bytes.len() as u32).div_ceil(2);
                    (start, bytes.len() as u32, 0x11u16)
                }
                None => {
                    for v in &s.data {
                        smpl.extend_from_slice(&v.to_le_bytes());
                    }
                    smpl.extend_from_slice(&[0; 46 * 2]);
                    let len = s.data.len() as u32;
                    let start = at;
                    at += len + 46;
                    (start, len, 1u16)
                }
            };
            let (ls, le) = s.looped.unwrap_or((0, len));
            shdr.extend_from_slice(&name20(&s.name));
            // SF3 loop points count from the decoded sample's start.
            let base = if s.compressed.is_some() { 0 } else { start };
            for v in [start, start + len, base + ls, base + le, s.rate] {
                shdr.extend_from_slice(&v.to_le_bytes());
            }
            shdr.push(s.root);
            shdr.push(0);
            shdr.extend_from_slice(&0u16.to_le_bytes());
            shdr.extend_from_slice(&kind.to_le_bytes());
        }
        shdr.extend_from_slice(&name20("EOS"));
        shdr.extend_from_slice(&[0; 26]);
        let mut sdta = Vec::new();
        chunk(&mut sdta, b"smpl", &smpl);

        let [phdr, pbag, pmod, pgen] = zones(
            &self.presets,
            |h, bag, out| {
                out.extend_from_slice(&name20(&h.name));
                for v in [h.program, h.bank, bag] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                out.extend_from_slice(&[0; 12]);
            },
            "EOP",
        );
        let [inst, ibag, imod, igen] = zones(
            &self.instruments,
            |h, bag, out| {
                out.extend_from_slice(&name20(&h.name));
                out.extend_from_slice(&bag.to_le_bytes());
            },
            "EOI",
        );
        let mut pdta = Vec::new();
        for (tag, body) in [
            (b"phdr", &phdr),
            (b"pbag", &pbag),
            (b"pmod", &pmod),
            (b"pgen", &pgen),
            (b"inst", &inst),
            (b"ibag", &ibag),
            (b"imod", &imod),
            (b"igen", &igen),
            (b"shdr", &shdr),
        ] {
            chunk(&mut pdta, tag, body);
        }

        let mut form = b"sfbk".to_vec();
        form.extend(list(b"INFO", &info));
        form.extend(list(b"sdta", &sdta));
        form.extend(list(b"pdta", &pdta));
        let mut out = Vec::new();
        chunk(&mut out, b"RIFF", &form);
        out
    }
}

/// Builds a WAV file: PCM 16 or 24 bit, or 32-bit float, with an optional
/// `smpl` loop (end exclusive here, written inclusive as the format says).
pub struct WavWriter {
    rate: u32,
    channels: u16,
    bits: u16,
    float: bool,
    samples: Vec<f32>,
    looped: Option<(u32, u32)>,
}

impl WavWriter {
    pub fn new(rate: u32, channels: u16) -> WavWriter {
        WavWriter {
            rate,
            channels,
            bits: 16,
            float: false,
            samples: Vec::new(),
            looped: None,
        }
    }

    pub fn bits(mut self, bits: u16) -> Self {
        self.bits = bits;
        self
    }

    pub fn float(mut self, float: bool) -> Self {
        self.float = float;
        if float {
            self.bits = 32;
        }
        self
    }

    /// Interleaved values in −1..1.
    pub fn samples(mut self, values: &[f32]) -> Self {
        self.samples = values.to_vec();
        self
    }

    pub fn loop_points(mut self, looped: Option<(u32, u32)>) -> Self {
        self.looped = looped;
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let bytes_per = self.bits / 8;
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&(if self.float { 3u16 } else { 1u16 }).to_le_bytes());
        fmt.extend_from_slice(&self.channels.to_le_bytes());
        fmt.extend_from_slice(&self.rate.to_le_bytes());
        let block = self.channels * bytes_per;
        fmt.extend_from_slice(&(self.rate * u32::from(block)).to_le_bytes());
        fmt.extend_from_slice(&block.to_le_bytes());
        fmt.extend_from_slice(&self.bits.to_le_bytes());
        let mut data = Vec::new();
        for &x in &self.samples {
            let x = x.clamp(-1.0, 1.0);
            match (self.float, self.bits) {
                (true, _) => data.extend_from_slice(&x.to_le_bytes()),
                (false, 32) => {
                    let v = (f64::from(x) * 2_147_483_647.0).round() as i32;
                    data.extend_from_slice(&v.to_le_bytes());
                }
                (false, 24) => {
                    let v = (x * 8_388_607.0).round() as i32;
                    data.extend_from_slice(&v.to_le_bytes()[..3]);
                }
                _ => data.extend_from_slice(&((x * 32767.0).round() as i16).to_le_bytes()),
            }
        }
        let mut form = b"WAVE".to_vec();
        chunk(&mut form, b"fmt ", &fmt);
        chunk(&mut form, b"data", &data);
        if let Some((start, end)) = self.looped {
            // Header: seven zero fields, then one loop, then no sampler data.
            let mut smpl = vec![0u8; 28];
            smpl.extend_from_slice(&1u32.to_le_bytes());
            smpl.extend_from_slice(&0u32.to_le_bytes());
            for v in [0u32, 0, start, end.saturating_sub(1), 0, 0] {
                smpl.extend_from_slice(&v.to_le_bytes());
            }
            chunk(&mut form, b"smpl", &smpl);
        }
        let mut out = Vec::new();
        chunk(&mut out, b"RIFF", &form);
        out
    }
}

/// Files in memory, for SFZ tests.
pub struct MemFiles(pub std::collections::HashMap<std::path::PathBuf, Vec<u8>>);

impl crate::sfz::FileSource for MemFiles {
    fn read(&self, path: &std::path::Path) -> std::io::Result<Vec<u8>> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
    }

    fn size(&self, path: &std::path::Path) -> Option<u64> {
        self.0.get(path).map(|b| b.len() as u64)
    }
}
