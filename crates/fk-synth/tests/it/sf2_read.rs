use fk_synth::sf2::{Sf2Error, read_sf2};
use fk_synth::testing::Sf2Writer;
use proptest::prelude::*;

/// Generators: 43 key range, 53 sample ID, 41 instrument.
fn bank() -> Vec<u8> {
    Sf2Writer::new()
        .name("Test bank")
        .sample("sine", &[0, 1000, -1000, 7], 44_100, 69, Some((1, 3)))
        .sample("click", &[5; 10], 22_050, 60, None)
        .instrument(
            "lead",
            &[
                &[(43, [0, 59]), (53, [0, 0])],
                &[(43, [60, 127]), (53, [1, 0])],
            ],
        )
        .instrument("drum", &[&[(53, [1, 0])]])
        .preset("Lead", 0, 80, &[&[(41, [0, 0])]])
        .preset(
            "Kit",
            128,
            0,
            &[&[(41, [1, 0])], &[(48, [0xF6, 0xFF]), (41, [0, 0])]],
        )
        .build()
}

#[test]
fn writer_output_reads_back() {
    let bytes = bank();
    let f = read_sf2(&bytes).unwrap();
    assert_eq!(f.name, "Test bank");
    assert_eq!(f.ignored_modulators, 0);

    let names: Vec<_> = f
        .presets
        .iter()
        .map(|p| (p.name.as_str(), p.bank, p.program, p.bag_index))
        .collect();
    assert_eq!(
        names,
        vec![("Lead", 0, 80, 0), ("Kit", 128, 0, 1)],
        "EOP is dropped"
    );
    let insts: Vec<_> = f
        .instruments
        .iter()
        .map(|i| (i.name.as_str(), i.bag_index))
        .collect();
    assert_eq!(insts, vec![("lead", 0), ("drum", 2)], "EOI is dropped");

    // Bags keep their terminal record: it closes the last zone.
    let pb: Vec<_> = f.preset_bags.iter().map(|b| b.gen_index).collect();
    assert_eq!(pb, vec![0, 1, 2, 4]);
    let ib: Vec<_> = f.inst_bags.iter().map(|b| b.gen_index).collect();
    assert_eq!(ib, vec![0, 2, 4, 5]);
    assert!(f.inst_bags.iter().all(|b| b.mod_index == 0));

    let g = f.inst_gens.get(1).unwrap();
    assert_eq!((g.oper, g.as_u16()), (53, 0));
    assert_eq!(f.inst_gens.first().unwrap().as_range(), (0, 59));
    assert_eq!(f.preset_gens.get(2).unwrap().as_i16(), -10);
    assert_eq!(f.inst_gens.len(), 6, "with the terminal generator");

    assert_eq!(f.sample_headers.len(), 2, "EOS is dropped");
    let s0 = &f.sample_headers[0];
    assert_eq!(
        (
            s0.name.as_str(),
            s0.start,
            s0.end,
            s0.loop_start,
            s0.loop_end
        ),
        ("sine", 0, 4, 1, 3)
    );
    assert_eq!(
        (s0.rate, s0.original_key, s0.correction, s0.link, s0.kind),
        (44_100, 69, 0, 0, 1)
    );
    let s1 = &f.sample_headers[1];
    assert_eq!(
        (s1.start, s1.end, s1.rate, s1.original_key),
        (50, 60, 22_050, 60),
        "46 frames of padding"
    );
    let smpl: Vec<i16> = f
        .samples_raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes(*c))
        .collect();
    assert_eq!(&smpl[..4], &[0, 1000, -1000, 7]);
    assert_eq!(&smpl[50..60], &[5; 10]);
}

/// Grows chunk `tag` by `extra` zero bytes and fixes every enclosing size.
fn grow_chunk(bytes: &mut Vec<u8>, tag: &[u8; 4], extra: usize) {
    // A missing tag indexes out of bounds and fails the test.
    let find = |b: &[u8], t: &[u8]| b.windows(4).position(|w| w == t).unwrap_or(usize::MAX);
    let le32 = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let add = |b: &mut Vec<u8>, at: usize| {
        let v = le32(b, at) + extra as u32;
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    };
    let p = find(bytes, tag);
    let size = le32(bytes, p + 4) as usize;
    bytes.splice(p + 8 + size..p + 8 + size, std::iter::repeat_n(0, extra));
    add(bytes, p + 4);
    let pdta = find(bytes, b"pdta");
    add(bytes, pdta - 4);
    add(bytes, 4);
}

#[test]
fn sf2_lying_sizes_are_errors_not_panics() {
    let mut bytes = bank();
    let riff = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    bytes[4..8].copy_from_slice(&(riff + 1000).to_le_bytes());
    assert!(
        read_sf2(&bytes).is_ok(),
        "a RIFF size past the end reads what is there"
    );

    let mut bytes = bank();
    grow_chunk(&mut bytes, b"pbag", 2);
    assert_eq!(
        read_sf2(&bytes).unwrap_err(),
        Sf2Error::BadRecordSize("pbag")
    );

    let mut bytes = bank();
    grow_chunk(&mut bytes, b"shdr", 4);
    assert_eq!(
        read_sf2(&bytes).unwrap_err(),
        Sf2Error::BadRecordSize("shdr")
    );

    // A chunk claiming more bytes than its list holds.
    let mut bytes = bank();
    let p = bytes.windows(4).position(|w| w == b"igen").unwrap();
    bytes[p + 4..p + 8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(read_sf2(&bytes).is_err());
}

#[test]
fn missing_pdta_is_an_error() {
    let mut bytes = bank();
    let p = bytes.windows(4).position(|w| w == b"pdta").unwrap();
    bytes[p..p + 4].copy_from_slice(b"xdta");
    assert_eq!(
        read_sf2(&bytes).unwrap_err(),
        Sf2Error::MissingChunk("pdta")
    );
}

#[test]
fn not_a_soundfont() {
    assert_eq!(read_sf2(b"").unwrap_err(), Sf2Error::NotRiff);
    assert_eq!(
        read_sf2(b"RIFF\x04\0\0\0WAVE").unwrap_err(),
        Sf2Error::NotSoundFont
    );
}

proptest! {
    #[test]
    fn reader_is_total(data in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = read_sf2(&data);
    }

    #[test]
    fn mutated_files_do_not_panic(edits in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..8)) {
        let mut bytes = bank();
        let n = bytes.len();
        for (at, v) in edits {
            bytes[at % n] = v;
        }
        let _ = read_sf2(&bytes);
    }
}
