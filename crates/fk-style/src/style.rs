//! The track of a style split into sections (spec §4.5, §5.1).

use fk_midi::{Division, EventKind, MetaEvent, MidiMessage, parse_smf};
use fk_model::section::{Section, SectionSet};

use fk_model::transpose::ChannelRules;

use crate::casm::{ChordTableGroup, default_channels, read_chord_tables, route};
use crate::error::{StyleError, StyleWarning, quoted};

/// Which generation of the format a style declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    Sff1,
    Sff2,
    /// Neither marker: read as generation 1.
    Unmarked,
}

/// An event of a section or of the setup bar, at a tick relative to the
/// section's start.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleEvent {
    pub tick: u32,
    pub kind: StyleEventKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StyleEventKind {
    Channel(MidiMessage),
    /// The bytes after `F0`, as stored.
    SysEx(Vec<u8>),
}

/// One section's pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionData {
    pub section: Section,
    pub length_ticks: u32,
    /// Tick-sorted.
    pub events: Vec<StyleEvent>,
    /// Per source channel: the chord table its events follow; `None` is
    /// not played.
    pub channels: [Option<ChannelRules>; 16],
}

/// A parsed style. Immutable once built.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub generation: Generation,
    pub ticks_per_quarter: u16,
    /// BPM × 100; 12000 when the track has no tempo event.
    pub tempo: u32,
    /// (numerator, denominator); (4, 4) when the track has none.
    pub time_signature: (u8, u8),
    /// The setup events (before the first section): bank and program
    /// changes, controllers, SysEx (R33).
    pub setup: Vec<StyleEvent>,
    pub sections: Vec<SectionData>,
    pub available: SectionSet,
    pub chord_tables: Vec<ChordTableGroup>,
    /// The keyboard presets of the `OTSc` chunk, at most four.
    pub presets: Vec<crate::presets::StylePreset>,
    /// Every chunk after the track but the chord tables, as stored and in
    /// order: the writer keeps them (R65).
    pub extra_chunks: Vec<([u8; 4], Vec<u8>)>,
    pub warnings: Vec<StyleWarning>,
}

impl Style {
    pub fn section(&self, s: Section) -> Option<&SectionData> {
        self.sections.iter().find(|d| d.section == s)
    }
}

/// Where the events being read go.
#[derive(Clone, Copy)]
enum Target {
    Setup,
    Section(usize),
    Dropped,
}

const DEFAULT_TEMPO: u32 = 12_000;

/// Parses a style file of at most `max_bytes` bytes.
pub fn parse_style(bytes: &[u8], max_bytes: usize) -> Result<Style, StyleError> {
    let smf = parse_smf(bytes, max_bytes)?;
    let Division::TicksPerQuarter(tpq) = smf.division else {
        return Err(StyleError::SmpteDivision);
    };
    let mut warnings: Vec<StyleWarning> = smf.warnings.into_iter().map(StyleWarning::Smf).collect();
    let mut generation = Generation::Unmarked;
    let mut tempo = None;
    let mut time_signature = None;
    let mut setup = Vec::new();
    let mut sections: Vec<SectionData> = Vec::new();
    let mut available = SectionSet::default();
    let mut target = Target::Setup;
    let mut start = 0u64;
    let mut last_tick = 0u64;

    let events = smf
        .tracks
        .into_iter()
        .next()
        .map(|t| t.events)
        .unwrap_or_default();
    for ev in events {
        last_tick = ev.tick;
        let rel = u32::try_from(ev.tick.saturating_sub(start)).unwrap_or(u32::MAX);
        match ev.kind {
            EventKind::Meta(MetaEvent::Marker(name)) => {
                close(&mut sections, target, ev.tick.saturating_sub(start));
                start = ev.tick;
                target = match name.as_slice() {
                    b"SFF1" => {
                        generation = Generation::Sff1;
                        Target::Setup
                    }
                    b"SFF2" => {
                        generation = Generation::Sff2;
                        Target::Setup
                    }
                    b"SInt" => Target::Setup,
                    other => match Section::from_marker(other) {
                        Some(s) if available.contains(s) => {
                            warnings.push(StyleWarning::RepeatedSection(s));
                            Target::Dropped
                        }
                        Some(s) => {
                            available.insert(s);
                            sections.push(SectionData {
                                section: s,
                                length_ticks: 0,
                                events: Vec::new(),
                                channels: default_channels(),
                            });
                            Target::Section(sections.len() - 1)
                        }
                        None => {
                            warnings.push(StyleWarning::UnknownSection(quoted(other)));
                            Target::Dropped
                        }
                    },
                };
            }
            EventKind::Meta(MetaEvent::Tempo(us)) => {
                if tempo.is_none() && us > 0 {
                    let bpm100 = (6_000_000_000u64 + u64::from(us) / 2) / u64::from(us);
                    tempo = Some(u32::try_from(bpm100).unwrap_or(u32::MAX));
                }
            }
            EventKind::Meta(MetaEvent::TimeSignature {
                num, denom_pow2, ..
            }) => {
                if time_signature.is_none() && num > 0 && denom_pow2 < 8 {
                    time_signature = Some((num, 1u8 << denom_pow2));
                }
            }
            EventKind::Meta(_) => {}
            EventKind::Channel(m) => push(
                &mut setup,
                &mut sections,
                target,
                rel,
                StyleEventKind::Channel(m),
            ),
            EventKind::SysEx(b) => push(
                &mut setup,
                &mut sections,
                target,
                rel,
                StyleEventKind::SysEx(b),
            ),
        }
    }
    close(&mut sections, target, last_tick.saturating_sub(start));
    if sections.is_empty() {
        return Err(StyleError::NoSections);
    }
    let time_signature = time_signature.unwrap_or((4, 4));
    let bar = u32::from(tpq) * 4 * u32::from(time_signature.0) / u32::from(time_signature.1);
    for s in &sections {
        if bar == 0 || s.length_ticks % bar != 0 {
            warnings.push(StyleWarning::NotWholeBars(s.section));
        }
    }
    let mut extra_chunks = Vec::new();
    let chord_tables = read_chord_tables(bytes, available, &mut warnings, &mut extra_chunks);
    // Presets found by searching past a damaged chunk are kept too.
    if !extra_chunks.iter().any(|c| &c.0 == b"OTSc")
        && let Some(body) = crate::presets::body(bytes)
    {
        extra_chunks.push((*b"OTSc", body.to_vec()));
    }
    route(&mut sections, &chord_tables, &mut warnings);
    Ok(Style {
        generation,
        ticks_per_quarter: tpq,
        tempo: tempo.unwrap_or(DEFAULT_TEMPO),
        time_signature,
        setup,
        sections,
        available,
        chord_tables,
        presets: crate::presets::parse_presets(bytes),
        extra_chunks,
        warnings,
    })
}

fn close(sections: &mut [SectionData], target: Target, length: u64) {
    if let Target::Section(i) = target
        && let Some(s) = sections.get_mut(i)
    {
        s.length_ticks = u32::try_from(length).unwrap_or(u32::MAX);
    }
}

fn push(
    setup: &mut Vec<StyleEvent>,
    sections: &mut [SectionData],
    target: Target,
    tick: u32,
    kind: StyleEventKind,
) {
    let ev = StyleEvent { tick, kind };
    match target {
        Target::Setup => setup.push(ev),
        Target::Section(i) => {
            if let Some(s) = sections.get_mut(i) {
                s.events.push(ev);
            }
        }
        Target::Dropped => {}
    }
}
