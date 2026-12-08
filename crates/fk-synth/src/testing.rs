//! Writers for test fixtures (feature `testing`).

/// A generator: operator and amount.
pub type GenRecord = (u16, [u8; 2]);

struct SampleSpec {
    name: String,
    data: Vec<i16>,
    rate: u32,
    root: u8,
    looped: Option<(u32, u32)>,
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
            for v in &s.data {
                smpl.extend_from_slice(&v.to_le_bytes());
            }
            smpl.extend_from_slice(&[0; 46 * 2]);
            let len = s.data.len() as u32;
            let (ls, le) = s.looped.unwrap_or((0, len));
            shdr.extend_from_slice(&name20(&s.name));
            for v in [at, at + len, at + ls, at + le, s.rate] {
                shdr.extend_from_slice(&v.to_le_bytes());
            }
            shdr.push(s.root);
            shdr.push(0);
            shdr.extend_from_slice(&0u16.to_le_bytes());
            shdr.extend_from_slice(&1u16.to_le_bytes());
            at += len + 46;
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
