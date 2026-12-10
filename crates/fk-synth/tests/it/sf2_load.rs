use fk_model::config::SampleStorage;
use fk_synth::sf2::{LoadOptions, load_sf2};
use fk_synth::testing::{GenRecord, Sf2Writer};
use fk_synth::{LoadWarning, LoopMode, Region, SoundBank};

use crate::support::sine_values;

fn g(oper: u16, v: i16) -> GenRecord {
    (oper, v.to_le_bytes())
}

fn range(oper: u16, lo: u8, hi: u8) -> GenRecord {
    (oper, [lo, hi])
}

fn opts() -> LoadOptions {
    LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes: 1 << 30,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 24,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    }
}

/// An unreadable file gives an empty bank, which every test's assertions
/// reject.
fn load(w: Sf2Writer) -> SoundBank {
    load_sf2(&w.build(), &opts()).unwrap_or(SoundBank {
        presets: Vec::new(),
        warnings: Vec::new(),
    })
}

/// A bank with one 1000-frame sample and one instrument of `zones`,
/// played by preset 0:0.
fn one(zones: &[&[GenRecord]]) -> SoundBank {
    load(
        Sf2Writer::new()
            .sample(
                "sine",
                &sine_values(100, 1000, 0.5),
                44_100,
                69,
                Some((100, 900)),
            )
            .instrument("i", zones)
            .preset("P", 0, 0, &[&[g(41, 0)]]),
    )
}

fn regions(bank: &SoundBank) -> &[Region] {
    &bank.presets[0].instrument.regions
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-3 * b.abs().max(1.0)
}

#[test]
fn generators_map_to_the_region() {
    let zone = [
        range(43, 10, 90),
        range(44, 20, 100),
        g(58, 64),
        g(51, 2),
        g(52, -30),
        g(48, 60),
        g(17, 250),
        g(33, -1200),
        g(34, 0),
        g(35, 1200),
        g(36, -2400),
        g(37, 200),
        g(38, 2400),
        g(54, 1),
        g(0, 10),
        g(4, 1),
        g(1, -20),
        g(2, 5),
        g(3, -5),
        g(57, 3),
        g(16, 500),
        g(15, 250),
        g(23, -1200),
        g(24, 0),
        g(6, 30),
        g(8, 6000),
        g(9, 100),
        g(11, 1200),
        g(26, -1200),
        g(29, 500),
        g(53, 0),
    ];
    let bank = load(
        Sf2Writer::new()
            .sample("long", &vec![100; 40_000], 32_000, 69, Some((100, 39_000)))
            .instrument("i", &[&zone])
            .preset("P", 0, 0, &[&[g(41, 0)]]),
    );
    assert!(bank.warnings.is_empty(), "{:?}", bank.warnings);
    let r = &regions(&bank)[0];
    assert_eq!(
        (r.keys, r.velocities, r.root_key),
        ((10, 90), (20, 100), 64)
    );
    assert!(close(r.tune_cents, 170.0) && close(r.keytrack_cents, 100.0));
    assert!(close(r.gain_db, -6.0), "{}", r.gain_db);
    assert!(close(r.pan, 0.5));
    let e = r.amp_env;
    assert!(
        close(e.delay, 0.5) && close(e.attack, 1.0) && close(e.hold, 2.0),
        "{e:?}"
    );
    assert!(
        close(e.decay, 0.25) && close(e.sustain, 0.1) && close(e.release, 4.0),
        "{e:?}"
    );
    assert_eq!(r.loop_mode, LoopMode::Continuous);
    assert_eq!(
        (r.start, r.end, r.loop_start, r.loop_end),
        (32_778, 39_980, 105, 38_995)
    );
    assert_eq!((r.group, r.off_by), (3, 3));
    assert!(close(r.reverb_send, 0.5) && close(r.chorus_send, 0.25));
    assert!(
        close(r.vibrato.delay, 0.5)
            && close(r.vibrato.freq_hz, 8.176)
            && close(r.vibrato.depth_cents, 30.0)
    );
    let f = r.filter.unwrap();
    assert!(close(f.cutoff_hz, 8.175_8 * 32.0), "{}", f.cutoff_hz);
    assert!(
        close(f.resonance_db, 10.0)
            && close(f.env_cents, 1200.0)
            && close(f.velocity_cents, -2400.0)
    );
    assert!(
        close(f.env.attack, 0.5) && close(f.env.sustain, 0.5),
        "{:?}",
        f.env
    );
    let s = &bank.presets[0].instrument.samples[r.sample];
    assert_eq!((s.rate, s.frames()), (32_000, 40_000));
}

#[test]
fn defaults_and_sample_modes() {
    let bank = one(&[&[g(53, 0)], &[g(54, 3), g(53, 0)], &[g(54, 2), g(53, 0)]]);
    let r = regions(&bank);
    let d = &r[0];
    assert_eq!(
        (d.keys, d.velocities, d.root_key, d.loop_mode),
        ((0, 127), (0, 127), 69, LoopMode::NoLoop)
    );
    assert_eq!(
        (d.start, d.end, d.loop_start, d.loop_end),
        (0, 1000, 100, 900)
    );
    assert!(
        close(d.amp_env.attack, 0.000_976_6) && close(d.amp_env.sustain, 1.0),
        "{:?}",
        d.amp_env
    );
    assert!(d.filter.is_none() && d.gain_db == 0.0);
    assert_eq!(r[1].loop_mode, LoopMode::UntilRelease);
    assert_eq!(r[2].loop_mode, LoopMode::NoLoop);
}

#[test]
fn filter_at_13500_cents_is_none() {
    let bank = one(&[&[g(8, 13_500), g(53, 0)], &[g(8, 13_499), g(53, 0)]]);
    assert!(regions(&bank)[0].filter.is_none());
    assert!(regions(&bank)[1].filter.is_some());
}

#[test]
fn instrument_global_zone_is_the_default() {
    let bank = one(&[
        &[g(48, 100), g(17, -500)],
        &[g(17, 500), g(53, 0)],
        &[g(53, 0)],
    ]);
    let r = regions(&bank);
    assert_eq!(r.len(), 2, "the global zone is not a region");
    assert!(close(r[0].pan, 1.0) && close(r[0].gain_db, -10.0));
    assert!(close(r[1].pan, -1.0) && close(r[1].gain_db, -10.0));
}

#[test]
fn preset_generators_add_and_ranges_intersect() {
    let bank = load(
        Sf2Writer::new()
            .sample("sine", &sine_values(100, 1000, 0.5), 44_100, 69, None)
            .instrument("i", &[&[range(43, 0, 60), g(48, 100), g(51, 1), g(53, 0)]])
            .preset(
                "P",
                0,
                0,
                &[
                    &[
                        range(43, 40, 127),
                        g(48, 50),
                        g(51, 2),
                        g(58, 10),
                        g(0, 500),
                        g(41, 0),
                    ],
                    &[range(43, 70, 127), g(41, 0)],
                ],
            ),
    );
    let r = regions(&bank);
    assert_eq!(r.len(), 1, "an empty intersection makes no region");
    assert_eq!(r[0].keys, (40, 60));
    assert!(close(r[0].gain_db, -15.0) && close(r[0].tune_cents, 300.0));
    assert_eq!(
        (r[0].root_key, r[0].start),
        (69, 0),
        "instrument-only generators are ignored on presets"
    );
}

#[test]
fn preset_global_zone_applies() {
    let bank = load(
        Sf2Writer::new()
            .sample("sine", &sine_values(100, 1000, 0.5), 44_100, 69, None)
            .instrument("i", &[&[g(53, 0)]])
            .preset(
                "P",
                0,
                0,
                &[&[g(17, 250)], &[g(41, 0)], &[g(17, -250), g(41, 0)]],
            ),
    );
    let r = regions(&bank);
    assert_eq!(r.len(), 2);
    assert!(close(r[0].pan, 0.5) && close(r[1].pan, -0.5));
}

#[test]
fn banks_and_samples_are_shared() {
    let bank = load(
        Sf2Writer::new()
            .sample("sine", &sine_values(100, 1000, 0.5), 44_100, 69, None)
            .instrument("i", &[&[g(53, 0)], &[g(53, 0)]])
            .preset("Kit", 128, 0, &[&[g(41, 0)]])
            .preset("Bass", 8, 33, &[&[g(41, 0)]]),
    );
    assert_eq!(
        bank.find(128 * 128, 0).map(|p| p.name.as_str()),
        Some("Kit")
    );
    let bass = bank.find(8 * 128, 33).unwrap();
    assert_eq!(bass.instrument.samples.len(), 1, "one copy per instrument");
    assert_eq!(bass.instrument.regions.len(), 2);
}

#[test]
fn ignored_generators_and_modulators_are_reported_once() {
    let bank = one(&[&[g(5, 10), g(53, 0)], &[g(5, 20), g(46, 60), g(53, 0)]]);
    let ignored: Vec<_> = bank
        .warnings
        .iter()
        .filter(|w| matches!(w, LoadWarning::IgnoredGenerator(_)))
        .collect();
    assert_eq!(
        ignored,
        vec![
            &LoadWarning::IgnoredGenerator(5),
            &LoadWarning::IgnoredGenerator(46)
        ]
    );
}

/// The body offset of chunk `tag`.
fn body(bytes: &[u8], tag: &[u8; 4]) -> usize {
    bytes
        .windows(4)
        .position(|w| w == tag)
        .unwrap_or(usize::MAX)
        + 8
}

fn two_presets() -> Vec<u8> {
    Sf2Writer::new()
        .sample("a", &sine_values(100, 1000, 0.5), 44_100, 60, None)
        .sample("b", &sine_values(50, 1000, 0.5), 44_100, 60, None)
        .instrument("ia", &[&[g(53, 0)]])
        .instrument("ib", &[&[g(53, 1)]])
        .preset("A", 0, 0, &[&[g(41, 0)]])
        .preset("B", 0, 1, &[&[g(41, 1)], &[g(48, 10), g(41, 1)]])
        .build()
}

#[test]
fn sample_past_smpl_is_dropped() {
    let mut bytes = two_presets();
    let s = body(&bytes, b"shdr") + 24;
    bytes[s..s + 4].copy_from_slice(&1_000_000u32.to_le_bytes());
    let bank = load_sf2(&bytes, &opts()).unwrap();
    assert!(
        bank.warnings
            .contains(&LoadWarning::SamplePastData("a".into())),
        "{:?}",
        bank.warnings
    );
    assert!(
        bank.find(0, 0).is_none(),
        "a preset with no region is dropped"
    );
    assert!(bank.find(0, 1).is_some());
}

#[test]
fn bags_out_of_order_are_ignored() {
    // Preset B's second bag starts before its first.
    let mut bytes = two_presets();
    let b = body(&bytes, b"pbag") + 2 * 4;
    bytes[b..b + 2].copy_from_slice(&0u16.to_le_bytes());
    let bank = load_sf2(&bytes, &opts()).unwrap();
    assert!(
        bank.warnings
            .contains(&LoadWarning::BadZone { preset: "B".into() }),
        "{:?}",
        bank.warnings
    );
    assert!(bank.find(0, 0).is_some() && bank.find(0, 1).is_none());

    // A preset whose bag index is past the bags (the range before it
    // ends there too, so only the first preset can lie alone).
    let mut bytes = two_presets();
    let p = body(&bytes, b"phdr") + 24;
    bytes[p..p + 2].copy_from_slice(&900u16.to_le_bytes());
    let bank = load_sf2(&bytes, &opts()).unwrap();
    assert!(
        bank.warnings
            .contains(&LoadWarning::BadZone { preset: "A".into() })
    );
    assert!(bank.find(0, 1).is_some());

    // An instrument whose generators run backwards.
    let mut bytes = two_presets();
    let i = body(&bytes, b"ibag") + 4;
    bytes[i..i + 2].copy_from_slice(&9u16.to_le_bytes());
    let bank = load_sf2(&bytes, &opts()).unwrap();
    assert!(
        bank.warnings
            .contains(&LoadWarning::BadZone { preset: "B".into() }),
        "{:?}",
        bank.warnings
    );
}

#[test]
fn memory_limit_drops_and_reports() {
    let o = LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes: 5000,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 24,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    };
    let bank = load_sf2(&two_presets(), &o).unwrap();
    assert!(bank.find(0, 0).is_some());
    assert!(bank.find(0, 1).is_none());
    assert!(
        bank.warnings
            .contains(&LoadWarning::MemoryLimit { dropped_regions: 2 }),
        "{:?}",
        bank.warnings
    );
}

#[test]
fn i16_storage_halves_memory() {
    let bytes = two_presets();
    let f = load_sf2(&bytes, &opts()).unwrap();
    let h = load_sf2(
        &bytes,
        &LoadOptions {
            storage: SampleStorage::I16,
            max_sample_bytes: 1 << 30,
            max_regions: 100_000,
            max_sfz_text_bytes: 1 << 24,
            stream_threshold_bytes: 0,
            preload_frames: 0,
        },
    )
    .unwrap();
    let size = |b: &SoundBank| b.find(0, 0).unwrap().instrument.sample_bytes();
    assert_eq!(size(&f), 4000);
    assert_eq!(size(&h), 2000);
}

#[test]
fn sf3_compressed_samples_are_reported() {
    let mut bytes = two_presets();
    let k = body(&bytes, b"shdr") + 44;
    bytes[k..k + 2].copy_from_slice(&0x11u16.to_le_bytes());
    let bank = load_sf2(&bytes, &opts()).unwrap();
    assert!(
        bank.warnings
            .contains(&LoadWarning::CompressedSample("a".into()))
    );
    assert!(bank.find(0, 0).is_none());
}

#[test]
fn region_limit_drops_presets_that_would_pass_it() {
    // B expands 2 preset zones × 1 instrument zone; with A's region that
    // is 3 regions, over a limit of 2.
    let o = LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes: 1 << 30,
        max_regions: 2,
        max_sfz_text_bytes: 1 << 24,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    };
    let bank = load_sf2(&two_presets(), &o).unwrap();
    assert!(bank.find(0, 0).is_some());
    assert!(bank.find(0, 1).is_none());
    assert!(
        bank.warnings
            .contains(&LoadWarning::RegionLimit { dropped_presets: 1 }),
        "{:?}",
        bank.warnings
    );
}

#[test]
fn many_zones_in_a_small_file_stop_at_the_limit() {
    let izone: Vec<GenRecord> = vec![g(53, 0)];
    let izones: Vec<&[GenRecord]> = vec![&izone; 2000];
    let pzone: Vec<GenRecord> = vec![g(41, 0)];
    let pzones: Vec<&[GenRecord]> = vec![&pzone; 2000];
    let bytes = Sf2Writer::new()
        .sample("s", &[1; 10], 44_100, 60, None)
        .instrument("i", &izones)
        .preset("P", 0, 0, &pzones)
        .build();
    let o = LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes: 1 << 30,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 24,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    };
    let t = std::time::Instant::now();
    let bank = load_sf2(&bytes, &o).unwrap();
    assert!(bank.presets.is_empty());
    assert!(
        bank.warnings
            .contains(&LoadWarning::RegionLimit { dropped_presets: 1 })
    );
    assert!(t.elapsed().as_secs_f32() < 2.0, "{:?}", t.elapsed());
}

#[test]
fn sf2_exclusive_class_maps_to_group_and_off_by() {
    let bank = one(&[&[g(57, 3), g(53, 0)]]);
    let r = &regions(&bank)[0];
    assert_eq!((r.group, r.off_by), (3, 3));
}
