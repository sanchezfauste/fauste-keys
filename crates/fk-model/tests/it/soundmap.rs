use assert_no_alloc::assert_no_alloc;
use fk_model::soundmap::{
    Fallback, KeyRange, MapEntry, SoundCatalog, SoundMap, SoundRef, SoundRequest, Target,
    VelocityZone, ZoneAction, apply_zones,
};

/// Sources of (bank, program) presets.
struct Catalog(Vec<(&'static str, Vec<(u16, u8)>)>);

impl SoundCatalog for Catalog {
    fn find(&self, source: Option<&str>, bank: u16, program: u8) -> Option<SoundRef> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, (name, _))| source.is_none_or(|s| s == *name))
            .find_map(|(si, (_, presets))| {
                presets
                    .iter()
                    .position(|p| *p == (bank, program))
                    .map(|pi| SoundRef {
                        source: si,
                        preset: pi,
                    })
            })
    }

    fn first(&self) -> Option<SoundRef> {
        self.0
            .iter()
            .position(|(_, p)| !p.is_empty())
            .map(|source| SoundRef { source, preset: 0 })
    }
}

fn gm() -> Catalog {
    Catalog(vec![
        (
            "gm.sf2",
            vec![(0, 0), (0, 5), (0, 40), (16384, 0), (16384, 25)],
        ),
        ("strings.sf2", vec![(0, 48), (128, 3)]),
    ])
}

const DRUMS: [u8; 3] = [120, 126, 127];

fn req(msb: u8, lsb: u8, program: u8) -> SoundRequest {
    SoundRequest {
        msb,
        lsb,
        program,
        drum: false,
    }
}

fn entry(msb: u8, lsb: Option<u8>, program: Option<u8>, target: Option<Target>) -> MapEntry {
    MapEntry {
        msb,
        lsb,
        program,
        target,
        transpose: 0,
        volume_offset_db: 0.0,
        velocity_zones: Vec::new(),
        key_range: None,
    }
}

fn bank(source: &str, bank: u16, program: u8) -> Option<Target> {
    Some(Target::Bank {
        source: source.into(),
        bank,
        program,
    })
}

fn map(entries: Vec<MapEntry>) -> SoundMap {
    SoundMap {
        schema_version: 1,
        entries,
    }
}

#[test]
fn exact_entry_wins() {
    let m = map(vec![
        entry(16, None, Some(5), bank("strings.sf2", 0, 48)),
        entry(16, Some(2), Some(5), bank("strings.sf2", 128, 3)),
    ]);
    let r = m.resolve(&req(16, 2, 5), &DRUMS, &gm());
    assert_eq!(
        (r.sound, r.level),
        (
            Some(SoundRef {
                source: 1,
                preset: 1
            }),
            Fallback::Exact
        )
    );
}

#[test]
fn same_msb_and_program_is_second() {
    let m = map(vec![
        entry(16, None, Some(5), bank("strings.sf2", 0, 48)),
        entry(16, Some(2), Some(5), bank("strings.sf2", 128, 3)),
    ]);
    let r = m.resolve(&req(16, 9, 5), &DRUMS, &gm());
    assert_eq!(
        (r.sound, r.level),
        (
            Some(SoundRef {
                source: 1,
                preset: 0
            }),
            Fallback::SameMsbProgram
        )
    );
}

#[test]
fn missing_target_falls_through() {
    let m = map(vec![entry(16, Some(2), Some(5), bank("absent.sf2", 0, 0))]);
    let r = m.resolve(&req(16, 2, 5), &DRUMS, &gm());
    assert_eq!(
        (r.sound, r.level),
        (
            Some(SoundRef {
                source: 0,
                preset: 1
            }),
            Fallback::GeneralMidi
        )
    );
}

#[test]
fn gm_program_and_kits() {
    let m = map(Vec::new());
    let c = gm();
    let r = m.resolve(&req(0, 0, 40), &DRUMS, &c);
    assert_eq!(
        (r.sound, r.level),
        (
            Some(SoundRef {
                source: 0,
                preset: 2
            }),
            Fallback::GeneralMidi
        )
    );
    let drum = SoundRequest {
        msb: 0,
        lsb: 0,
        program: 25,
        drum: true,
    };
    assert_eq!(
        m.resolve(&drum, &DRUMS, &c).sound,
        Some(SoundRef {
            source: 0,
            preset: 4
        })
    );
    for msb in DRUMS {
        assert_eq!(
            m.resolve(&req(msb, 0, 25), &DRUMS, &c).sound,
            Some(SoundRef {
                source: 0,
                preset: 4
            }),
            "{msb}"
        );
        let r = m.resolve(&req(msb, 0, 99), &DRUMS, &c);
        assert_eq!(
            (r.sound, r.level),
            (
                Some(SoundRef {
                    source: 0,
                    preset: 3
                }),
                Fallback::GeneralMidi
            ),
            "{msb}: kit 0"
        );
    }
}

#[test]
fn first_sound_last_and_nothing_when_empty() {
    let m = map(Vec::new());
    let c = Catalog(vec![("empty.sfz", vec![]), ("piano.sfz", vec![(0, 0)])]);
    let r = m.resolve(&req(0, 0, 70), &DRUMS, &c);
    assert_eq!(
        (r.sound, r.level),
        (
            Some(SoundRef {
                source: 1,
                preset: 0
            }),
            Fallback::FirstSound
        )
    );
    let r = m.resolve(&req(0, 0, 70), &DRUMS, &Catalog(Vec::new()));
    assert_eq!((r.sound, r.level), (None, Fallback::Nothing));
}

#[test]
fn adjustments_come_from_the_most_specific_entry() {
    let zones = vec![VelocityZone {
        lo: 1,
        hi: 127,
        action: ZoneAction::Play,
    }];
    let mut wide = entry(16, None, None, None);
    wide.transpose = -12;
    wide.velocity_zones = zones.clone();
    let mut close = entry(16, None, Some(5), bank("absent.sf2", 0, 0));
    close.volume_offset_db = -3.0;
    let m = map(vec![wide, close]);
    let r = m.resolve(&req(16, 0, 7), &DRUMS, &gm());
    assert_eq!(
        (r.transpose, r.volume_offset_db, r.velocity_zones.clone()),
        (-12, 0.0, zones)
    );
    let r = m.resolve(&req(16, 0, 5), &DRUMS, &gm());
    assert_eq!(
        (r.transpose, r.volume_offset_db, r.velocity_zones.len()),
        (0, -3.0, 0),
        "the closer entry wins even without its sound"
    );
    assert_eq!(r.level, Fallback::GeneralMidi);
}

#[test]
fn zones_remap_drop_and_pass() {
    let m = SoundMap::default_map();
    let r = m.resolve(&req(8, 0, 0), &DRUMS, &gm());
    let z = &r.velocity_zones;
    assert_eq!(
        [1, 50, 100, 101, 127].map(|v| apply_zones(z, v)),
        [Some(1), Some(63), Some(127), None, None]
    );
    let r = m.resolve(&req(0, 0, 0), &DRUMS, &gm());
    assert_eq!(apply_zones(&r.velocity_zones, 77), Some(77));
    let pass = [VelocityZone {
        lo: 0,
        hi: 10,
        action: ZoneAction::Play,
    }];
    assert_eq!(
        (apply_zones(&pass, 5), apply_zones(&pass, 50)),
        (Some(5), Some(50))
    );
}

#[test]
fn default_map_parses_and_holds_numbers_only() {
    let m = SoundMap::default_map();
    assert_eq!(m.schema_version, fk_model::soundmap::SCHEMA_VERSION);
    assert!(!m.entries.is_empty());
    for e in &m.entries {
        assert!(
            matches!(
                e.target,
                None | Some(Target::Gm { .. }) | Some(Target::GmKit { .. })
            ),
            "{e:?}"
        );
    }
    let json = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<SoundMap>(&json).unwrap(), m);
    let mut checked = m.clone();
    assert!(checked.validate().is_empty());
    assert_eq!(checked, m);
}

#[test]
fn validate_drops_bad_entries() {
    let mut bad_zone = entry(1, None, None, None);
    bad_zone.velocity_zones = vec![VelocityZone {
        lo: 90,
        hi: 10,
        action: ZoneAction::Drop,
    }];
    let mut bad_remap = entry(2, None, None, None);
    bad_remap.velocity_zones = vec![VelocityZone {
        lo: 1,
        hi: 10,
        action: ZoneAction::Remap { lo: 1, hi: 200 },
    }];
    let mut bad_volume = entry(3, None, None, None);
    bad_volume.volume_offset_db = f32::NAN;
    let mut m = map(vec![
        entry(200, None, None, None),
        entry(4, Some(128), None, None),
        entry(5, None, Some(128), None),
        entry(6, None, None, Some(Target::Gm { program: 130 })),
        bad_zone,
        bad_remap,
        bad_volume,
        entry(7, None, None, Some(Target::GmKit { program: 0 })),
    ]);
    let w = m.validate();
    assert_eq!(w.len(), 7, "{w:?}");
    assert_eq!(
        m.entries,
        vec![entry(7, None, None, Some(Target::GmKit { program: 0 }))]
    );
}

#[test]
fn apply_zones_does_not_allocate() {
    let zones = SoundMap::default_map().entries[0].velocity_zones.clone();
    let mut sum = 0u32;
    assert_no_alloc(|| {
        for v in 0..=127u8 {
            sum += u32::from(apply_zones(&zones, v).unwrap_or(0));
        }
    });
    assert!(sum > 0);
}

#[test]
fn closest_prefers_program_then_lsb_then_the_first() {
    let with = |lsb, program, transpose| MapEntry {
        transpose,
        ..entry(8, lsb, program, None)
    };
    let m = map(vec![
        with(None, None, 1),
        with(None, Some(5), 2),
        with(None, Some(5), 3),
        with(Some(0), None, 4),
    ]);
    assert_eq!(m.closest(8, 0, 5).map(|e| e.transpose), Some(2));
    assert_eq!(m.closest(8, 0, 6).map(|e| e.transpose), Some(4));
    assert_eq!(m.closest(8, 1, 6).map(|e| e.transpose), Some(1));
    assert!(m.closest(9, 0, 5).is_none());
}

/// Every General MIDI program and kit 0 in one source.
fn full_gm() -> Catalog {
    let mut presets: Vec<(u16, u8)> = (0..=127).map(|p| (0, p)).collect();
    presets.push((16384, 0));
    Catalog(vec![("gm.sf2", presets)])
}

/// The General MIDI program a request resolves to in `full_gm`.
fn gm_program(m: &SoundMap, msb: u8, lsb: u8, program: u8) -> (Option<usize>, Fallback) {
    let r = m.resolve(&req(msb, lsb, program), &DRUMS, &full_gm());
    (r.sound.map(|s| s.preset), r.level)
}

#[test]
fn default_map_names_the_articulation_bank_by_family() {
    let m = SoundMap::default_map();
    // The articulation bank numbers its sounds its own way: a bass at 17,
    // a steel guitar at 1, a clean electric guitar at 3.
    assert_eq!(
        gm_program(&m, 8, 2, 17),
        (Some(33), Fallback::SameMsbProgram)
    );
    assert_eq!(
        gm_program(&m, 8, 16, 1),
        (Some(25), Fallback::SameMsbProgram)
    );
    assert_eq!(
        gm_program(&m, 8, 8, 3),
        (Some(27), Fallback::SameMsbProgram)
    );
    assert_eq!(
        gm_program(&m, 8, 0, 0),
        (Some(24), Fallback::SameMsbProgram)
    );
    // Keyboards above LSB 31 are named exactly.
    assert_eq!(gm_program(&m, 8, 32, 29), (Some(16), Fallback::Exact));
    assert_eq!(gm_program(&m, 8, 33, 20), (Some(7), Fallback::Exact));
    // A program the map does not name keeps the General MIDI fallback.
    assert_eq!(gm_program(&m, 8, 0, 48), (Some(48), Fallback::GeneralMidi));
    // The synth bank: basses and pads.
    assert_eq!(
        gm_program(&m, 49, 0, 20),
        (Some(38), Fallback::SameMsbProgram)
    );
    // Every articulation entry keeps the bank's velocity zones.
    for p in [0, 1, 3, 17, 82] {
        let r = m.resolve(&req(8, 0, p), &DRUMS, &full_gm());
        assert_eq!(apply_zones(&r.velocity_zones, 110), None, "program {p}");
        assert_eq!(
            apply_zones(&r.velocity_zones, 100),
            Some(127),
            "program {p}"
        );
    }
}

#[test]
fn default_map_drops_the_articulation_noise_keys() {
    let m = SoundMap::default_map();
    // Keys from 96 up hold strums and fret noises in the articulation
    // bank, whatever its program.
    for (lsb, p) in [(0, 0), (2, 17), (16, 1), (32, 29), (0, 48)] {
        let r = m.resolve(&req(8, lsb, p), &DRUMS, &full_gm());
        assert_eq!(r.key_range, Some(KeyRange { lo: 0, hi: 95 }), "{lsb} {p}");
    }
    let r = m.resolve(&req(0, 0, 25), &DRUMS, &full_gm());
    assert_eq!(r.key_range, None);
}

#[test]
fn validate_drops_a_reversed_key_range() {
    let mut e = entry(9, None, None, None);
    e.key_range = Some(KeyRange { lo: 90, hi: 10 });
    let mut high = entry(10, None, None, None);
    high.key_range = Some(KeyRange { lo: 0, hi: 128 });
    let mut m = map(vec![e, high]);
    assert_eq!(m.validate().len(), 2);
}
