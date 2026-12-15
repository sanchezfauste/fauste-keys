//! The microphone's voice chain (Phase 6 design §6.3, R49).

use assert_no_alloc::assert_no_alloc;
use fk_model::config::{MicCompressor, MicConfig, MicEcho};
use fk_synth::Buses;
use fk_synth::fx::{VoiceChain, VoiceSettings};

const SR: u32 = 48_000;
const N: usize = 4800;

fn sine(hz: f32, amp: f32) -> Vec<f32> {
    (0..N)
        .map(|i| amp * (2.0 * std::f32::consts::PI * hz * i as f32 / SR as f32).sin())
        .collect()
}

/// Runs `input` through a chain set from `cfg`, block by block; the dry
/// left bus, and the reverb and chorus send buses' left sides.
fn run(cfg: &MicConfig, input: &[f32]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut chain = VoiceChain::new(SR);
    chain.set(&VoiceSettings::from(cfg));
    let mut buses = Buses::new(128);
    let (mut dry, mut rev, mut cho) = (Vec::new(), Vec::new(), Vec::new());
    for block in input.chunks(128) {
        buses.clear(128);
        assert_no_alloc(|| chain.process(block, &mut buses));
        dry.extend_from_slice(&buses.dry[0][..block.len()]);
        rev.extend_from_slice(&buses.reverb[0][..block.len()]);
        cho.extend_from_slice(&buses.chorus[0][..block.len()]);
    }
    (dry, rev, cho)
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

fn plain() -> MicConfig {
    MicConfig {
        reverb_send: 0,
        chorus_send: 0,
        ..MicConfig::default()
    }
}

#[test]
fn r49_gain_scales_the_voice_on_both_sides() {
    let x = sine(440.0, 0.25);
    let (dry, _, _) = run(&plain(), &x);
    assert!((peak(&dry) - 0.25).abs() < 0.01);
    let loud = MicConfig {
        gain_db: 6.0,
        ..plain()
    };
    let (dry, _, _) = run(&loud, &x);
    assert!((peak(&dry) - 0.25 * 1.995).abs() < 0.02, "{}", peak(&dry));
}

#[test]
fn r49_the_low_cut_takes_out_rumble_and_keeps_the_voice() {
    let cfg = MicConfig {
        low_cut_hz: Some(200),
        ..plain()
    };
    let (rumble, _, _) = run(&cfg, &sine(30.0, 0.5));
    let (voice, _, _) = run(&cfg, &sine(1000.0, 0.5));
    // Past the filter's settling.
    assert!(peak(&rumble[N / 2..]) < 0.05, "{}", peak(&rumble[N / 2..]));
    assert!(peak(&voice[N / 2..]) > 0.45);
}

#[test]
fn r49_the_compressor_brings_loud_singing_down() {
    let cfg = MicConfig {
        compressor: Some(MicCompressor {
            threshold_db: -20.0,
            ratio: 4.0,
            makeup_db: 0.0,
        }),
        ..plain()
    };
    let (dry, _, _) = run(&cfg, &sine(440.0, 0.8));
    // −2 dB in, 18 dB over: about −15.5 dB out once settled.
    let settled = peak(&dry[N / 2..]);
    assert!(settled < 0.3, "{settled}");
    let (quiet, _, _) = run(&cfg, &sine(440.0, 0.05));
    assert!((peak(&quiet[N / 2..]) - 0.05).abs() < 0.005);
}

#[test]
fn r49_the_echo_repeats_the_voice_after_its_time() {
    let cfg = MicConfig {
        echo: Some(MicEcho {
            time_ms: 50,
            feedback: 0.5,
            mix: 0.5,
        }),
        ..plain()
    };
    let mut x = vec![0.0; 3 * N];
    x[0] = 1.0;
    let (dry, _, _) = run(&cfg, &x);
    let delay = 2400;
    assert!((dry[0] - 1.0).abs() < 1e-6);
    assert!((dry[delay] - 0.5).abs() < 1e-3, "{}", dry[delay]);
    assert!((dry[2 * delay] - 0.25).abs() < 1e-3, "{}", dry[2 * delay]);
    assert!(dry[delay / 2].abs() < 1e-6);
}

#[test]
fn r49_the_sends_feed_the_global_reverb_and_chorus() {
    let cfg = MicConfig {
        reverb_send: 127,
        chorus_send: 64,
        ..MicConfig::default()
    };
    let x = sine(440.0, 0.5);
    let (dry, rev, cho) = run(&cfg, &x);
    assert!((peak(&rev) - peak(&dry)).abs() < 1e-3);
    assert!((peak(&cho) - peak(&dry) * 64.0 / 127.0).abs() < 1e-3);
}

#[test]
fn r49_a_broken_input_sample_never_reaches_the_buses() {
    let cfg = MicConfig {
        echo: Some(MicEcho::default()),
        ..MicConfig::default()
    };
    let mut x = sine(440.0, 0.5);
    x[10] = f32::NAN;
    x[20] = f32::INFINITY;
    let (dry, rev, cho) = run(&cfg, &x);
    assert!(dry.iter().chain(&rev).chain(&cho).all(|v| v.is_finite()));
}

#[test]
fn r49_a_reset_forgets_the_repeats_and_the_filters() {
    let mut chain = VoiceChain::new(SR);
    chain.set(&VoiceSettings::from(&MicConfig {
        echo: Some(MicEcho {
            time_ms: 50,
            feedback: 0.5,
            mix: 0.5,
        }),
        low_cut_hz: Some(100),
        reverb_send: 0,
        ..MicConfig::default()
    }));
    let mut buses = Buses::new(128);
    let loud = [0.9f32; 128];
    chain.process(&loud, &mut buses);
    chain.reset();
    let mut heard = 0.0f32;
    for _ in 0..40 {
        buses.clear(128);
        assert_no_alloc(|| chain.process(&[0.0; 128], &mut buses));
        heard = heard.max(peak(&buses.dry[0]));
    }
    assert_eq!(heard, 0.0);
}
