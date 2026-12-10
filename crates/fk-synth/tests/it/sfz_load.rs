use std::collections::HashMap;
use std::path::{Path, PathBuf};

use fk_model::config::SampleStorage;
use fk_synth::sfz::{SfzError, load_sfz};
use fk_synth::testing::{MemFiles, WavWriter};
use fk_synth::{
    Crossfade, Envelope, Instrument, KeySwitch, LoadOptions, LoadWarning, LoopMode, OffMode,
    SoundBank, Trigger, VelocityGain,
};

fn opts() -> LoadOptions {
    LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes: 1 << 30,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 20,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    }
}

fn wav(frames: usize, channels: u16, looped: Option<(u32, u32)>) -> Vec<u8> {
    WavWriter::new(44_100, channels)
        .samples(&vec![0.5; frames * usize::from(channels)])
        .loop_points(looped)
        .build()
}

fn files(sfz: &str, extra: &[(&str, Vec<u8>)]) -> MemFiles {
    let mut m: HashMap<PathBuf, Vec<u8>> = extra
        .iter()
        .map(|(p, b)| (Path::new("inst").join(p), b.clone()))
        .collect();
    m.insert(PathBuf::from("inst/piano.sfz"), sfz.as_bytes().to_vec());
    MemFiles(m)
}

fn load_with(f: &MemFiles, o: &LoadOptions) -> Result<SoundBank, SfzError> {
    load_sfz(Path::new("inst/piano.sfz"), f, o)
}

fn load(sfz: &str, extra: &[(&str, Vec<u8>)]) -> SoundBank {
    // An error shows as an empty bank whose one warning names it.
    load_with(&files(sfz, extra), &opts()).unwrap_or_else(|e| SoundBank {
        presets: Vec::new(),
        warnings: vec![LoadWarning::BadZone {
            preset: e.to_string(),
        }],
    })
}

fn inst(b: &SoundBank) -> &Instrument {
    &b.presets[0].instrument
}

#[test]
fn opcodes_map_to_the_region() {
    let b = load(
        "<region> sample=a.wav key=c#4 lovel=10 hivel=100 pitch_keytrack=50 transpose=2 tune=-10\n\
         volume=-6 amp_veltrack=50 pan=-50 ampeg_delay=0.1 ampeg_attack=0.2 ampeg_hold=0.3\n\
         ampeg_decay=0.4 ampeg_sustain=50 ampeg_release=0.6 loop_mode=loop_sustain loop_start=10\n\
         loop_end=89 offset=5 trigger=release rt_decay=3 seq_length=4 seq_position=2 lorand=0.25\n\
         hirand=0.5 group=3 off_by=4 fil_type=lpf_2p cutoff=1000 resonance=6 fil_veltrack=1200\n\
         sw_last=24 sw_lokey=24 sw_hikey=26 sw_default=25\n\
         <region> sample=a.wav lokey=c4 hikey=72 pitch_keycenter=62 loop_mode=one_shot\n\
         <region> sample=a.wav lokey=eb-1 loop_mode=no_loop\n\
         <region> sample=a.wav loop_mode=loop_continuous",
        &[("a.wav", wav(100, 1, None))],
    );
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    assert_eq!(
        (
            b.presets[0].bank,
            b.presets[0].program,
            b.presets[0].name.as_str()
        ),
        (0, 0, "piano")
    );
    let i = inst(&b);
    let r = &i.regions[0];
    assert_eq!(
        (r.keys, r.root_key, r.velocities),
        ((61, 61), 61, (10, 100))
    );
    assert_eq!(
        (r.keytrack_cents, r.tune_cents, r.gain_db, r.pan),
        (50.0, 190.0, -6.0, -0.5)
    );
    assert_eq!(r.velocity_gain, VelocityGain::Track(0.5));
    assert_eq!(
        r.amp_env,
        Envelope {
            delay: 0.1,
            attack: 0.2,
            hold: 0.3,
            decay: 0.4,
            sustain: 0.5,
            release: 0.6
        }
    );
    assert_eq!(
        (r.loop_mode, r.loop_start, r.loop_end, r.start),
        (LoopMode::UntilRelease, 10, 90, 5)
    );
    assert_eq!(
        (r.trigger, r.rt_decay_db, r.seq, r.rand),
        (Trigger::Release, 3.0, (4, 2), (0.25, 0.5))
    );
    assert_eq!((r.group, r.off_by, r.sw_last), (3, 4, Some(24)));
    let f = r.filter.unwrap();
    assert_eq!(
        (f.cutoff_hz, f.resonance_db, f.velocity_cents),
        (2000.0, 6.0, -1200.0)
    );
    assert_eq!(
        i.keyswitch,
        Some(KeySwitch {
            lo: 24,
            hi: 26,
            default: Some(25)
        })
    );
    let r = &i.regions[1];
    assert_eq!(
        (r.keys, r.root_key, r.loop_mode, r.filter),
        ((60, 72), 62, LoopMode::OneShot, None)
    );
    assert_eq!(
        (i.regions[2].keys, i.regions[2].loop_mode),
        ((3, 127), LoopMode::NoLoop)
    );
    assert_eq!(i.regions[3].loop_mode, LoopMode::Continuous);
    assert_eq!(
        i.regions[3].velocity_gain,
        VelocityGain::Track(1.0),
        "amp_veltrack 100 by default"
    );
}

#[test]
fn amp_velcurve_points_interpolate() {
    let b = load(
        "<region> sample=a.wav amp_velcurve_64=0.5",
        &[("a.wav", wav(10, 1, None))],
    );
    let VelocityGain::Curve(t) = &inst(&b).regions[0].velocity_gain else {
        panic!("{:?}", inst(&b).regions[0].velocity_gain);
    };
    for (v, g) in [(0, 0.0), (32, 0.25), (64, 0.5), (96, 0.75), (127, 1.0)] {
        assert!((t[v] - g).abs() < 0.01, "{v}: {}", t[v]);
    }
}

#[test]
fn sample_loop_sets_default_loop_mode() {
    let b = load(
        "<region> sample=a.wav\n<region> sample=b.wav",
        &[
            ("a.wav", wav(100, 1, Some((10, 90)))),
            ("b.wav", wav(100, 1, None)),
        ],
    );
    let r = &inst(&b).regions;
    assert_eq!(
        (r[0].loop_mode, r[0].loop_start, r[0].loop_end),
        (LoopMode::Continuous, 10, 90)
    );
    assert_eq!(r[1].loop_mode, LoopMode::NoLoop);
}

#[test]
fn stereo_samples_stay_stereo() {
    let b = load("<region> sample=s.wav", &[("s.wav", wav(50, 2, None))]);
    assert_eq!(
        (inst(&b).samples[0].channels, inst(&b).samples[0].frames()),
        (2, 50)
    );
}

#[test]
fn default_path_and_backslashes() {
    let b = load(
        "<control> default_path=Samples\\Piano\\\n#include \"more.sfz\"\n<region> sample=sub\\a.wav",
        &[
            ("Samples/Piano/sub/a.wav", wav(10, 1, None)),
            ("more.sfz", b"<region> sample=sub/a.wav".to_vec()),
        ],
    );
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    assert_eq!(inst(&b).regions.len(), 2);
}

#[test]
fn samples_are_decoded_once() {
    let b = load(
        "<region> sample=a.wav key=60\n<region> sample=a.wav key=61",
        &[("a.wav", wav(10, 1, None))],
    );
    let i = inst(&b);
    assert_eq!(i.samples.len(), 1);
    assert!(i.regions.iter().all(|r| r.sample == 0));
}

#[test]
fn missing_and_bad_samples_are_reported_once() {
    let b = load(
        "<region> sample=gone.wav\n<region> sample=gone.wav\n<region> sample=bad.wav\n\
         <region> sample=bad.wav\n<region> sample=a.wav",
        &[
            ("a.wav", wav(10, 1, None)),
            ("bad.wav", b"RIFF junk".to_vec()),
        ],
    );
    assert_eq!(
        b.warnings,
        vec![
            LoadWarning::MissingSample("gone.wav".into()),
            LoadWarning::UndecodableSample("bad.wav".into())
        ]
    );
    assert_eq!(inst(&b).regions.len(), 1);
}

#[test]
fn unknown_opcodes_are_counted() {
    let b = load(
        "<region> sample=a.wav foo=1\n<region> sample=a.wav foo=2 fil_type=hpf_2p cutoff=500",
        &[("a.wav", wav(10, 1, None))],
    );
    assert!(
        b.warnings.contains(&LoadWarning::UnknownOpcode {
            name: "foo".into(),
            count: 2
        }),
        "{:?}",
        b.warnings
    );
    assert!(b.warnings.contains(&LoadWarning::UnsupportedValue {
        opcode: "fil_type".into(),
        value: "hpf_2p".into()
    }));
    assert_eq!(inst(&b).regions[1].filter, None);
}

#[test]
fn region_and_memory_limits_apply() {
    let sfz = "<region> sample=a.wav\n<region> sample=a.wav\n<region> sample=b.wav";
    let f = files(
        sfz,
        &[("a.wav", wav(100, 1, None)), ("b.wav", wav(100, 1, None))],
    );
    let b = load_with(
        &f,
        &LoadOptions {
            max_regions: 2,
            ..opts()
        },
    )
    .unwrap();
    assert_eq!(inst(&b).regions.len(), 2);
    assert!(
        b.warnings
            .contains(&LoadWarning::TooManyRegions { dropped: 1 }),
        "{:?}",
        b.warnings
    );
    let b = load_with(
        &f,
        &LoadOptions {
            max_sample_bytes: 600,
            ..opts()
        },
    )
    .unwrap();
    assert_eq!(inst(&b).regions.len(), 2);
    assert!(
        b.warnings
            .contains(&LoadWarning::MemoryLimit { dropped_regions: 1 }),
        "{:?}",
        b.warnings
    );
}

#[test]
fn unreadable_and_empty_files_are_errors() {
    let f = files("", &[]);
    assert_eq!(
        load_sfz(Path::new("inst/none.sfz"), &f, &opts()).unwrap_err(),
        SfzError::Unreadable
    );
    assert_eq!(load_with(&f, &opts()).unwrap_err(), SfzError::NoRegions);
    let f = files("<region> sample=gone.wav", &[]);
    assert_eq!(load_with(&f, &opts()).unwrap_err(), SfzError::NoRegions);
}

#[test]
fn keyless_and_unsupported_trigger_regions_are_dropped() {
    let b = load(
        "<region> sample=a.wav key=-1\n<region> sample=a.wav lokey=-1 hikey=-1\n\
         <region> sample=a.wav on_locc64=64\n<region> sample=a.wav trigger=legato\n\
         <region> sample=a.wav lokey=-1 hikey=60 trigger=release_key\n<region> sample=a.wav trigger=first",
        &[("a.wav", wav(10, 1, None))],
    );
    let r = &inst(&b).regions;
    assert_eq!(r.len(), 3, "{r:?}");
    assert_eq!(r[0].trigger, Trigger::Legato);
    assert_eq!((r[1].keys, r[1].trigger), ((0, 60), Trigger::Release));
    assert_eq!(r[2].trigger, Trigger::First);
    assert!(
        b.warnings.contains(&LoadWarning::UnsupportedValue {
            opcode: "on_locc64".into(),
            value: "64".into()
        }),
        "{:?}",
        b.warnings
    );
    assert!(!b.warnings.iter().any(|w| matches!(w, LoadWarning::UnsupportedValue { opcode, .. } if opcode == "key" || opcode == "hikey")));
    assert!(inst(&b).has_key_index());
}

#[test]
fn articulation_opcodes_map_to_the_region() {
    let b = load(
        "<region> sample=a.wav trigger=legato locc64=64 hicc64=127 lohdcc1=0 \
         xfin_lovel=20 xfin_hivel=60 xf_velcurve=gain xfout_lokey=c5 xfout_hikey=c6 \
         amp_keytrack=-1.5 amp_keycenter=c4 pitch_veltrack=1200 polyphony=1 \
         note_polyphony=2 off_mode=normal off_time=0.3",
        &[("a.wav", wav(10, 1, None))],
    );
    let r = &inst(&b).regions[0];
    assert_eq!(r.trigger, Trigger::Legato);
    assert_eq!(r.cc_ranges, vec![(64, 64, 127)]);
    assert_eq!(r.xf.vel_in, (20, 60));
    assert!(!r.xf.vel_power);
    assert!(r.xf.key_power);
    assert_eq!(r.xf.key_out, (72, 84));
    assert_eq!(r.amp_keytrack_db, -1.5);
    assert_eq!(r.amp_keycenter, 60);
    assert_eq!(r.pitch_veltrack_cents, 1200.0);
    assert_eq!(r.polyphony, Some(1));
    assert_eq!(r.note_polyphony, Some(2));
    assert_eq!(r.off_mode, OffMode::Normal);
    assert_eq!(r.off_time, Some(0.3));
    assert!(
        b.warnings
            .iter()
            .any(|w| matches!(w, LoadWarning::UnknownOpcode { name, .. } if name == "lohdcc1"))
    );
}

#[test]
fn first_trigger_and_cc_bounds() {
    let b = load(
        "<region> sample=a.wav trigger=first locc300=1 hicc64=200\n\
         <region> sample=a.wav hicc64=63",
        &[("a.wav", wav(10, 1, None))],
    );
    let r = &inst(&b).regions;
    assert_eq!(r[0].trigger, Trigger::First);
    assert!(r[0].cc_ranges.is_empty(), "{:?}", r[0].cc_ranges);
    for (opcode, value) in [("locc300", "1"), ("hicc64", "200")] {
        assert!(
            b.warnings.contains(&LoadWarning::UnsupportedValue {
                opcode: opcode.into(),
                value: value.into()
            }),
            "{opcode}: {:?}",
            b.warnings
        );
    }
    assert_eq!(r[1].cc_ranges, vec![(64, 0, 63)]);
    assert_eq!(r[1].off_mode, OffMode::Fast);
    assert_eq!(r[1].xf, Crossfade::default());
}

#[test]
fn crossfade_gain_curves() {
    let d = Crossfade::default();
    for k in [0, 60, 127] {
        for v in [0, 1, 64, 127] {
            assert_eq!(d.gain(k, v), 1.0, "{k} {v}");
        }
    }
    let x = Crossfade {
        vel_in: (20, 60),
        ..Crossfade::default()
    };
    assert_eq!(x.gain(60, 20), 0.0);
    assert!((x.gain(60, 40) - 0.5f32.sqrt()).abs() < 1e-6);
    assert_eq!(x.gain(60, 60), 1.0);
    let y = Crossfade {
        key_out: (72, 84),
        key_power: false,
        ..Crossfade::default()
    };
    assert_eq!(y.gain(72, 100), 1.0);
    assert!((y.gain(78, 100) - 0.5).abs() < 1e-6);
    assert_eq!(y.gain(84, 100), 0.0);
    let rev = Crossfade {
        vel_in: (60, 20),
        ..Crossfade::default()
    };
    assert_eq!(rev.gain(60, 10), 0.0);
    assert_eq!(rev.gain(60, 20), 1.0);
    assert!(rev.gain(60, 40).is_finite());
}
