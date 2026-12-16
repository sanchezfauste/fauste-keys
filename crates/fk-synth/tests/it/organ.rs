//! The drawbar organ (Phase 7 design §7.3, R59).

use assert_no_alloc::assert_no_alloc;
use fk_model::organ::{Decay, FOOTAGE_RATIOS, Harmonic, OrganSettings, Percussion, Scanner};
use fk_synth::organ::{FOLD_HZ, Organ};

const RATE: u32 = 48_000;

fn hz(key: u8) -> f32 {
    440.0 * 2f32.powf((f32::from(key) - 69.0) / 12.0)
}

/// The amplitude of `freq` in `x` (Goertzel).
fn level(x: &[f32], freq: f32) -> f32 {
    let w = 2.0 * std::f32::consts::PI * freq / RATE as f32;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for v in x {
        let s0 = v + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let p = s1 * s1 + s2 * s2 - c * s1 * s2;
    2.0 * p.max(0.0).sqrt() / x.len() as f32
}

fn only(drawbar: usize) -> OrganSettings {
    let mut d = [0u8; 9];
    d[drawbar] = 8;
    OrganSettings {
        drawbars: d,
        click: 0,
        ..OrganSettings::default()
    }
}

fn render(o: &mut Organ, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames];
    for chunk in out.chunks_mut(256) {
        o.render(chunk);
    }
    out
}

#[test]
fn r59_each_drawbar_sounds_its_footage() {
    for (d, ratio) in FOOTAGE_RATIOS.iter().enumerate() {
        let mut o = Organ::new(RATE, 256);
        o.set(&only(d));
        o.note_on(57);
        let x = render(&mut o, RATE as usize / 2);
        let x = &x[2400..];
        let want = hz(57) * ratio;
        let at = level(x, want);
        assert!(at > 0.01, "drawbar {d}: {at}");
        // The key itself is absent unless this is the 8′.
        if *ratio != 1.0 {
            assert!(level(x, hz(57)) < at / 30.0, "drawbar {d}");
        }
    }
}

#[test]
fn r59_the_top_octave_folds_back() {
    let mut o = Organ::new(RATE, 256);
    o.set(&only(8));
    // C8's 1′ is three octaves up, past the top: it sounds within it.
    o.note_on(108);
    let x = render(&mut o, RATE as usize / 4);
    let x = &x[2400..];
    let f = hz(108);
    assert!(f * 8.0 > FOLD_HZ);
    let mut folded = f * 8.0;
    while folded > FOLD_HZ {
        folded /= 2.0;
    }
    assert!(level(x, folded) > 0.01);
    assert!(level(x, folded * 2.0) < 0.001);
}

fn perc(decay: Decay) -> OrganSettings {
    OrganSettings {
        drawbars: [0, 0, 8, 0, 0, 0, 0, 0, 0],
        percussion: Percussion {
            on: true,
            harmonic: Harmonic::Second,
            decay,
            soft: false,
        },
        click: 0,
        scanner: Scanner::Off,
    }
}

#[test]
fn r59_percussion_decays_fast_or_slow() {
    let window = |o: &mut Organ| render(o, 4800);
    let mut fast = Organ::new(RATE, 256);
    fast.set(&perc(Decay::Fast));
    fast.note_on(60);
    let early = level(&window(&mut fast)[480..], hz(60) * 2.0);
    render(&mut fast, RATE as usize / 2);
    let late = level(&window(&mut fast), hz(60) * 2.0);
    assert!(early > 0.01);
    assert!(late < early / 10.0, "fast: {early} → {late}");
    let mut slow = Organ::new(RATE, 256);
    slow.set(&perc(Decay::Slow));
    slow.note_on(60);
    window(&mut slow);
    render(&mut slow, RATE as usize / 2);
    let slow_late = level(&window(&mut slow), hz(60) * 2.0);
    assert!(slow_late > late * 3.0, "slow {slow_late} vs fast {late}");
}

#[test]
fn r59_percussion_strikes_only_the_first_note_of_a_legato_phrase() {
    let mut o = Organ::new(RATE, 256);
    o.set(&perc(Decay::Slow));
    o.note_on(48);
    render(&mut o, 2400);
    // Played legato: no percussion on the new key.
    o.note_on(67);
    let x = render(&mut o, 4800);
    assert!(level(&x[480..], hz(67) * 2.0) < 0.002);
    // All keys up, then a new phrase: it strikes again.
    o.note_off(48);
    o.note_off(67);
    render(&mut o, 4800);
    o.note_on(67);
    let x = render(&mut o, 4800);
    assert!(level(&x[480..], hz(67) * 2.0) > 0.01);
}

#[test]
fn r59_notes_start_and_end_with_a_short_ramp() {
    let mut o = Organ::new(RATE, 256);
    o.set(&only(2));
    o.note_on(69);
    let x = render(&mut o, 960);
    assert!(x[0].abs() < 0.01);
    let peak = x[480..].iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.02);
    o.note_off(69);
    let x = render(&mut o, 960);
    assert!(x[900..].iter().all(|v| v.abs() < 1e-6));
    assert!(!o.is_active());
}

#[test]
fn r59_key_click_and_scanner_change_the_sound_and_stay_finite() {
    let plain = {
        let mut o = Organ::new(RATE, 256);
        o.set(&only(2));
        o.note_on(60);
        render(&mut o, 4800)
    };
    for s in [
        OrganSettings {
            click: 100,
            ..only(2)
        },
        OrganSettings {
            scanner: Scanner::Vibrato(3),
            ..only(2)
        },
        OrganSettings {
            scanner: Scanner::Chorus(2),
            ..only(2)
        },
    ] {
        let mut o = Organ::new(RATE, 256);
        o.set(&s);
        o.note_on(60);
        let x = render(&mut o, 4800);
        assert!(x.iter().all(|v| v.is_finite()));
        let diff: f32 = x.iter().zip(&plain).map(|(a, b)| (a - b).abs()).sum();
        assert!(diff > 1.0, "{s:?}: {diff}");
    }
}

#[test]
fn r59_nine_full_drawbars_on_ten_keys_stay_in_bounds_without_allocating() {
    let mut o = Organ::new(RATE, 256);
    o.set(&OrganSettings {
        drawbars: [8; 9],
        click: 100,
        percussion: Percussion {
            on: true,
            ..Percussion::default()
        },
        scanner: Scanner::Chorus(3),
    });
    let mut out = vec![0.0f32; 256];
    let mut peak = 0f32;
    assert_no_alloc(|| {
        for k in 60..70 {
            o.note_on(k);
        }
        for _ in 0..200 {
            o.render(&mut out);
            peak = out.iter().fold(peak, |m, v| m.max(v.abs()));
        }
        o.all_off();
        for _ in 0..20 {
            o.render(&mut out);
        }
    });
    assert!(peak.is_finite() && peak < 4.0, "{peak}");
    assert!(!o.is_active());
}
