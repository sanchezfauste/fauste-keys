//! SoundFont 2 files: the raw records of the `pdta` list and the sample
//! data, read without interpreting them. Total: any bytes give a file or
//! an error.

mod load;
mod riff;

pub use load::{LoadOptions, load_sf2};

use riff::{Chunk, chunks, list, name_at, u16_at, u32_at};

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Sf2Error {
    #[error("not a RIFF file")]
    NotRiff,
    #[error("not a SoundFont (RIFF form is not sfbk)")]
    NotSoundFont,
    #[error("missing chunk {0}")]
    MissingChunk(&'static str),
    #[error("chunk {0} is not a whole number of records")]
    BadRecordSize(&'static str),
    #[error("file too large")]
    TooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetHeader {
    pub name: String,
    pub program: u16,
    pub bank: u16,
    pub bag_index: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bag {
    pub gen_index: u16,
    pub mod_index: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gen {
    pub oper: u16,
    pub amount: [u8; 2],
}

impl Gen {
    pub fn as_i16(&self) -> i16 {
        i16::from_le_bytes(self.amount)
    }
    pub fn as_u16(&self) -> u16 {
        u16::from_le_bytes(self.amount)
    }
    /// A range generator: (low, high).
    pub fn as_range(&self) -> (u8, u8) {
        let [lo, hi] = self.amount;
        (lo, hi)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstHeader {
    pub name: String,
    pub bag_index: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleHeader {
    pub name: String,
    pub start: u32,
    pub end: u32,
    pub loop_start: u32,
    pub loop_end: u32,
    pub rate: u32,
    pub original_key: u8,
    pub correction: i8,
    pub link: u16,
    pub kind: u16,
}

/// A SoundFont's records. The header lists drop their terminal record
/// (`EOP`, `EOI`, `EOS`); bags and generators keep theirs, since it closes
/// the last zone.
#[derive(Clone, Debug)]
pub struct Sf2File<'a> {
    pub name: String,
    /// The `smpl` chunk: 16-bit little-endian frames.
    pub samples_raw: &'a [u8],
    pub presets: Vec<PresetHeader>,
    pub preset_bags: Vec<Bag>,
    pub preset_gens: Vec<Gen>,
    pub instruments: Vec<InstHeader>,
    pub inst_bags: Vec<Bag>,
    pub inst_gens: Vec<Gen>,
    pub sample_headers: Vec<SampleHeader>,
    /// Modulator records (other than terminals), which are not applied.
    pub ignored_modulators: usize,
}

/// The records of `body`, `size` bytes each.
fn records<'a, T>(
    body: Option<&'a [u8]>,
    tag: &'static str,
    size: usize,
    read: impl Fn(&'a [u8]) -> T,
) -> Result<Vec<T>, Sf2Error> {
    let body = body.ok_or(Sf2Error::MissingChunk(tag))?;
    if body.len() % size != 0 {
        return Err(Sf2Error::BadRecordSize(tag));
    }
    Ok(body.chunks_exact(size).map(read).collect())
}

fn drop_terminal<T>(mut v: Vec<T>) -> Vec<T> {
    v.pop();
    v
}

/// The body of chunk `tag` among `list`.
fn find<'a>(list: &[Chunk<'a>], tag: &[u8; 4]) -> Option<&'a [u8]> {
    list.iter().find(|c| &c.tag == tag).map(|c| c.body)
}

/// The chunks of a list; a lying size is an error.
fn sub_chunks(body: &[u8]) -> Result<Vec<Chunk<'_>>, Sf2Error> {
    chunks(body)
        .map(|c| c.map_err(|_| Sf2Error::BadRecordSize("LIST")))
        .collect()
}

pub fn read_sf2(bytes: &[u8]) -> Result<Sf2File<'_>, Sf2Error> {
    if bytes.get(..4) != Some(b"RIFF".as_slice()) {
        return Err(Sf2Error::NotRiff);
    }
    if bytes.get(8..12) != Some(b"sfbk".as_slice()) {
        return Err(Sf2Error::NotSoundFont);
    }
    // A RIFF size past the end reads what is there.
    let size = u32_at(bytes, 4) as usize;
    let end = size.saturating_add(8).min(bytes.len());
    let form = bytes.get(12..end).unwrap_or(&[]);

    let mut info = None;
    let mut sdta = None;
    let mut pdta = None;
    for chunk in chunks(form).map_while(Result::ok) {
        match list(&chunk) {
            Some((kind, body)) if &kind == b"INFO" => info = Some(body),
            Some((kind, body)) if &kind == b"sdta" => sdta = Some(body),
            Some((kind, body)) if &kind == b"pdta" => pdta = Some(body),
            _ => {}
        }
    }
    let pdta = sub_chunks(pdta.ok_or(Sf2Error::MissingChunk("pdta"))?)?;
    let name = info
        .map(|b| chunks(b).map_while(Result::ok).collect::<Vec<_>>())
        .and_then(|l| find(&l, b"INAM").map(|n| name_at(n, 0, n.len())))
        .unwrap_or_default();
    let samples_raw = match sdta {
        Some(body) => {
            let l: Vec<_> = chunks(body).map_while(Result::ok).collect();
            find(&l, b"smpl").unwrap_or(&[])
        }
        None => &[],
    };

    let bag = |r: &[u8]| Bag {
        gen_index: u16_at(r, 0),
        mod_index: u16_at(r, 2),
    };
    let generator = |r: &[u8]| Gen {
        oper: u16_at(r, 0),
        amount: [
            r.get(2).copied().unwrap_or(0),
            r.get(3).copied().unwrap_or(0),
        ],
    };
    let presets = records(find(&pdta, b"phdr"), "phdr", 38, |r| PresetHeader {
        name: name_at(r, 0, 20),
        program: u16_at(r, 20),
        bank: u16_at(r, 22),
        bag_index: u16_at(r, 24),
    })?;
    let preset_bags = records(find(&pdta, b"pbag"), "pbag", 4, bag)?;
    let pmod = records(find(&pdta, b"pmod"), "pmod", 10, |_| ())?;
    let preset_gens = records(find(&pdta, b"pgen"), "pgen", 4, generator)?;
    let instruments = records(find(&pdta, b"inst"), "inst", 22, |r| InstHeader {
        name: name_at(r, 0, 20),
        bag_index: u16_at(r, 20),
    })?;
    let inst_bags = records(find(&pdta, b"ibag"), "ibag", 4, bag)?;
    let imod = records(find(&pdta, b"imod"), "imod", 10, |_| ())?;
    let inst_gens = records(find(&pdta, b"igen"), "igen", 4, generator)?;
    let sample_headers = records(find(&pdta, b"shdr"), "shdr", 46, |r| SampleHeader {
        name: name_at(r, 0, 20),
        start: u32_at(r, 20),
        end: u32_at(r, 24),
        loop_start: u32_at(r, 28),
        loop_end: u32_at(r, 32),
        rate: u32_at(r, 36),
        original_key: r.get(40).copied().unwrap_or(60),
        correction: r.get(41).map_or(0, |&b| b as i8),
        link: u16_at(r, 42),
        kind: u16_at(r, 44),
    })?;

    Ok(Sf2File {
        name,
        samples_raw,
        presets: drop_terminal(presets),
        preset_bags,
        preset_gens,
        instruments: drop_terminal(instruments),
        inst_bags,
        inst_gens,
        sample_headers: drop_terminal(sample_headers),
        ignored_modulators: pmod.len().saturating_sub(1) + imod.len().saturating_sub(1),
    })
}
