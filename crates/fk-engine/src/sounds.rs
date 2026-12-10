//! The loaded sound sources, as the sound map sees them (spec §4.3), and
//! the resolution of a part's request into an instrument with its
//! adjustments.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use fk_model::control::SoundChoice;
use fk_model::soundmap::{Fallback, SoundCatalog, SoundMap, SoundRef, SoundRequest};
use fk_synth::{Instrument, Preset, SoundBank};

use crate::command::SoundAdjust;

/// One loaded file.
#[derive(Debug)]
pub struct Source {
    pub path: PathBuf,
    /// The file name, which the sound map names sources by.
    pub name: String,
    pub bank: SoundBank,
    /// Bytes of sample data.
    pub memory: u64,
}

/// The loaded files, in priority order.
#[derive(Debug, Default)]
pub struct Sources {
    list: Vec<Source>,
}

impl Sources {
    /// Adds a file, or replaces it when its path is already loaded;
    /// returns its index.
    pub fn add(&mut self, path: PathBuf, bank: SoundBank) -> usize {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut seen = HashSet::new();
        let memory = bank
            .presets
            .iter()
            .flat_map(|p| p.instrument.samples.iter())
            .filter(|s| seen.insert(Arc::as_ptr(s)))
            .map(|s| s.bytes() as u64)
            .sum();
        let source = Source {
            path,
            name,
            bank,
            memory,
        };
        match self.list.iter().position(|s| s.path == source.path) {
            Some(i) => {
                if let Some(slot) = self.list.get_mut(i) {
                    *slot = source;
                }
                i
            }
            None => {
                self.list.push(source);
                self.list.len() - 1
            }
        }
    }

    pub fn remove(&mut self, index: usize) -> Option<Source> {
        (index < self.list.len()).then(|| self.list.remove(index))
    }

    pub fn list(&self) -> &[Source] {
        &self.list
    }

    /// Sample bytes of every source.
    pub fn memory(&self) -> u64 {
        self.list.iter().map(|s| s.memory).sum()
    }

    pub fn preset(&self, r: SoundRef) -> Option<&Preset> {
        self.list.get(r.source)?.bank.presets.get(r.preset)
    }

    pub fn instrument(&self, r: SoundRef) -> Option<Arc<Instrument>> {
        self.preset(r).map(|p| Arc::clone(&p.instrument))
    }

    /// The preset a keyboard part's choice names.
    pub fn find_choice(&self, c: &SoundChoice) -> Option<SoundRef> {
        self.find(Some(&c.source), c.bank, c.program)
    }

    /// The choice that names `r`: its source's file name, bank and program.
    pub fn choice(&self, r: SoundRef) -> Option<fk_model::control::SoundChoice> {
        let s = self.list.get(r.source)?;
        let p = s.bank.presets.get(r.preset)?;
        Some(fk_model::control::SoundChoice {
            source: s.name.clone(),
            bank: p.bank,
            program: p.program,
        })
    }

    /// The source name and preset name of `r`, for the snapshot.
    pub fn describe(&self, r: SoundRef) -> Option<(String, String)> {
        let s = self.list.get(r.source)?;
        let p = s.bank.presets.get(r.preset)?;
        Some((s.name.clone(), p.name.clone()))
    }
}

impl SoundCatalog for Sources {
    fn find(&self, source: Option<&str>, bank: u16, program: u8) -> Option<SoundRef> {
        self.list
            .iter()
            .enumerate()
            .filter(|(_, s)| source.is_none_or(|n| s.name.eq_ignore_ascii_case(n)))
            .find_map(|(i, s)| {
                s.bank
                    .presets
                    .iter()
                    .position(|p| p.bank == bank && p.program == program)
                    .map(|preset| SoundRef { source: i, preset })
            })
    }

    fn first(&self) -> Option<SoundRef> {
        self.list
            .iter()
            .position(|s| !s.bank.presets.is_empty())
            .map(|source| SoundRef { source, preset: 0 })
    }
}

/// A request resolved: the instrument to play and how.
#[derive(Clone, Debug)]
pub struct Resolution {
    pub sound: Option<SoundRef>,
    pub instrument: Option<Arc<Instrument>>,
    pub adjust: SoundAdjust,
    pub level: Fallback,
}

pub fn resolve_sound(
    map: &SoundMap,
    req: &SoundRequest,
    drum_msbs: &[u8],
    sources: &Sources,
) -> Resolution {
    let r = map.resolve(req, drum_msbs, sources);
    Resolution {
        sound: r.sound,
        instrument: r.sound.and_then(|s| sources.instrument(s)),
        adjust: SoundAdjust::from_resolved(r.transpose, r.volume_offset_db, &r.velocity_zones)
            .with_key_range(r.key_range),
        level: r.level,
    }
}
