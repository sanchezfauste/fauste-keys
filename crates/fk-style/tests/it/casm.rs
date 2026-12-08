use fk_model::section::{Section, Variation};
use fk_style::{StyleWarning, TableKind, parse_style};

use crate::support::{BAR, Ev, chunk, cseg, head, style, style_with_track_delta, table};

const MAX: usize = 1 << 20;

fn fill_aa() -> Section {
    Section::Fill {
        from: Variation::A,
        to: Variation::A,
    }
}

fn main_and_fill(chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut ev = head();
    ev.extend([
        (BAR, Some(Ev::Marker("Main A"))),
        (2 * BAR, Some(Ev::Marker("Fill In AA"))),
        (3 * BAR, None),
    ]);
    style(&ev, chunks)
}

fn casm(csegs: &[Vec<u8>]) -> ([u8; 4], Vec<u8>) {
    (*b"CASM", csegs.concat())
}

#[test]
fn casm_groups_sections_with_their_tables() {
    let c = casm(&[cseg(
        "Main A,Fill In AA",
        &[
            chunk(b"Ctab", &table(27, 8, b"Rhythm  ")),
            chunk(b"Ctab", &table(27, 9, b"Bass    ")),
        ],
    )]);
    let s = parse_style(&main_and_fill(&[c]), MAX).unwrap();
    assert_eq!(s.chord_tables.len(), 1);
    let g = &s.chord_tables[0];
    assert_eq!(g.sections, vec![Section::Main(Variation::A), fill_aa()]);
    assert_eq!(g.tables.len(), 2);
    assert_eq!(g.tables[0].kind, TableKind::Ctab);
    assert_eq!(g.tables[0].source_channel, 8);
    assert_eq!(&g.tables[0].name, b"Rhythm  ");
    assert_eq!(g.tables[1].source_channel, 9);
    assert_eq!(g.tables[0].body.len(), 27);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}

#[test]
fn ctb2_records_are_kept_whole() {
    let c = casm(&[cseg(
        "Main A",
        &[chunk(b"Ctb2", &table(47, 10, b"Chord1  "))],
    )]);
    let s = parse_style(&main_and_fill(&[c]), MAX).unwrap();
    let t = &s.chord_tables[0].tables[0];
    assert_eq!(t.kind, TableKind::Ctb2);
    assert_eq!(t.body.len(), 47);
    assert_eq!(t.source_channel, 10);
}

#[test]
fn cntt_attaches_to_the_preceding_table() {
    let c = casm(&[cseg(
        "Main A",
        &[
            chunk(b"Ctab", &table(27, 8, b"Rhythm  ")),
            chunk(b"Cntt", &[0x01, 0x02]),
        ],
    )]);
    let s = parse_style(&main_and_fill(&[c]), MAX).unwrap();
    assert_eq!(s.chord_tables[0].tables[0].cntt, Some([1, 2]));

    let orphan = casm(&[cseg("Main A", &[chunk(b"Cntt", &[0x01, 0x02])])]);
    let s = parse_style(&main_and_fill(&[orphan]), MAX).unwrap();
    assert!(s.warnings.contains(&StyleWarning::OrphanCntt));
}

#[test]
fn casm_found_after_off_by_one_track_length() {
    let c = chunk(
        b"CASM",
        &cseg("Main A", &[chunk(b"Ctab", &table(27, 8, b"Rhythm  "))]),
    );
    for (delta, gap, offset) in [(-1, 0, 1), (3, 0, -3), (0, 6, 6)] {
        let s = parse_style(&style_with_track_delta(delta, gap, &c), MAX).unwrap();
        assert_eq!(s.chord_tables.len(), 1, "delta {delta} gap {gap}");
        assert_eq!(s.chord_tables[0].tables[0].source_channel, 8);
        assert!(
            s.warnings
                .contains(&StyleWarning::ChunksResynced { offset }),
            "{:?}",
            s.warnings
        );
    }
}

#[test]
fn unknown_and_short_chunks_are_skipped() {
    let c = casm(&[cseg(
        "Main A",
        &[
            chunk(b"TrMt", &[1, 2, 3]),
            chunk(b"Ctab", &[8, b'x']),
            chunk(b"Ctab", &table(27, 9, b"Bass    ")),
        ],
    )]);
    let s = parse_style(&main_and_fill(&[c]), MAX).unwrap();
    assert!(s.warnings.contains(&StyleWarning::UnknownChunk(*b"TrMt")));
    assert!(s.warnings.contains(&StyleWarning::ShortChordTable));
    assert_eq!(s.chord_tables[0].tables.len(), 1);
    assert_eq!(s.chord_tables[0].tables[0].source_channel, 9);

    // A CASM whose declared length runs past the end: what is there is read.
    let mut b = main_and_fill(&[]);
    let body = cseg("Main A", &[chunk(b"Ctab", &table(27, 8, b"Rhythm  "))]);
    b.extend(b"CASM");
    b.extend(((body.len() + 100) as u32).to_be_bytes());
    b.extend(&body);
    let s = parse_style(&b, MAX).unwrap();
    assert_eq!(s.chord_tables.len(), 1);
}

#[test]
fn sdec_names_outside_the_track() {
    let c = casm(&[cseg(
        "Main A, Main D,Break AA\0",
        &[chunk(b"Ctab", &table(27, 8, b"Rhythm  "))],
    )]);
    let s = parse_style(&main_and_fill(&[c]), MAX).unwrap();
    assert_eq!(
        s.chord_tables[0].sections,
        vec![Section::Main(Variation::A), Section::Main(Variation::D)]
    );
    assert!(
        s.warnings
            .contains(&StyleWarning::ChordTableForMissingSection(Section::Main(
                Variation::D
            )))
    );
    assert!(
        s.warnings
            .contains(&StyleWarning::UnknownSectionName("Break AA".into()))
    );
}

#[test]
fn missing_casm_warns() {
    let s = parse_style(&main_and_fill(&[]), MAX).unwrap();
    assert!(s.chord_tables.is_empty());
    assert_eq!(s.warnings, vec![StyleWarning::NoChordTables]);
}

#[test]
fn otsc_fnrc_mdb_are_skipped_silently() {
    let c = casm(&[cseg(
        "Main A",
        &[chunk(b"Ctab", &table(27, 8, b"Rhythm  "))],
    )]);
    let s = parse_style(
        &main_and_fill(&[
            c,
            (*b"OTSc", vec![1, 2, 3]),
            (*b"FNRc", vec![4]),
            (*b"MDB ", vec![5, 6]),
            (*b"MHhd", vec![0; 8]),
            (*b"MHtr", vec![]),
        ]),
        MAX,
    )
    .unwrap();
    assert_eq!(s.chord_tables.len(), 1);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}

#[test]
fn huge_chunk_lengths_do_not_overflow() {
    let mut b = main_and_fill(&[]);
    b.extend(b"OTSc");
    b.extend(u32::MAX.to_be_bytes());
    b.extend([0u8; 16]);
    let s = parse_style(&b, MAX).unwrap();
    assert!(s.warnings.contains(&StyleWarning::NoChordTables));
}
