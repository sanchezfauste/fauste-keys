//! The `CASM` chunk: chord tables per section group (spec §3.5, §5.1).
//! Records are kept raw here; their fields are decoded in Plan 2b.

use fk_model::section::{Section, SectionSet};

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
fn chunk_at(bytes: &[u8], pos: usize) -> Option<([u8; 4], &[u8], usize)> {
    let start = pos.checked_add(8)?;
    let tag: [u8; 4] = bytes.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
    let len: [u8; 4] = bytes.get(pos.checked_add(4)?..start)?.try_into().ok()?;
    let len = usize::try_from(u32::from_be_bytes(len)).unwrap_or(usize::MAX);
    let end = start.saturating_add(len).min(bytes.len());
    Some((tag, bytes.get(start..end)?, start.saturating_add(len)))
}

/// Where the first track ends according to its declared length.
fn track_end(bytes: &[u8]) -> Option<usize> {
    let (tag, _, after_header) = chunk_at(bytes, 0)?;
    if &tag != b"MThd" {
        return None;
    }
    let (tag, _, end) = chunk_at(bytes, after_header)?;
    (&tag == b"MTrk").then_some(end)
}

fn find(bytes: &[u8], from: usize, to: usize, needle: &[u8]) -> Option<usize> {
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
                let last = group.as_mut().and_then(|g| g.tables.last_mut());
                match (last, sub.get(..2)) {
                    (Some(t), Some([a, b])) => t.cntt = Some([*a, *b]),
                    _ => warnings.push(StyleWarning::OrphanCntt),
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
