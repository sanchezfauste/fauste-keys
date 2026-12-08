use std::sync::Arc;

use assert_no_alloc::assert_no_alloc;
use fk_model::config::SampleStorage;
use fk_synth::voice::{BusSlices, StartParams, Voice, VoiceMods};
use fk_synth::{Instrument, LoopMode, Region, Sample, VelocityGain};

use crate::support::{SR, max_step, rising_crossings, sine_instrument};

const BLOCK: usize = 128;

/// Renders `frames` frames of one voice; returns (left, right).
fn play(v: &mut Voice, frames: usize, mods: &VoiceMods) -> (Vec<f32>, Vec<f32>) {
    let mut l = vec![0.0; frames];
    let mut r = vec![0.0; frames];
    let mut rl = vec![0.0; frames];
    let mut rr = vec![0.0; frames];
    let mut cl = vec![0.0; frames];
    let mut cr = vec![0.0; frames];
    let mut at = 0;
    while at < frames {
        let n = BLOCK.min(frames - at);
        let mut bus = BusSlices {
            dry: [&mut l[at..at + n], &mut r[at..at + n]],
            reverb: [&mut rl[at..at + n], &mut rr[at..at + n]],
            chorus: [&mut cl[at..at + n], &mut cr[at..at + n]],
        };
        v.render(&mut bus, mods);
        at += n;
    }
    (l, r)
}

fn params() -> StartParams {
    StartParams {
        out_rate: SR as f32,
        gain: 1.0,
    }
}

fn started(inst: &Arc<Instrument>, key: u8, vel: u8) -> Voice {
    let mut v = Voice::default();
    v.start(inst, 0, key, vel, params());
    v
}

#[test]
fn key_above_root_plays_higher() {
    let inst = sine_instrument(SR, 100, 4800, 69, true);
    let mut v = started(&inst, 81, 127);
    let (l, _) = play(&mut v, SR as usize, &VoiceMods::default());
    let n = rising_crossings(&l);
    assert!((959..=961).contains(&n), "{n}");
}

#[test]
fn sample_rate_ratio_is_folded_in() {
    let inst = sine_instrument(24_000, 50, 2400, 69, true);
    let mut v = started(&inst, 81, 127);
    let (l, _) = play(&mut v, SR as usize, &VoiceMods::default());
    let n = rising_crossings(&l);
    assert!((959..=961).contains(&n), "{n}");
}

#[test]
fn no_loop_voice_ends_at_sample_end() {
    let inst = sine_instrument(SR, 100, 1000, 60, false);
    let mut v = started(&inst, 60, 127);
    play(&mut v, 900, &VoiceMods::default());
    assert!(v.is_active());
    play(&mut v, 200, &VoiceMods::default());
    assert!(!v.is_active());
}

#[test]
fn continuous_loop_is_seamless() {
    let inst = sine_instrument(SR, 100, 4800, 60, true);
    let mut v = started(&inst, 60, 127);
    let (l, _) = play(&mut v, 48_000, &VoiceMods::default());
    let first = max_step(&l[..4800]);
    assert!(first > 0.0);
    assert!(max_step(&l) <= first * 1.1, "{} vs {first}", max_step(&l));
    assert!(v.is_active());
}

#[test]
fn until_release_loop_plays_tail_after_release() {
    let sample = Sample::from_i16(
        "s",
        SR,
        1,
        &crate::support::sine_values(100, 4800, 1.0),
        SampleStorage::F32,
    );
    let mut r = Region::new(0, 4800);
    r.loop_mode = LoopMode::UntilRelease;
    r.loop_start = 1000;
    r.loop_end = 2000;
    r.amp_env.release = 1.0;
    let inst = Arc::new(Instrument {
        name: "s".into(),
        samples: vec![Arc::new(sample)],
        regions: vec![r],
    });
    let mut v = started(&inst, 60, 127);
    play(&mut v, 10_000, &VoiceMods::default());
    assert!(v.is_active(), "loops while held");
    v.release(1.0);
    // At most 4800 − 1000 frames of tail remain after the loop.
    play(&mut v, 4000, &VoiceMods::default());
    assert!(!v.is_active(), "plays the tail to the end, then stops");
}

#[test]
fn bad_loop_points_are_clamped() {
    let sample = Sample::from_i16("s", SR, 1, &[1000; 500], SampleStorage::F32);
    let mut r = Region::new(0, 500);
    r.loop_mode = LoopMode::Continuous;
    r.loop_start = 50;
    r.loop_end = 99_999;
    r.end = 99_999;
    let inst = Arc::new(Instrument {
        name: "s".into(),
        samples: vec![Arc::new(sample)],
        regions: vec![r.clone()],
    });
    let mut v = started(&inst, 60, 127);
    play(&mut v, 600, &VoiceMods::default());
    assert!(!v.is_active(), "an invalid loop plays as no loop");

    r.loop_start = 400;
    r.loop_end = 100;
    let inst = Arc::new(Instrument {
        name: "s".into(),
        samples: inst.samples.clone(),
        regions: vec![r],
    });
    let mut v = started(&inst, 60, 127);
    play(&mut v, 600, &VoiceMods::default());
    assert!(!v.is_active());
}

#[test]
fn tiny_samples_do_not_panic() {
    for frames in [0usize, 1, 2] {
        for mode in [
            LoopMode::NoLoop,
            LoopMode::Continuous,
            LoopMode::UntilRelease,
        ] {
            let sample = Sample::from_i16("s", SR, 1, &vec![20_000; frames], SampleStorage::I16);
            let mut r = Region::new(0, frames);
            r.loop_mode = mode;
            r.loop_end = frames;
            let inst = Arc::new(Instrument {
                name: "s".into(),
                samples: vec![Arc::new(sample)],
                regions: vec![r],
            });
            for key in [0u8, 60, 127] {
                let mut v = started(&inst, key, 100);
                let (l, _) = play(&mut v, 300, &VoiceMods::default());
                assert!(l.iter().all(|x| x.is_finite()));
            }
        }
    }
    // A region pointing at a sample that does not exist is silent.
    let inst = Arc::new(Instrument {
        name: "s".into(),
        samples: Vec::new(),
        regions: vec![Region::new(3, 10)],
    });
    let v = started(&inst, 60, 100);
    assert!(!v.is_active());
    let mut v = Voice::default();
    v.start(&inst, 7, 60, 100, params());
    assert!(!v.is_active());
}

#[test]
fn pan_is_constant_power() {
    let inst = sine_instrument(SR, 100, 4800, 60, true);
    let mut mods = VoiceMods::default();
    let mut v = started(&inst, 60, 127);
    let (l0, r0) = play(&mut v, 4800, &mods);
    let peak_l = l0.iter().fold(0.0f32, |a, x| a.max(x.abs()));
    let peak_r = r0.iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(
        (peak_l - std::f32::consts::FRAC_1_SQRT_2).abs() < 2e-3
            && (peak_r - std::f32::consts::FRAC_1_SQRT_2).abs() < 2e-3,
        "{peak_l} {peak_r}"
    );
    mods.pan = -1.0;
    let mut v = started(&inst, 60, 127);
    let (l, r) = play(&mut v, 4800, &mods);
    assert!(r.iter().all(|x| x.abs() < 1e-6));
    assert!(l.iter().fold(0.0f32, |a, x| a.max(x.abs())) > 0.99);
}

#[test]
fn velocity_gain_sf2_concave() {
    let sample = Sample::from_i16("s", SR, 1, &[16_384; 4800], SampleStorage::F32);
    let mut r = Region::new(0, 4800);
    r.velocity_gain = VelocityGain::Sf2Concave;
    let inst = Arc::new(Instrument {
        name: "s".into(),
        samples: vec![Arc::new(sample)],
        regions: vec![r],
    });
    let level = |vel: u8| {
        let mut v = started(&inst, 60, vel);
        let (l, _) = play(&mut v, 100, &VoiceMods::default());
        l[50]
    };
    let full = level(127);
    let half = 20.0 * (level(64) / full).log10();
    // SoundFont 2.04: the concave curve over 96 dB gives (v/127)².
    assert!((-12.5..=-11.5).contains(&half), "{half}");
    assert!(
        (full - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3,
        "{full}"
    );
}

#[test]
fn voice_does_not_allocate() {
    let inst = sine_instrument(SR, 100, 4800, 60, true);
    let mut v = Voice::default();
    let mut l = vec![0.0; BLOCK];
    let mut r = vec![0.0; BLOCK];
    let mut a = vec![0.0; BLOCK];
    let mut b = vec![0.0; BLOCK];
    let mut c = vec![0.0; BLOCK];
    let mut d = vec![0.0; BLOCK];
    assert_no_alloc(|| {
        v.start(&inst, 0, 64, 100, params());
        for i in 0..100 {
            let mut bus = BusSlices {
                dry: [&mut l, &mut r],
                reverb: [&mut a, &mut b],
                chorus: [&mut c, &mut d],
            };
            v.render(&mut bus, &VoiceMods::default());
            if i == 50 {
                v.release(1.0);
            }
        }
        v.fade_out(10);
    });
}

#[test]
fn tiny_loop_at_max_pitch_is_cheap() {
    // A crafted rate makes the step hit its cap on a one-frame loop; it
    // must cost about what an ordinary looped voice costs.
    let time = |rate: u32, loop_start: usize, loop_end: usize| {
        let sample = Sample::from_i16("s", rate, 1, &[1000; 8], SampleStorage::F32);
        let mut r = Region::new(0, 8);
        r.loop_mode = LoopMode::Continuous;
        r.loop_start = loop_start;
        r.loop_end = loop_end;
        let inst = Arc::new(Instrument {
            name: "s".into(),
            samples: vec![Arc::new(sample)],
            regions: vec![r],
        });
        let t = std::time::Instant::now();
        for _ in 0..4 {
            let mut v = started(&inst, 127, 100);
            play(&mut v, SR as usize, &VoiceMods::default());
            assert!(v.is_active());
        }
        t.elapsed().as_secs_f64()
    };
    let normal = time(SR, 0, 8);
    let tiny = time(u32::MAX, 3, 4);
    assert!(tiny < 3.0 * normal, "{tiny} s vs {normal} s");
}
