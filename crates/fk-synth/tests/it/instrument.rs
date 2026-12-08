use std::sync::Arc;

use fk_model::config::SampleStorage;
use fk_synth::{Instrument, Preset, Region, Sample, SampleData, SoundBank, Trigger};

#[test]
fn i16_samples_convert_to_f32_or_stay_i16() {
    let f = Sample::from_i16("s", 48000, 1, &[-32768, 0, 32767], SampleStorage::F32);
    assert_eq!(f.frames(), 3);
    assert_eq!(f.value(0, 0), -1.0);
    assert_eq!(f.value(2, 0), 32767.0 / 32768.0);
    assert_eq!(f.bytes(), 12);
    assert!(matches!(f.data, SampleData::F32(_)));
    let i = Sample::from_i16("s", 48000, 1, &[-32768, 0, 32767], SampleStorage::I16);
    assert_eq!(i.bytes(), 6);
    assert_eq!(i.value(0, 0), -1.0);
    assert_eq!(i.value(2, 0), 32767.0 / 32768.0);
}

#[test]
fn value_outside_is_silence() {
    let s = Sample::from_i16("s", 48000, 1, &[1000, 2000], SampleStorage::F32);
    assert_eq!(s.value(2, 0), 0.0);
    assert_eq!(s.value(0, 1), 0.0);
    assert_eq!(s.value(usize::MAX, 0), 0.0);
}

#[test]
fn stereo_values_are_interleaved() {
    let s = Sample::from_i16("s", 44100, 2, &[1, 2, 3, 4], SampleStorage::I16);
    assert_eq!(s.frames(), 2);
    assert_eq!(s.value(1, 0), 3.0 / 32768.0);
    assert_eq!(s.value(1, 1), 4.0 / 32768.0);
    let odd = Sample::from_i16("s", 44100, 2, &[1, 2, 3], SampleStorage::I16);
    assert_eq!(odd.frames(), 1, "an incomplete last frame is not a frame");
}

#[test]
fn regions_match_key_and_velocity_ranges() {
    let sample = Arc::new(Sample::from_i16(
        "s",
        48000,
        1,
        &[0; 16],
        SampleStorage::F32,
    ));
    let mut low = Region::new(0, 16);
    low.keys = (0, 59);
    let mut high = Region::new(0, 16);
    high.keys = (60, 127);
    high.velocities = (1, 100);
    let inst = Instrument {
        keyswitch: None,
        key_index: Vec::new(),
        name: "i".into(),
        samples: vec![sample],
        regions: vec![low, high],
    };
    let hits: Vec<usize> = inst.matching(60, 100).map(|(i, _)| i).collect();
    assert_eq!(hits, vec![1]);
    assert_eq!(inst.matching(60, 101).count(), 0);
    assert_eq!(inst.matching(10, 127).count(), 1);
    assert_eq!(inst.sample_bytes(), 64);
}

#[test]
fn find_preset_by_bank_and_program() {
    let inst = Arc::new(Instrument {
        keyswitch: None,
        key_index: Vec::new(),
        name: "i".into(),
        samples: Vec::new(),
        regions: Vec::new(),
    });
    let bank = SoundBank {
        presets: vec![
            Preset {
                bank: 0,
                program: 0,
                name: "a".into(),
                instrument: inst.clone(),
            },
            Preset {
                bank: 128 * 8,
                program: 25,
                name: "b".into(),
                instrument: inst,
            },
        ],
        warnings: Vec::new(),
    };
    assert_eq!(bank.find(1024, 25).map(|p| p.name.as_str()), Some("b"));
    assert!(bank.find(0, 25).is_none());
}

#[test]
fn region_new_has_neutral_sfz_fields() {
    let r = Region::new(0, 10);
    assert_eq!(
        (r.group, r.off_by, r.trigger, r.rt_decay_db),
        (0, 0, Trigger::Attack, 0.0)
    );
    assert_eq!((r.seq, r.rand, r.sw_last), ((1, 1), (0.0, 1.0), None));
}

#[test]
fn key_index_matches_a_full_scan() {
    let sample = std::sync::Arc::new(fk_synth::Sample::from_i16(
        "s",
        48_000,
        1,
        &[0; 10],
        fk_model::config::SampleStorage::I16,
    ));
    let mut seed = 5u32;
    let mut next = |m: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % m) as u8
    };
    let regions = (0..300)
        .map(|_| {
            let mut r = fk_synth::Region::new(0, 10);
            let (a, b) = (next(128), next(128));
            r.keys = (a.min(b), a.max(b));
            let (c, d) = (next(128), next(128));
            r.velocities = (c.min(d), c.max(d));
            r
        })
        .collect();
    let plain = fk_synth::Instrument::new("i", vec![sample], regions, None);
    assert!(plain.has_key_index());
    for key in 0..128u8 {
        for vel in [0u8, 1, 64, 127] {
            let indexed: Vec<usize> = plain.matching(key, vel).map(|(i, _)| i).collect();
            let scanned: Vec<usize> = plain
                .regions
                .iter()
                .enumerate()
                .filter(|(_, r)| r.matches(key, vel))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(indexed, scanned, "{key} {vel}");
        }
    }
}
