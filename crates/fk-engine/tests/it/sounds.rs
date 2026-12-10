use std::path::PathBuf;

use fk_engine::sounds::{Sources, resolve_sound};
use fk_model::control::SoundChoice;
use fk_model::soundmap::{Fallback, SoundCatalog, SoundMap, SoundRef, SoundRequest};
use fk_synth::sf2::{LoadOptions, load_sf2};

use crate::support::sf2_file;

fn bank(presets: &[(u16, u16, &str)]) -> fk_synth::SoundBank {
    load_sf2(
        &sf2_file(presets),
        &LoadOptions {
            storage: fk_model::config::SampleStorage::F32,
            max_sample_bytes: 1 << 30,
            max_regions: 100_000,
            max_sfz_text_bytes: 1 << 20,
            stream_threshold_bytes: 0,
            preload_frames: 0,
        },
    )
    .unwrap_or(fk_synth::SoundBank {
        presets: Vec::new(),
        warnings: Vec::new(),
    })
}

fn sources() -> Sources {
    let mut s = Sources::default();
    s.add(
        PathBuf::from("/lib/First.sf2"),
        bank(&[(0, 0, "Piano"), (128, 0, "Kit")]),
    );
    s.add(
        PathBuf::from("/lib/second.sf2"),
        bank(&[(0, 0, "Other piano"), (8, 25, "Guitar")]),
    );
    s
}

#[test]
fn catalog_finds_by_source_name_bank_and_program() {
    let s = sources();
    assert_eq!(
        s.find(None, 0, 0),
        Some(SoundRef {
            source: 0,
            preset: 0
        })
    );
    assert_eq!(
        s.find(Some("SECOND.sf2"), 0, 0),
        Some(SoundRef {
            source: 1,
            preset: 0
        })
    );
    // SF2 bank 8 is MSB 8: 8·128 = 1024.
    assert_eq!(
        s.find(None, 1024, 25),
        Some(SoundRef {
            source: 1,
            preset: 1
        })
    );
    assert_eq!(s.find(Some("nope.sf2"), 0, 0), None);
    assert_eq!(
        s.first(),
        Some(SoundRef {
            source: 0,
            preset: 0
        })
    );
    assert!(
        s.instrument(SoundRef {
            source: 1,
            preset: 1
        })
        .is_some()
    );
    assert!(s.memory() > 0);
    let choice = SoundChoice {
        source: "second.sf2".into(),
        bank: 1024,
        program: 25,
    };
    assert_eq!(
        s.find_choice(&choice),
        Some(SoundRef {
            source: 1,
            preset: 1
        })
    );
    // Adding the same path again replaces it.
    let mut s = s;
    s.add(PathBuf::from("/lib/First.sf2"), bank(&[(0, 5, "Only")]));
    assert_eq!(s.list().len(), 2);
    assert_eq!(
        s.find(None, 0, 5),
        Some(SoundRef {
            source: 0,
            preset: 0
        })
    );
}

#[test]
fn resolution_reports_its_fallback_level() {
    let s = sources();
    let map = SoundMap::default_map();
    let gm = resolve_sound(
        &map,
        &SoundRequest {
            msb: 0,
            lsb: 0,
            program: 0,
            drum: false,
        },
        &[127],
        &s,
    );
    assert!(gm.instrument.is_some());
    assert!(matches!(
        gm.level,
        Fallback::Exact | Fallback::SameMsbProgram | Fallback::GeneralMidi
    ));
    // A program nobody has falls to the first sound.
    let far = resolve_sound(
        &map,
        &SoundRequest {
            msb: 99,
            lsb: 3,
            program: 77,
            drum: false,
        },
        &[127],
        &s,
    );
    assert_eq!(far.level, Fallback::FirstSound);
    assert_eq!(
        far.sound,
        Some(SoundRef {
            source: 0,
            preset: 0
        })
    );
    let none = resolve_sound(
        &map,
        &SoundRequest {
            msb: 0,
            lsb: 0,
            program: 0,
            drum: false,
        },
        &[127],
        &Sources::default(),
    );
    assert_eq!(none.level, Fallback::Nothing);
    assert!(none.instrument.is_none());
}
