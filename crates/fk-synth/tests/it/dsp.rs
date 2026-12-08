use assert_no_alloc::assert_no_alloc;
use fk_synth::Envelope;
use fk_synth::dsp::{EnvelopeState, Lfo, LowPass, Stage};

const SR: f32 = 48_000.0;

fn db(x: f32) -> f32 {
    20.0 * x.log10()
}

fn env(f: impl FnOnce(&mut Envelope)) -> EnvelopeState {
    let mut e = Envelope::default();
    f(&mut e);
    EnvelopeState::new(&e, SR)
}

#[test]
fn envelope_attack_reaches_full_at_its_frame() {
    let mut e = env(|e| e.attack = 0.01);
    let v: Vec<f32> = (0..481).map(|_| e.tick()).collect();
    assert!(v[478] < 1.0);
    assert!((v[479] - 1.0).abs() < 1e-6, "{}", v[479]);
    assert!((v[0] - 1.0 / 480.0).abs() < 1e-6);
}

#[test]
fn envelope_delay_is_silent() {
    let mut e = env(|e| {
        e.delay = 0.001;
        e.attack = 0.001;
    });
    let v: Vec<f32> = (0..96).map(|_| e.tick()).collect();
    assert!(v[..48].iter().all(|x| *x == 0.0));
    assert!(v[48] > 0.0);
    assert_eq!(e.stage(), Stage::Sustain);
}

#[test]
fn envelope_decay_falls_96_db_per_decay_time() {
    let mut e = env(|e| {
        e.decay = 1.0;
        e.sustain = 0.0;
    });
    let mut last = 1.0;
    for _ in 0..24_000 {
        last = e.tick();
    }
    assert!((db(last) + 48.0).abs() < 0.1, "{}", db(last));
}

#[test]
fn envelope_stops_at_sustain() {
    let mut e = env(|e| {
        e.decay = 0.1;
        e.sustain = 0.5;
    });
    for _ in 0..48_000 {
        e.tick();
    }
    assert!((e.level() - 0.5).abs() < 1e-6);
    assert_eq!(e.stage(), Stage::Sustain);
}

#[test]
fn envelope_release_from_any_stage_ends_below_minus_96_db() {
    for start_frames in [0usize, 10, 1000] {
        let mut e = env(|e| {
            e.attack = 0.01;
            e.release = 0.5;
        });
        for _ in 0..start_frames {
            e.tick();
        }
        let from = e.level().max(1e-9);
        e.release(1.0);
        let mut frames = 0;
        while !e.finished() && frames < 100_000 {
            e.tick();
            frames += 1;
        }
        let expected = ((96.0 + db(from)) / 96.0 * 0.5 * SR).max(0.0);
        assert!(e.finished());
        assert!(
            (frames as f32 - expected).abs() <= 2.0,
            "start {start_frames}: {frames} vs {expected}"
        );
    }
}

#[test]
fn release_time_scale_lengthens_release() {
    let count = |scale: f32| {
        let mut e = env(|e| e.release = 0.1);
        e.tick();
        e.release(scale);
        let mut n = 0;
        while !e.finished() {
            e.tick();
            n += 1;
        }
        n
    };
    assert_eq!(count(1.0), 4800);
    assert_eq!(count(3.0), 14400);
}

#[test]
fn zero_times_are_instant() {
    let mut e = env(|_| {});
    assert_eq!(e.tick(), 1.0);
    e.release(1.0);
    e.tick();
    assert!(e.finished());
    assert_eq!(e.level(), 0.0);
}

fn sine_rms(f: &mut LowPass, hz: f32) -> f32 {
    let mut sum = 0.0;
    let n = 48_000;
    for i in 0..n {
        let x = (2.0 * std::f32::consts::PI * hz * i as f32 / SR).sin();
        let y = f.process(x);
        if i >= n / 2 {
            sum += y * y;
        }
    }
    (sum / (n / 2) as f32).sqrt() * std::f32::consts::SQRT_2
}

#[test]
fn lowpass_passes_low_and_cuts_high() {
    let mut f = LowPass::new();
    f.set(1000.0, 0.0, SR);
    assert!(sine_rms(&mut f, 100.0) > 0.95);
    f.reset();
    assert!(sine_rms(&mut f, 10_000.0) < 0.05);
}

#[test]
fn lowpass_is_stable_with_extreme_settings() {
    let mut f = LowPass::new();
    for (cut, res) in [
        (0.0, 96.0),
        (1e9, 96.0),
        (f32::NAN, f32::NAN),
        (440.0, -50.0),
    ] {
        f.set(cut, res, SR);
        for i in 0..10_000 {
            let y = f.process(if i % 2 == 0 { 1.0 } else { -1.0 });
            assert!(y.is_finite(), "{cut} {res}");
        }
    }
    f.set(1000.0, 0.0, SR);
    f.process(f32::NAN);
    assert!(f.process(0.5).is_finite());
}

#[test]
fn lfo_waits_its_delay_then_oscillates() {
    let mut l = Lfo::new(0.1, 5.0, SR);
    assert_eq!(l.advance(4800), 0.0);
    assert!(l.advance(0).abs() < 1e-3, "starts at 0 after the delay");
    l.advance(2400);
    assert!((l.advance(0) - 1.0).abs() < 1e-3);
    l.advance(2400);
    assert!(l.advance(0).abs() < 1e-3);
    l.advance(2400);
    assert!((l.advance(0) + 1.0).abs() < 1e-3);
    l.advance(2400);
    assert!(l.advance(0).abs() < 1e-3);
}

#[test]
fn dsp_does_not_allocate() {
    let mut e = env(|e| {
        e.attack = 0.01;
        e.decay = 0.2;
        e.sustain = 0.3;
        e.release = 0.2;
    });
    let mut f = LowPass::new();
    let mut l = Lfo::new(0.0, 6.0, SR);
    assert_no_alloc(|| {
        for i in 0..10_000 {
            let a = e.tick();
            f.set(500.0 + 100.0 * l.advance(1), 3.0, SR);
            let _ = f.process(a);
            if i == 5000 {
                e.release(1.0);
            }
        }
    });
}

#[test]
fn filter_state_flushes_denormals() {
    let mut f = LowPass::new();
    f.set(100.0, 20.0, 48_000.0);
    for _ in 0..1000 {
        f.process(1.0);
    }
    let mut last = 1.0;
    for _ in 0..(48_000 * 5 / 2) {
        last = f.process(0.0);
    }
    assert_eq!(last, 0.0, "the state decays to exactly zero");
}
