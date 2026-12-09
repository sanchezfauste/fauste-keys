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
fn cntt_attaches_to_its_channels_table() {
    let c = casm(&[cseg(
        "Main A",
        &[
            chunk(b"Ctab", &table(27, 8, b"Rhythm  ")),
            chunk(b"Cntt", &[0x08, 0x02]),
        ],
    )]);
    let s = parse_style(&main_and_fill(&[c]), MAX).unwrap();
    assert_eq!(s.chord_tables[0].tables[0].cntt, Some([8, 2]));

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

use fk_model::chord::{Chord, ChordType};
use fk_model::note::PitchClass;
use fk_model::transpose::{ChannelRules, Ntr, Ntt, Rtr};

fn rules_of(chunks: &[Vec<u8>]) -> (Option<ChannelRules>, Vec<StyleWarning>) {
    let c = casm(&[cseg("Main A", chunks)]);
    let Ok(s) = parse_style(&main_and_fill(&[c]), MAX) else {
        return (None, Vec::new());
    };
    let channel = chunks
        .first()
        .and_then(|c| c.get(8))
        .map_or(0, |c| usize::from(*c & 0x0F));
    let rules = s
        .sections
        .iter()
        .find(|d| d.section == Section::Main(Variation::A))
        .and_then(|d| d.channels[channel]);
    (rules, s.warnings)
}

#[test]
fn ctab_fields_decode() {
    let mut t = table(27, 3, b"Chord   ");
    t[9] = 12;
    (t[11], t[12]) = (0x0F, 0xFE);
    t[16] = 0xFE; // no Minor (type 8)
    (t[18], t[19]) = (2, 0x0A);
    (t[20], t[21], t[22], t[23], t[24], t[25]) = (1, 2, 7, 40, 80, 3);
    let (r, w) = rules_of(&[chunk(b"Ctab", &t)]);
    let r = r.expect("decoded");
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(r.part, 4);
    assert_eq!(r.note_mute, 0x0FFE);
    assert_eq!(r.chord_mute & (1 << 8), 0);
    assert_ne!(r.chord_mute & (1 << 9), 0);
    assert_eq!(
        r.source_chord,
        Chord {
            root: PitchClass::new(2),
            kind: ChordType::Minor7,
            bass: None
        }
    );
    assert_eq!(r.middle, (0, 127));
    let n = r.rules[1];
    assert_eq!(
        (n.ntr, n.ntt, n.bass_on),
        (Ntr::RootFixed, Ntt::Chord, false)
    );
    assert_eq!(n.high_key, PitchClass::new(7));
    assert_eq!((n.low, n.high, n.rtr), (40, 80, Rtr::Retrigger));
    assert_eq!(r.rules[0], n);
    assert_eq!(r.rules[2], n);
}

#[test]
fn ctb2_ranges_decode() {
    let mut t = table(47, 10, b"Guitar  ");
    (t[20], t[21]) = (50, 70);
    t[22..28].copy_from_slice(&[0, 0x81, 6, 0, 127, 2]);
    t[28..34].copy_from_slice(&[1, 0x0A, 6, 0, 127, 1]);
    t[34..40].copy_from_slice(&[2, 0x01, 6, 0, 127, 0]);
    let (r, w) = rules_of(&[chunk(b"Ctb2", &t)]);
    let r = r.expect("decoded");
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(r.middle, (50, 70));
    let [lo, mid, hi] = r.rules;
    assert_eq!(
        (lo.ntr, lo.ntt, lo.bass_on, lo.rtr),
        (
            Ntr::RootTransposition,
            Ntt::Melody,
            true,
            Rtr::PitchShiftToRoot
        )
    );
    assert_eq!((mid.ntr, mid.ntt), (Ntr::RootFixed, Ntt::Dorian5));
    assert_eq!(
        (hi.ntr, hi.ntt, hi.rtr),
        (Ntr::Guitar, Ntt::GuitarStroke, Rtr::Stop)
    );
}

#[test]
fn cntt_overrides_the_ctab_ntt() {
    let t = table(27, 11, b"Pad     ");
    let (r, _) = rules_of(&[chunk(b"Ctab", &t), chunk(b"Cntt", &[11, 0x85])]);
    let n = r.unwrap().rules[1];
    assert_eq!((n.ntt, n.bass_on), (Ntt::HarmonicMinor, true));
}

#[test]
fn ctab_ntt_bass_is_melody_with_bass_on() {
    let mut t = table(27, 10, b"Bass    ");
    t[21] = 3;
    let (r, _) = rules_of(&[chunk(b"Ctab", &t)]);
    let n = r.unwrap().rules[1];
    assert_eq!((n.ntt, n.bass_on), (Ntt::Melody, true));
}

#[test]
fn odd_values_fall_back_with_warnings() {
    let mut t = table(27, 12, b"Odd     ");
    (t[20], t[25]) = (28, 110);
    let (r, w) = rules_of(&[chunk(b"Ctab", &t)]);
    let n = r.unwrap().rules[1];
    assert_eq!((n.ntr, n.rtr), (Ntr::RootTransposition, Rtr::PitchShift));
    assert!(w.contains(&StyleWarning::ChordTableValue {
        field: "NTR",
        value: 28
    }));
    assert!(w.contains(&StyleWarning::ChordTableValue {
        field: "RTR",
        value: 110
    }));

    let mut t = table(27, 13, b"Nowhere ");
    t[9] = 3;
    let (r, w) = rules_of(&[chunk(b"Ctab", &t)]);
    assert_eq!(r, None);
    assert!(w.contains(&StyleWarning::ChordTableDestination(3)));
}

#[test]
fn sections_get_their_channels() {
    let mut a = table(27, 3, b"One     ");
    a[9] = 12;
    let mut b = table(27, 3, b"Two     ");
    b[9] = 14;
    let c = casm(&[
        cseg("Main A", &[chunk(b"Ctab", &a)]),
        cseg("Fill In AA", &[chunk(b"Ctab", &b)]),
    ]);
    let s = parse_style(&main_and_fill(&[c]), MAX).unwrap();
    let part = |sec: Section| {
        s.sections
            .iter()
            .find(|d| d.section == sec)
            .unwrap()
            .channels[3]
            .map(|r| r.part)
    };
    assert_eq!(part(Section::Main(Variation::A)), Some(4));
    assert_eq!(part(fill_aa()), Some(6));
    // Channels the group does not list have no rules.
    let main = s
        .sections
        .iter()
        .find(|d| d.section == Section::Main(Variation::A))
        .unwrap();
    assert_eq!(main.channels[10], None);
}

#[test]
fn no_casm_routes_9_to_16_by_default() {
    let s = parse_style(&main_and_fill(&[]), MAX).unwrap();
    for d in &s.sections {
        for c in 0..16u8 {
            let want = (c >= 8).then(|| ChannelRules::default_for_part(c - 8));
            assert_eq!(d.channels[usize::from(c)], want, "{:?} ch {c}", d.section);
        }
    }
}

#[test]
fn cntt_records_find_their_tables_by_channel() {
    // The format groups every Cntt after the last Ctab.
    let a = table(27, 10, b"Bass    ");
    let b = table(27, 11, b"Chord   ");
    let c = casm(&[cseg(
        "Main A",
        &[
            chunk(b"Ctab", &a),
            chunk(b"Ctab", &b),
            chunk(b"Cntt", &[11, 0x05]),
            chunk(b"Cntt", &[10, 0x81]),
        ],
    )]);
    let s = parse_style(&main_and_fill(&[c]), MAX).unwrap();
    let main = s
        .sections
        .iter()
        .find(|d| d.section == Section::Main(Variation::A))
        .unwrap();
    let ntt = |ch: usize| main.channels[ch].map(|r| (r.rules[1].ntt, r.rules[1].bass_on));
    assert_eq!(ntt(10), Some((Ntt::Melody, true)));
    assert_eq!(ntt(11), Some((Ntt::HarmonicMinor, false)));
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}
