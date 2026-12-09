//! Note transposition (spec §3.5, R29–R31). The worked examples come from
//! the style-format guide (§5.2.5–§5.2.7); the golden table pins the rest.

use fk_model::chord::{Chord, ChordType};
use fk_model::note::PitchClass;
use fk_model::transpose::{
    ChannelRules, NoteRules, Ntr, Ntt, Retrigger, Rtr, retrigger, transpose_note,
};
use proptest::prelude::*;

fn chord(root: u8, kind: ChordType) -> Chord {
    Chord {
        root: PitchClass::new(root),
        kind,
        bass: None,
    }
}

fn rules(ntr: Ntr, ntt: Ntt) -> NoteRules {
    NoteRules {
        ntr,
        ntt,
        bass_on: false,
        high_key: PitchClass::new(11),
        low: 0,
        high: 127,
        rtr: Rtr::PitchShift,
    }
}

fn all(notes: &[u8], src: Chord, to: Chord, r: &NoteRules) -> Vec<Option<u8>> {
    notes
        .iter()
        .map(|&n| transpose_note(n, src, to, r))
        .collect()
}

fn some(v: &[u8]) -> Vec<Option<u8>> {
    v.iter().copied().map(Some).collect()
}

const C: u8 = 0;
const F: u8 = 5;

#[test]
fn r30_root_transposition_keeps_the_voicing() {
    let r = rules(Ntr::RootTransposition, Ntt::Chord);
    let src = chord(C, ChordType::Major);
    assert_eq!(
        all(&[48, 52, 55], src, chord(F, ChordType::Major), &r),
        some(&[53, 57, 60])
    );
}

#[test]
fn r30_root_fixed_keeps_the_range() {
    let r = rules(Ntr::RootFixed, Ntt::Chord);
    let src = chord(C, ChordType::Major);
    assert_eq!(
        all(&[48, 52, 55], src, chord(F, ChordType::Major), &r),
        some(&[48, 53, 57])
    );
}

#[test]
fn r30_high_key_drops_roots_above_it() {
    let mut r = rules(Ntr::RootTransposition, Ntt::Chord);
    r.high_key = PitchClass::new(F);
    let src = chord(C, ChordType::Major);
    let cases: [(u8, [u8; 3]); 5] = [
        (0, [48, 52, 55]),
        (1, [49, 53, 56]),
        (2, [50, 54, 57]),
        (5, [53, 57, 60]),
        (6, [42, 46, 49]),
    ];
    for (root, want) in cases {
        assert_eq!(
            all(&[48, 52, 55], src, chord(root, ChordType::Major), &r),
            some(&want),
            "root {root}"
        );
    }
}

#[test]
fn r30_limits_fold_by_octaves() {
    let mut r = rules(Ntr::RootTransposition, Ntt::Chord);
    (r.low, r.high) = (48, 62);
    let src = chord(C, ChordType::Major);
    let cases: [(u8, [u8; 3]); 3] = [(0, [52, 55, 60]), (1, [53, 56, 61]), (3, [55, 58, 51])];
    for (root, want) in cases {
        assert_eq!(
            all(&[52, 55, 60], src, chord(root, ChordType::Major), &r),
            some(&want),
            "root {root}"
        );
    }
}

#[test]
fn r30_melody_maps_scale_degrees() {
    let r = rules(Ntr::RootTransposition, Ntt::Melody);
    let src = chord(C, ChordType::Maj7);
    assert_eq!(
        transpose_note(64, src, chord(C, ChordType::Minor), &r),
        Some(63)
    );
    assert_eq!(
        transpose_note(71, src, chord(C, ChordType::Seventh), &r),
        Some(70)
    );
    assert_eq!(
        transpose_note(62, src, chord(F, ChordType::Major), &r),
        Some(67)
    );
}

#[test]
fn r30_minor_tables_move_only_their_degrees() {
    let src = chord(C, ChordType::Maj7);
    let to = chord(C, ChordType::Minor);
    let r = rules(Ntr::RootTransposition, Ntt::HarmonicMinor);
    assert_eq!(all(&[64, 69, 62, 71], src, to, &r), some(&[63, 68, 62, 71]));
    let r = rules(Ntr::RootTransposition, Ntt::MelodicMinor);
    assert_eq!(all(&[64, 69], src, to, &r), some(&[63, 69]));
}

#[test]
fn r30_bass_on_plays_the_bass_note() {
    let mut r = rules(Ntr::RootTransposition, Ntt::Melody);
    let src = chord(C, ChordType::Maj7);
    let to = Chord {
        bass: Some(PitchClass::new(4)),
        ..chord(C, ChordType::Major)
    };
    assert_eq!(transpose_note(48, src, to, &r), Some(48));
    r.bass_on = true;
    assert_eq!(transpose_note(48, src, to, &r), Some(52));
}

#[test]
fn r30_guitar_maps_source_notes_to_strings() {
    let r = rules(Ntr::Guitar, Ntt::GuitarStroke);
    let src = chord(C, ChordType::Maj7);
    assert_eq!(
        all(
            &[50, 52, 53, 55, 57, 59],
            src,
            chord(C, ChordType::Major),
            &r
        ),
        some(&[40, 48, 52, 55, 60, 64])
    );
}

#[test]
fn r30_bypass_returns_the_note() {
    let r = rules(Ntr::RootTransposition, Ntt::Bypass);
    let src = chord(C, ChordType::Maj7);
    for kind in ChordType::ALL {
        assert_eq!(transpose_note(61, src, chord(7, kind), &r), Some(61));
    }
}

#[test]
fn r30_narrow_limits_can_drop_a_note() {
    let mut r = rules(Ntr::RootTransposition, Ntt::Melody);
    (r.low, r.high) = (60, 64);
    let src = chord(C, ChordType::Maj7);
    assert_eq!(
        transpose_note(69, src, chord(C, ChordType::Major), &r),
        None
    );
}

const NTTS: [Ntt; 11] = [
    Ntt::Bypass,
    Ntt::Melody,
    Ntt::Chord,
    Ntt::MelodicMinor,
    Ntt::MelodicMinor5,
    Ntt::HarmonicMinor,
    Ntt::HarmonicMinor5,
    Ntt::NaturalMinor,
    Ntt::NaturalMinor5,
    Ntt::Dorian,
    Ntt::Dorian5,
];

fn any_rules() -> impl Strategy<Value = NoteRules> {
    (
        prop_oneof![Just(Ntr::RootTransposition), Just(Ntr::RootFixed)],
        0..NTTS.len(),
        any::<bool>(),
        0u8..12,
        0u8..=116,
        11u8..=127,
    )
        .prop_map(|(ntr, ntt, bass_on, hk, low, span)| NoteRules {
            ntr,
            ntt: NTTS[ntt],
            bass_on,
            high_key: PitchClass::new(hk),
            low,
            high: low.saturating_add(span).min(127),
            rtr: Rtr::PitchShift,
        })
}

fn any_chord() -> impl Strategy<Value = Chord> {
    (
        0u8..12,
        0..ChordType::ALL.len(),
        proptest::option::of(0u8..12),
    )
        .prop_map(|(r, k, b)| Chord {
            root: PitchClass::new(r),
            kind: ChordType::ALL[k],
            bass: b.map(PitchClass::new),
        })
}

proptest! {
    #[test]
    fn results_stay_within_the_limits(n in 0u8..128, src in any_chord(), to in any_chord(),
                                      r in any_rules()) {
        if r.high - r.low >= 11 {
            let out = transpose_note(n, Chord { bass: None, ..src }, to, &r);
            let out = out.expect("an octave always fits");
            prop_assert!(out >= r.low && out <= r.high);
        }
    }

    #[test]
    fn chord_tones_land_on_chord_tones(n in 24u8..104, src in any_chord(), to in any_chord(),
                                       fixed in any::<bool>()) {
        let src = Chord { bass: None, ..src };
        let to = Chord { bass: None, ..to };
        let d = (n + 12 - src.root.get()) % 12;
        prop_assume!(src.kind.intervals() & (1 << d) != 0);
        let ntr = if fixed { Ntr::RootFixed } else { Ntr::RootTransposition };
        let out = transpose_note(n, src, to, &rules(ntr, Ntt::Chord)).expect("full range");
        let e = (out + 12 - to.root.get()) % 12;
        prop_assert!(to.kind.intervals() & (1 << e) != 0, "{n} -> {out}");
    }
}

#[test]
fn root_transposition_keeps_the_order() {
    let r = rules(Ntr::RootTransposition, Ntt::Chord);
    for kind in ChordType::ALL {
        for from in 0u8..12 {
            let tones: Vec<u8> = (48u8..72)
                .filter(|n| kind.intervals() & (1 << ((n + 12 - from) % 12)) != 0)
                .collect();
            for to in 0u8..12 {
                let out: Vec<_> = tones
                    .iter()
                    .map(|&n| transpose_note(n, chord(from, kind), chord(to, kind), &r))
                    .collect();
                assert!(
                    out.windows(2).all(|w| w[0] < w[1]),
                    "{kind:?} {from}->{to}: {tones:?} -> {out:?}"
                );
            }
        }
    }
}

/// Every (NTR, NTT) pair the format documents, source CM7, every chord type
/// in C, F# and B, source notes 60..=71. `FK_BLESS=1` rewrites the file.
#[test]
fn r30_golden_table_cm7() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/it/golden/transpose_cm7.txt"
    );
    let mut pairs: Vec<(Ntr, Ntt)> = Vec::new();
    for ntr in [Ntr::RootTransposition, Ntr::RootFixed] {
        pairs.extend(NTTS.iter().map(|&ntt| (ntr, ntt)));
    }
    for ntt in [
        Ntt::GuitarAllPurpose,
        Ntt::GuitarStroke,
        Ntt::GuitarArpeggio,
    ] {
        pairs.push((Ntr::Guitar, ntt));
    }
    let src = chord(0, ChordType::Maj7);
    let mut text = String::new();
    for (ntr, ntt) in pairs {
        let mut r = rules(ntr, ntt);
        r.high_key = PitchClass::new(6);
        for root in [0u8, 6, 11] {
            for kind in ChordType::ALL {
                let notes: Vec<String> = (60u8..=71)
                    .map(|n| {
                        transpose_note(n, src, chord(root, kind), &r)
                            .map_or("-".to_string(), |k| k.to_string())
                    })
                    .collect();
                text.push_str(&format!(
                    "{ntr:?} {ntt:?} {root} {kind:?}: {}\n",
                    notes.join(" ")
                ));
            }
        }
    }
    if std::env::var_os("FK_BLESS").is_some() {
        std::fs::write(path, &text).expect("write the golden table");
        return;
    }
    let want = std::fs::read_to_string(path).expect("golden table (run with FK_BLESS=1)");
    for (i, (got, want)) in text.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, want, "golden line {}", i + 1);
    }
    assert_eq!(text.lines().count(), want.lines().count());
}

fn channel(note_mute: u16, chord_mute: u64) -> ChannelRules {
    ChannelRules {
        note_mute,
        chord_mute,
        ..ChannelRules::default_for_part(3)
    }
}

#[test]
fn r29_note_mute_silences_a_root() {
    let c = channel(0x0FFE, u64::MAX);
    assert!(!c.plays(Some(chord(0, ChordType::Major))));
    assert!(c.plays(Some(chord(2, ChordType::Major))));
}

#[test]
fn r29_chord_mute_silences_a_type() {
    let c = channel(0x0FFF, !(1 << 8));
    assert!(!c.plays(Some(chord(0, ChordType::Minor))));
    assert!(c.plays(Some(chord(0, ChordType::Major))));
}

#[test]
fn r29_no_chord_plays() {
    assert!(channel(0, 0).plays(None));
}

#[test]
fn ctb2_ranges_pick_rules_by_source_note() {
    let mut c = ChannelRules::default_for_part(3);
    c.middle = (50, 70);
    c.rules[0].low = 1;
    c.rules[1].low = 2;
    c.rules[2].low = 3;
    let lows: Vec<u8> = [49, 50, 70, 71]
        .iter()
        .map(|&n| c.rules_for(n).low)
        .collect();
    assert_eq!(lows, [1, 2, 2, 3]);
}

#[test]
fn r31_each_retrigger_rule() {
    let src = chord(0, ChordType::Maj7);
    let to = chord(F, ChordType::Major);
    let with = |rtr| NoteRules {
        rtr,
        ..rules(Ntr::RootTransposition, Ntt::Chord)
    };
    // E (64) under C plays 64; under F it becomes A (69); F's root nearest
    // to 64 is 65.
    assert_eq!(
        retrigger(64, 64, src, to, &with(Rtr::Stop)),
        Retrigger::Release
    );
    assert_eq!(
        retrigger(64, 64, src, to, &with(Rtr::PitchShift)),
        Retrigger::Shift(69)
    );
    assert_eq!(
        retrigger(64, 64, src, to, &with(Rtr::PitchShiftToRoot)),
        Retrigger::Shift(65)
    );
    assert_eq!(
        retrigger(64, 64, src, to, &with(Rtr::Retrigger)),
        Retrigger::Restrike(69)
    );
    assert_eq!(
        retrigger(64, 64, src, to, &with(Rtr::RetriggerToRoot)),
        Retrigger::Restrike(65)
    );
    assert_eq!(
        retrigger(64, 64, src, to, &with(Rtr::NoteGenerator)),
        Retrigger::Restrike(69)
    );
    // Same pitch: kept; no octave left: released.
    let same = chord(0, ChordType::Major);
    assert_eq!(
        retrigger(64, 64, src, same, &with(Rtr::PitchShift)),
        Retrigger::Keep
    );
    assert_eq!(
        retrigger(65, 64, src, to, &with(Rtr::PitchShiftToRoot)),
        Retrigger::Keep
    );
    let mut narrow = with(Rtr::PitchShift);
    (narrow.low, narrow.high) = (60, 64);
    assert_eq!(retrigger(64, 64, src, to, &narrow), Retrigger::Release);
}

#[test]
fn default_rules_follow_the_part_roles() {
    let ntr_ntt = |p: u8| {
        let r = ChannelRules::default_for_part(p).rules[1];
        (r.ntr, r.ntt, r.bass_on)
    };
    assert_eq!(ntr_ntt(0), (Ntr::RootFixed, Ntt::Bypass, false));
    assert_eq!(ntr_ntt(1), (Ntr::RootFixed, Ntt::Bypass, false));
    assert_eq!(ntr_ntt(2), (Ntr::RootTransposition, Ntt::Melody, true));
    for p in 3..=5 {
        assert_eq!(ntr_ntt(p), (Ntr::RootFixed, Ntt::Chord, false));
    }
    for p in 6..=7 {
        assert_eq!(ntr_ntt(p), (Ntr::RootTransposition, Ntt::Melody, false));
    }
    let c = ChannelRules::default_for_part(4);
    assert_eq!(c.part, 4);
    assert_eq!(c.source_chord, chord(0, ChordType::Maj7));
    assert_eq!(
        (c.note_mute, c.chord_mute & 0x3_FFFF_FFFF),
        (0x0FFF, 0x3_FFFF_FFFF)
    );
    assert_eq!(c.rules[1].high_key, PitchClass::new(6));
    assert_eq!(c.rules[1].rtr, Rtr::PitchShift);
    assert_eq!((c.rules[1].low, c.rules[1].high), (0, 127));
}

#[test]
fn r30_root_fixed_melody_keeps_the_contour() {
    // A line D E F over CM7 under F# minor: one nearest root move (down a
    // tritone, tie down), not each note to its own nearest octave.
    let r = rules(Ntr::RootFixed, Ntt::Melody);
    let src = chord(C, ChordType::Maj7);
    assert_eq!(
        all(&[62, 64, 65], src, chord(6, ChordType::Minor), &r),
        some(&[56, 57, 59])
    );
    // Every root and type: rising scale tones stay rising.
    for root in 0..12 {
        for kind in ChordType::ALL {
            let out = all(&[60, 62, 64, 65, 67, 69, 71], src, chord(root, kind), &r);
            assert!(
                out.windows(2).all(|w| w[0] <= w[1]),
                "{root} {kind:?}: {out:?}"
            );
        }
    }
}
