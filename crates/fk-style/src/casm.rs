//! The `CASM` chunk: chord tables per section group (spec §3.5, §5.1).
//! The records are kept whole and decoded into [`ChannelRules`]; the byte
//! layout follows the style-format guide (§4.6.3).

use fk_model::chord::{Chord, ChordType};
use fk_model::note::PitchClass;
use fk_model::section::{Section, SectionSet};
use fk_model::transpose::{ChannelRules, NoteRules, Ntr, Ntt, Rtr};

use crate::error::{StyleWarning, quoted};

/// The chord tables that apply to a group of sections.
#[derive(Clone, Debug, PartialEq)]
pub struct ChordTableGroup {
    pub sections: Vec<Section>,
    pub tables: Vec<RawChordTable>,
}

/// One part's chord-table record.
#[derive(Clone, Debug, PartialEq)]
pub struct RawChordTable {
    pub kind: TableKind,
    /// Byte 0: the source channel (0–15).
    pub source_channel: u8,
    /// Bytes 1–8: the part's name.
    pub name: [u8; 8],
    /// The whole record.
    pub body: Vec<u8>,
    pub cntt: Option<[u8; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    /// Generation 1.
    Ctab,
    /// Generation 2: three key ranges.
    Ctb2,
}

/// Top-level chunks that may follow a style's track.
const KNOWN: [&[u8; 4]; 6] = [b"CASM", b"OTSc", b"FNRc", b"MDB ", b"MHhd", b"MHtr"];

/// How far around the track's declared end the `CASM` chunk is looked for
/// when the declared length is wrong (bytes before, bytes after).
const RESYNC_WINDOW: (usize, usize) = (8, 16);

/// A chunk header: tag and the body, cut to the bytes present.
pub(crate) fn chunk_at(bytes: &[u8], pos: usize) -> Option<([u8; 4], &[u8], usize)> {
    let start = pos.checked_add(8)?;
    let tag: [u8; 4] = bytes.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
    let len: [u8; 4] = bytes.get(pos.checked_add(4)?..start)?.try_into().ok()?;
    let len = usize::try_from(u32::from_be_bytes(len)).unwrap_or(usize::MAX);
    let end = start.saturating_add(len).min(bytes.len());
    Some((tag, bytes.get(start..end)?, start.saturating_add(len)))
}

/// Where the first track ends according to its declared length.
pub(crate) fn track_end(bytes: &[u8]) -> Option<usize> {
    let (tag, _, after_header) = chunk_at(bytes, 0)?;
    if &tag != b"MThd" {
        return None;
    }
    let (tag, _, end) = chunk_at(bytes, after_header)?;
    (&tag == b"MTrk").then_some(end)
}

pub(crate) fn find(bytes: &[u8], from: usize, to: usize, needle: &[u8]) -> Option<usize> {
    let window = bytes.get(from..to.min(bytes.len()))?;
    window
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|i| from + i)
}

/// Reads the chord tables of a style file.
pub(crate) fn read_chord_tables(
    bytes: &[u8],
    available: SectionSet,
    warnings: &mut Vec<StyleWarning>,
    extra: &mut Vec<([u8; 4], Vec<u8>)>,
) -> Vec<ChordTableGroup> {
    let mut groups = Vec::new();
    let mut found_casm = false;
    let mut resynced = false;
    let mut pos = track_end(bytes).unwrap_or(bytes.len());
    while let Some((tag, body, next)) = chunk_at(bytes, pos) {
        if KNOWN.contains(&&tag) {
            if &tag == b"CASM" {
                found_casm = true;
                read_casm(body, available, &mut groups, warnings);
            } else {
                extra.push((tag, body.to_vec()));
            }
            pos = next;
            continue;
        }
        if !resynced {
            resynced = true;
            let from = pos.saturating_sub(RESYNC_WINDOW.0);
            if let Some(k) = find(
                bytes,
                from,
                pos.saturating_add(RESYNC_WINDOW.1 + 4),
                b"CASM",
            ) {
                let offset =
                    i64::try_from(k).unwrap_or(i64::MAX) - i64::try_from(pos).unwrap_or(i64::MAX);
                warnings.push(StyleWarning::ChunksResynced { offset });
                pos = k;
                continue;
            }
        }
        if tag.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
            warnings.push(StyleWarning::UnknownChunk(tag));
            extra.push((tag, body.to_vec()));
            pos = next;
            continue;
        }
        break;
    }
    if !found_casm {
        warnings.push(StyleWarning::NoChordTables);
    }
    groups
}

/// The sub-chunks of a chunk body, in order.
fn sub_chunks(body: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut pos = 0;
    std::iter::from_fn(move || {
        let (tag, sub, next) = chunk_at(body, pos)?;
        pos = next;
        Some((tag, sub))
    })
}

fn read_casm(
    body: &[u8],
    available: SectionSet,
    groups: &mut Vec<ChordTableGroup>,
    warnings: &mut Vec<StyleWarning>,
) {
    for (tag, sub) in sub_chunks(body) {
        if &tag == b"CSEG" {
            read_cseg(sub, available, groups, warnings);
        } else {
            warnings.push(StyleWarning::UnknownChunk(tag));
        }
    }
}

fn read_cseg(
    body: &[u8],
    available: SectionSet,
    groups: &mut Vec<ChordTableGroup>,
    warnings: &mut Vec<StyleWarning>,
) {
    let mut group: Option<ChordTableGroup> = None;
    for (tag, sub) in sub_chunks(body) {
        match &tag {
            b"Sdec" => {
                groups.extend(group.take());
                group = Some(ChordTableGroup {
                    sections: sections_of(sub, available, warnings),
                    tables: Vec::new(),
                });
            }
            b"Ctab" | b"Ctb2" => {
                let kind = if &tag == b"Ctab" {
                    TableKind::Ctab
                } else {
                    TableKind::Ctb2
                };
                let Some(table) = raw_table(kind, sub) else {
                    warnings.push(StyleWarning::ShortChordTable);
                    continue;
                };
                group
                    .get_or_insert_with(|| ChordTableGroup {
                        sections: Vec::new(),
                        tables: Vec::new(),
                    })
                    .tables
                    .push(table);
            }
            b"Cntt" => {
                // Cntt records follow the group's last table, one per
                // source channel (format guide §4.6.3.8): each belongs to
                // the table of its channel.
                let found = match (group.as_mut(), sub.get(..2)) {
                    (Some(g), Some([a, b])) => g
                        .tables
                        .iter_mut()
                        .rev()
                        .find(|t| t.source_channel == *a & 0x0F)
                        .map(|t| t.cntt = Some([*a, *b]))
                        .is_some(),
                    _ => false,
                };
                if !found {
                    warnings.push(StyleWarning::OrphanCntt);
                }
            }
            _ => warnings.push(StyleWarning::UnknownChunk(tag)),
        }
    }
    groups.extend(group);
}

fn raw_table(kind: TableKind, body: &[u8]) -> Option<RawChordTable> {
    let channel = *body.first()?;
    let name: [u8; 8] = body.get(1..9)?.try_into().ok()?;
    Some(RawChordTable {
        kind,
        source_channel: channel & 0x0F,
        name,
        body: body.to_vec(),
        cntt: None,
    })
}

/// The sections an `Sdec` names, comma-separated.
fn sections_of(
    body: &[u8],
    available: SectionSet,
    warnings: &mut Vec<StyleWarning>,
) -> Vec<Section> {
    let mut out = Vec::new();
    for name in body.split(|b| *b == b',') {
        let name = name.trim_ascii_start();
        let end = name
            .iter()
            .rposition(|b| *b != 0 && !b.is_ascii_whitespace())
            .map_or(0, |i| i + 1);
        let name = name.get(..end).unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        match Section::from_marker(name) {
            Some(s) => {
                if !available.contains(s) {
                    warnings.push(StyleWarning::ChordTableForMissingSection(s));
                }
                out.push(s);
            }
            None => warnings.push(StyleWarning::UnknownSectionName(quoted(name))),
        }
    }
    out
}

/// Bytes a generation-1 record needs: the shared part and NTR … RTR.
const CTAB_LEN: usize = 26;
/// Bytes a generation-2 record needs: the shared part, the middle range
/// and three sub-structures.
const CTB2_LEN: usize = 40;

/// Records a warning once per style.
fn warn(warnings: &mut Vec<StyleWarning>, w: StyleWarning) {
    if !warnings.contains(&w) {
        warnings.push(w);
    }
}

fn odd(warnings: &mut Vec<StyleWarning>, field: &'static str, value: u8) {
    warn(warnings, StyleWarning::ChordTableValue { field, value });
}

fn ntr(b: u8, generation2: bool, warnings: &mut Vec<StyleWarning>) -> Ntr {
    match b {
        0 => Ntr::RootTransposition,
        1 => Ntr::RootFixed,
        2 if generation2 => Ntr::Guitar,
        _ => {
            odd(warnings, "NTR", b);
            Ntr::RootTransposition
        }
    }
}

/// The NTT a value outside the format's range falls back to.
fn fallback_ntt(part: u8) -> Ntt {
    if part < 2 { Ntt::Bypass } else { Ntt::Melody }
}

/// A generation-1 NTT byte: 0 bypass, 1 melody, 2 chord, 3 bass (melody
/// with the bass note), 4 melodic minor, 5 harmonic minor.
fn ctab_ntt(b: u8, part: u8, warnings: &mut Vec<StyleWarning>) -> (Ntt, bool) {
    match b {
        0 => (Ntt::Bypass, false),
        1 => (Ntt::Melody, false),
        2 => (Ntt::Chord, false),
        3 => (Ntt::Melody, true),
        4 => (Ntt::MelodicMinor, false),
        5 => (Ntt::HarmonicMinor, false),
        _ => {
            odd(warnings, "NTT", b);
            (fallback_ntt(part), false)
        }
    }
}

/// A generation-2 (and `Cntt`) NTT byte: bit 7 is "bass on"; the rest
/// counts bypass, melody, chord, melodic minor, its 5th variation,
/// harmonic minor, its 5th variation, natural minor, its 5th variation,
/// dorian, its 5th variation; under the guitar rule all-purpose, stroke,
/// arpeggio.
fn ctb2_ntt(b: u8, rule: Ntr, part: u8, warnings: &mut Vec<StyleWarning>) -> (Ntt, bool) {
    let bass = b & 0x80 != 0;
    let ntt = match (rule, b & 0x7F) {
        (Ntr::Guitar, 0) => Ntt::GuitarAllPurpose,
        (Ntr::Guitar, 1) => Ntt::GuitarStroke,
        (Ntr::Guitar, 2) => Ntt::GuitarArpeggio,
        (Ntr::Guitar, _) => {
            odd(warnings, "NTT", b);
            Ntt::GuitarAllPurpose
        }
        (_, 0) => Ntt::Bypass,
        (_, 1) => Ntt::Melody,
        (_, 2) => Ntt::Chord,
        (_, 3) => Ntt::MelodicMinor,
        (_, 4) => Ntt::MelodicMinor5,
        (_, 5) => Ntt::HarmonicMinor,
        (_, 6) => Ntt::HarmonicMinor5,
        (_, 7) => Ntt::NaturalMinor,
        (_, 8) => Ntt::NaturalMinor5,
        (_, 9) => Ntt::Dorian,
        (_, 10) => Ntt::Dorian5,
        _ => {
            odd(warnings, "NTT", b);
            fallback_ntt(part)
        }
    };
    (ntt, bass)
}

fn rtr(b: u8, warnings: &mut Vec<StyleWarning>) -> Rtr {
    match b {
        0 => Rtr::Stop,
        1 => Rtr::PitchShift,
        2 => Rtr::PitchShiftToRoot,
        3 => Rtr::Retrigger,
        4 => Rtr::RetriggerToRoot,
        5 => Rtr::NoteGenerator,
        _ => {
            odd(warnings, "RTR", b);
            Rtr::PitchShift
        }
    }
}

fn pitch_class(b: u8, field: &'static str, warnings: &mut Vec<StyleWarning>) -> PitchClass {
    if b > 11 {
        odd(warnings, field, b);
    }
    PitchClass::new(b)
}

fn limit(b: u8, field: &'static str, warnings: &mut Vec<StyleWarning>) -> u8 {
    if b > 127 {
        odd(warnings, field, b);
    }
    b & 0x7F
}

/// The bytes `at..at + N` of `body`.
fn bytes<const N: usize>(body: &[u8], at: usize) -> Option<[u8; N]> {
    body.get(at..at.checked_add(N)?)?.try_into().ok()
}

/// A sub-structure: NTR, NTT, high key, low limit, high limit, RTR. The
/// generation-1 NTT encoding differs; `cntt` overrides it.
fn note_rules(
    b: [u8; 6],
    generation2: bool,
    cntt: Option<u8>,
    part: u8,
    warnings: &mut Vec<StyleWarning>,
) -> NoteRules {
    let [r, t, hk, lo, hi, rt] = b;
    let rule = ntr(r, generation2, warnings);
    let (ntt, bass_on) = match (generation2, cntt) {
        (true, _) => ctb2_ntt(t, rule, part, warnings),
        (false, Some(c)) => ctb2_ntt(c, rule, part, warnings),
        (false, None) => ctab_ntt(t, part, warnings),
    };
    NoteRules {
        ntr: rule,
        ntt,
        bass_on,
        high_key: pitch_class(hk, "high key", warnings),
        low: limit(lo, "low limit", warnings),
        high: limit(hi, "high limit", warnings),
        rtr: rtr(rt, warnings),
    }
}

/// The generation-2 NTT byte of `ntt` (bass in bit 7).
fn ctb2_ntt_byte(ntt: Ntt, bass: bool) -> u8 {
    let v = match ntt {
        Ntt::Bypass | Ntt::GuitarAllPurpose => 0,
        Ntt::Melody | Ntt::GuitarStroke => 1,
        Ntt::Chord | Ntt::GuitarArpeggio => 2,
        Ntt::MelodicMinor => 3,
        Ntt::MelodicMinor5 => 4,
        Ntt::HarmonicMinor => 5,
        Ntt::HarmonicMinor5 => 6,
        Ntt::NaturalMinor => 7,
        Ntt::NaturalMinor5 => 8,
        Ntt::Dorian => 9,
        Ntt::Dorian5 => 10,
    };
    v | if bass { 0x80 } else { 0 }
}

impl RawChordTable {
    /// A generation-2 record for source channel `channel` holding `rules`
    /// (the editor's tables, R62–R63).
    pub fn encode(channel: u8, name: [u8; 8], rules: &ChannelRules) -> RawChordTable {
        let mut body = Vec::with_capacity(CTB2_LEN);
        body.push(channel & 0x0F);
        body.extend_from_slice(&name);
        let [n1, n2] = (rules.note_mute & 0x0FFF).to_be_bytes();
        let c = rules.chord_mute.to_be_bytes();
        let kind = ChordType::ALL
            .iter()
            .position(|k| *k == rules.source_chord.kind)
            .unwrap_or(2) as u8;
        body.extend([8 + (rules.part & 7), 0, n1, n2]);
        body.extend(c.get(3..).unwrap_or(&[0; 5]));
        body.extend([rules.source_chord.root.get(), kind]);
        body.extend([rules.middle.0 & 0x7F, rules.middle.1 & 0x7F]);
        for r in &rules.rules {
            let ntr = match r.ntr {
                Ntr::RootTransposition => 0,
                Ntr::RootFixed => 1,
                Ntr::Guitar => 2,
            };
            let rtr = match r.rtr {
                Rtr::Stop => 0,
                Rtr::PitchShift => 1,
                Rtr::PitchShiftToRoot => 2,
                Rtr::Retrigger => 3,
                Rtr::RetriggerToRoot => 4,
                Rtr::NoteGenerator => 5,
            };
            body.extend([
                ntr,
                ctb2_ntt_byte(r.ntt, r.bass_on),
                r.high_key.get(),
                r.low & 0x7F,
                r.high & 0x7F,
                rtr,
            ]);
        }
        RawChordTable {
            kind: TableKind::Ctb2,
            source_channel: channel & 0x0F,
            name,
            body,
            cntt: None,
        }
    }

    /// The record's rules; `None` when it is too short or sends its channel
    /// outside the parts. Values the format does not define fall back with
    /// a warning.
    pub fn decode(&self, warnings: &mut Vec<StyleWarning>) -> Option<ChannelRules> {
        let generation2 = self.kind == TableKind::Ctb2;
        let body = &self.body;
        if body.len() < if generation2 { CTB2_LEN } else { CTAB_LEN } {
            warn(warnings, StyleWarning::ShortChordTable);
            return None;
        }
        let [dest, _editable, n1, n2, c1, c2, c3, c4, c5, root, kind] = bytes::<11>(body, 9)?;
        if !(8..=15).contains(&dest) {
            warn(warnings, StyleWarning::ChordTableDestination(dest));
            return None;
        }
        let part = dest - 8;
        let kind = match ChordType::ALL.get(usize::from(kind)) {
            Some(k) => *k,
            None => {
                odd(warnings, "source chord type", kind);
                ChordType::Maj7
            }
        };
        let source_chord = Chord {
            root: pitch_class(root, "source root", warnings),
            kind,
            bass: None,
        };
        let (middle, rules) = if generation2 {
            let [lo, hi] = bytes::<2>(body, 20)?;
            let sets = [0usize, 6, 12].map(|off| {
                bytes::<6>(body, 22 + off).map(|b| note_rules(b, true, None, part, warnings))
            });
            let [Some(a), Some(b), Some(c)] = sets else {
                return None;
            };
            ((lo & 0x7F, hi & 0x7F), [a, b, c])
        } else {
            let cntt = self.cntt.map(|[_, ntt]| ntt);
            let one = note_rules(bytes::<6>(body, 20)?, false, cntt, part, warnings);
            ((0, 127), [one; 3])
        };
        Some(ChannelRules {
            part,
            source_chord,
            note_mute: u16::from_be_bytes([n1, n2]) & 0x0FFF,
            chord_mute: u64::from_be_bytes([0, 0, 0, c1, c2, c3, c4, c5]),
            middle,
            rules,
        })
    }
}

/// The default rules for a style without chord tables: channels 9–16 are
/// the parts (format guide §5.2.1).
pub fn default_channels() -> [Option<ChannelRules>; 16] {
    std::array::from_fn(|c| {
        u8::try_from(c)
            .ok()
            .and_then(|c| c.checked_sub(8))
            .map(ChannelRules::default_for_part)
    })
}

/// Each section's routing: the first table per source channel among the
/// groups that name it; a section no group names (or a style without
/// tables) gets the defaults.
pub(crate) fn route(
    sections: &mut [crate::SectionData],
    groups: &[ChordTableGroup],
    warnings: &mut Vec<StyleWarning>,
) {
    let decoded: Vec<Vec<Option<ChannelRules>>> = groups
        .iter()
        .map(|g| g.tables.iter().map(|t| t.decode(warnings)).collect())
        .collect();
    for s in sections {
        let mut channels = [None; 16];
        let mut named = false;
        for (g, rules) in groups.iter().zip(&decoded) {
            if !g.sections.contains(&s.section) {
                continue;
            }
            named = true;
            for (t, r) in g.tables.iter().zip(rules) {
                if let Some(slot) = channels.get_mut(usize::from(t.source_channel))
                    && slot.is_none()
                {
                    *slot = *r;
                }
            }
        }
        s.channels = if named { channels } else { default_channels() };
    }
}
