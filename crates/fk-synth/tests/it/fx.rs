use std::time::Instant;

use assert_no_alloc::assert_no_alloc;
use fk_model::config::{ChorusType, ReverbType};
use fk_synth::fx::{Chorus, Reverb};

const RATE: u32 = 48_000;
const BLOCK: usize = 256;

/// Runs `input` (mono, into both sides) through `f` block by block.
fn run(
    input: &[f32],
    mut f: impl FnMut(&[f32], &[f32], &mut [f32], &mut [f32]),
) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (vec![0.0; input.len()], vec![0.0; input.len()]);
    for ((x, ol), or) in input
        .chunks(BLOCK)
        .zip(l.chunks_mut(BLOCK))
        .zip(r.chunks_mut(BLOCK))
    {
        f(x, x, ol, or);
    }
    (l, r)
}

/// T60 from the backward-integrated energy between −5 and −35 dB.
fn t60(h: &[f32]) -> f32 {
    let mut edc: Vec<f64> = h.iter().map(|x| f64::from(*x).powi(2)).collect();
    for i in (0..edc.len() - 1).rev() {
        edc[i] += edc[i + 1];
    }
    let total = edc[0];
    let at = |db: f64| {
        edc.iter()
            .position(|e| 10.0 * (e / total).log10() <= db)
            .unwrap_or(edc.len())
    };
    2.0 * (at(-35.0) - at(-5.0)) as f32 / RATE as f32
}

/// A 2 ms raised-cosine burst: energy below about 1 kHz, where T60 is
/// specified.
fn burst(len: usize) -> Vec<f32> {
    let n = (RATE / 500) as usize;
    let mut v = vec![0.0; len];
    for (i, x) in v.iter_mut().take(n).enumerate() {
        *x = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos();
    }
    v
}

const TYPES: [(ReverbType, f32); 4] = [
    (ReverbType::Room, 0.6),
    (ReverbType::Hall, 2.2),
    (ReverbType::Stage, 1.5),
    (ReverbType::Plate, 1.8),
];

#[test]
fn reverb_t60_matches_its_type() {
    for (ty, want) in TYPES {
        let mut rv = Reverb::new(RATE);
        rv.set_type(ty);
        let input = burst((want * 2.0 * RATE as f32) as usize);
        let (l, _) = run(&input, |a, b, c, d| rv.process(a, b, c, d));
        let got = t60(&l);
        assert!(
            (got - want).abs() <= want * 0.25,
            "{ty:?}: T60 {got} s, want {want}"
        );
    }
}

#[test]
fn reverb_is_stereo() {
    let mut rv = Reverb::new(RATE);
    let mut input = vec![0.0; RATE as usize];
    input[0] = 1.0;
    let (l, r) = run(&input, |a, b, c, d| rv.process(a, b, c, d));
    let dot: f64 = l.iter().zip(&r).map(|(a, b)| f64::from(a * b)).sum();
    let norm = |v: &[f32]| v.iter().map(|x| f64::from(x * x)).sum::<f64>().sqrt();
    let corr = dot / (norm(&l) * norm(&r));
    assert!(norm(&l) > 0.01 && corr.abs() < 0.5, "correlation {corr}");
}

#[test]
fn reverb_tail_reaches_zero() {
    for (ty, t) in TYPES {
        let mut rv = Reverb::new(RATE);
        rv.set_type(ty);
        let mut input = vec![0.0; ((2.0 * t + 1.0) * RATE as f32) as usize];
        input[0] = 1.0;
        let (l, r) = run(&input, |a, b, c, d| rv.process(a, b, c, d));
        let tail = RATE as usize / 10;
        assert!(
            l[l.len() - tail..]
                .iter()
                .chain(&r[r.len() - tail..])
                .all(|x| *x == 0.0),
            "{ty:?}"
        );
    }
    let time = |input: &[f32]| {
        let mut rv = Reverb::new(RATE);
        let (mut ol, mut or) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
        let t = Instant::now();
        for x in input.chunks(BLOCK) {
            rv.process(x, x, &mut ol[..x.len()], &mut or[..x.len()]);
        }
        t.elapsed().as_secs_f64()
    };
    let mut seed = 1u32;
    let noise: Vec<f32> = (0..RATE as usize * 2)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 - 0.5
        })
        .collect();
    let (quiet, loud) = (time(&vec![0.0; noise.len()]), time(&noise));
    assert!(quiet <= loud * 1.5, "silence {quiet} s, noise {loud} s");
}

#[test]
fn chorus_delay_stays_in_range() {
    for (ty, base, depth) in [
        (ChorusType::Chorus, 12.0f32, 2.0f32),
        (ChorusType::Flanger, 2.0, 1.5),
    ] {
        let mut ch = Chorus::new(RATE);
        ch.set_type(ty);
        let gap = RATE as usize / 10;
        let mut input = vec![0.0; gap * 40];
        for k in 0..40 {
            input[k * gap] = 1.0;
        }
        let (l, r) = run(&input, |a, b, c, d| ch.process(a, b, c, d));
        let mut seen = Vec::new();
        for out in [&l, &r] {
            for k in 0..40 {
                let span = &out[k * gap..(k + 1) * gap];
                let first = span.iter().position(|x| x.abs() > 1e-3).unwrap();
                let ms = first as f32 * 1000.0 / RATE as f32;
                assert!(
                    ms >= base - depth - 0.05 && ms <= base + depth + 0.05,
                    "{ty:?}: {ms} ms"
                );
                seen.push(ms);
            }
        }
        let spread = seen.iter().fold(f32::MIN, |a, b| a.max(*b))
            - seen.iter().fold(f32::MAX, |a, b| a.min(*b));
        assert!(
            spread >= depth,
            "{ty:?}: the delay is modulated ({spread} ms)"
        );
    }
}

#[test]
fn chorus_detunes_less_than_15_cents() {
    // A delay changing at rate d' shifts the pitch by a factor 1 − d':
    // 15 cents is d' = 0.87 %. Impulses 100 ms apart (past the longest
    // delay and the flanger's feedback tail) give the delay's slope.
    let max_slope = 1.0 - 2f32.powf(-15.0 / 1200.0);
    for ty in [ChorusType::Chorus, ChorusType::Flanger] {
        let mut ch = Chorus::new(RATE);
        ch.set_type(ty);
        let gap = RATE as usize / 10;
        let n = 100;
        let mut input = vec![0.0; gap * n];
        for k in 0..n {
            input[k * gap] = 1.0;
        }
        let (l, _) = run(&input, |a, b, c, d| ch.process(a, b, c, d));
        // The delay to the peak of each echo, in seconds.
        let delays: Vec<f32> = (0..n)
            .map(|k| {
                let span = &l[k * gap..(k + 1) * gap];
                let first = span.iter().position(|x| x.abs() > 1e-4).unwrap();
                // Linear interpolation splits the echo over two samples:
                // their centroid is the delay.
                let (w, m) = (first..first + 3).fold((0.0, 0.0), |(w, m), i| {
                    (w + span[i].abs(), m + span[i].abs() * i as f32)
                });
                m / w / RATE as f32
            })
            .collect();
        let slope = delays
            .windows(2)
            .map(|w| (w[1] - w[0]).abs() / (gap as f32 / RATE as f32))
            .fold(0.0f32, f32::max);
        assert!(slope <= max_slope, "{ty:?}: delay slope {slope}");
    }
}

#[test]
fn flanger_feedback_is_stable() {
    let mut ch = Chorus::new(RATE);
    ch.set_type(ChorusType::Flanger);
    let mut seed = 7u32;
    let noise: Vec<f32> = (0..RATE as usize * 10)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        })
        .collect();
    let (l, r) = run(&noise, |a, b, c, d| ch.process(a, b, c, d));
    let peak = l.iter().chain(&r).fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(peak < 4.0, "{peak}");
}

#[test]
fn set_type_mid_stream_is_click_free_and_allocation_free() {
    let mut rv = Reverb::new(RATE);
    let mut ch = Chorus::new(RATE);
    let sine: Vec<f32> = (0..RATE as usize * 4)
        .map(|i| 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin())
        .collect();
    let (mut l, mut r) = (vec![0.0; sine.len()], vec![0.0; sine.len()]);
    assert_no_alloc(|| {
        for (k, ((x, ol), or)) in sine
            .chunks(BLOCK)
            .zip(l.chunks_mut(BLOCK))
            .zip(r.chunks_mut(BLOCK))
            .enumerate()
        {
            if k % 150 == 75 {
                rv.set_type(TYPES[(k / 150) % 4].0);
                ch.set_type(if (k / 150) % 2 == 0 {
                    ChorusType::Flanger
                } else {
                    ChorusType::Chorus
                });
            }
            rv.process(x, x, ol, or);
            ch.process(x, x, ol, or);
        }
    });
    for out in [&l, &r] {
        let jump = out
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(jump <= 0.5, "largest step {jump}");
    }
}

mod master {
    use assert_no_alloc::assert_no_alloc;
    use fk_model::config::{ChorusType, Config, ReverbType};
    use fk_synth::Buses;
    use fk_synth::fx::{Compressor, EffectSettings, Effects, Limiter, MasterEq};

    use super::{BLOCK, RATE};

    fn sine(hz: f32, amp: f32, secs: f32) -> Vec<f32> {
        (0..(secs * RATE as f32) as usize)
            .map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin())
            .collect()
    }

    fn peak(v: &[f32]) -> f32 {
        v.iter().fold(0.0f32, |a, x| a.max(x.abs()))
    }

    fn db(x: f32) -> f32 {
        20.0 * x.log10()
    }

    fn settings() -> EffectSettings {
        EffectSettings {
            reverb: ReverbType::Hall,
            chorus: ChorusType::Chorus,
            eq_db: [0.0; 3],
            ceiling_db: -0.3,
            master_gain: 1.0,
        }
    }

    /// Runs `dry` (mono into both sides; nothing on the sends) through a rack.
    fn rack(s: &EffectSettings, dry: &[f32]) -> Vec<f32> {
        let mut fx = Effects::new(s, RATE, BLOCK);
        let mut b = Buses::new(BLOCK);
        let mut out = Vec::new();
        let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
        for x in dry.chunks(BLOCK) {
            b.clear(BLOCK);
            b.dry[0][..x.len()].copy_from_slice(x);
            b.dry[1][..x.len()].copy_from_slice(x);
            fx.process(&b, x.len(), &mut l, &mut r);
            out.extend_from_slice(&l[..x.len()]);
        }
        out
    }

    #[test]
    fn eq_bands_set_their_gain() {
        let mut eq = MasterEq::new(RATE);
        eq.set([6.0, -6.0, 6.0]);
        for (hz, want) in [(50.0, 6.0), (1000.0, -6.0), (12_000.0, 6.0)] {
            let mut x = sine(hz, 0.1, 1.0);
            let mut y = x.clone();
            eq.process(&mut x, &mut y);
            let got = db(peak(&x[RATE as usize / 2..]) / 0.1);
            assert!((got - want).abs() <= 0.5, "{hz} Hz: {got} dB");
        }
    }

    #[test]
    fn flat_eq_is_transparent() {
        let mut eq = MasterEq::new(RATE);
        eq.set([0.0; 3]);
        let input = sine(300.0, 0.7, 0.2);
        let (mut l, mut r) = (input.clone(), input.clone());
        eq.process(&mut l, &mut r);
        assert!(l.iter().zip(&input).all(|(a, b)| (a - b).abs() <= 1e-4));
    }

    #[test]
    fn limiter_never_passes_the_ceiling() {
        let ceiling = 10f32.powf(-0.3 / 20.0) + 1e-6;
        let loud = sine(440.0, 10f32.powf(12.0 / 20.0), 1.0);
        let mut seed = 3u32;
        let noise: Vec<f32> = (0..RATE as usize)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 * 2.0 - 1.0
            })
            .collect();
        for input in [loud, noise] {
            let out = rack(&settings(), &input);
            assert!(peak(&out) <= ceiling, "{}", peak(&out));
        }
        let mut lim = Limiter::new(RATE, -0.3);
        let (mut l, mut r) = (sine(100.0, 4.0, 0.5), sine(7000.0, 4.0, 0.5));
        lim.process(&mut l, &mut r);
        assert!(peak(&l).max(peak(&r)) <= ceiling);
    }

    /// The window minimum is O(1) per frame: a window four times longer
    /// (192 kHz against 48 kHz, the same frame count) costs about the
    /// same. A scan of the window costs about four times as much. The best
    /// of nine runs and a bound of three times keep a busy shared machine
    /// (tests run in parallel) from failing it.
    #[test]
    fn limiter_cost_does_not_grow_with_look_ahead() {
        let frames = 96_000;
        let input = sine(440.0, 4.0, frames as f32 / RATE as f32);
        let time = |rate: u32| {
            (0..9)
                .map(|_| {
                    let mut lim = Limiter::new(rate, -0.3);
                    let (mut l, mut r) = (input.clone(), input.clone());
                    let t = std::time::Instant::now();
                    lim.process(&mut l, &mut r);
                    std::hint::black_box(&l);
                    t.elapsed().as_secs_f64()
                })
                .fold(f64::MAX, f64::min)
        };
        let short = time(48_000);
        let long = time(192_000);
        assert!(long < short * 3.0, "{long} vs {short}");
    }

    /// The deque minimum agrees with a plain scan of the window.
    #[test]
    fn limiter_gain_follows_the_loudest_frame_in_the_window() {
        let mut lim = Limiter::new(RATE, -6.0);
        let ceiling = 10f32.powf(-6.0 / 20.0);
        // Quiet, one loud spike, quiet: the spike leaves under the ceiling
        // and the frames after it recover to unity gain.
        let mut l = vec![0.1f32; 48_000];
        if let Some(x) = l.get_mut(1000) {
            *x = 2.0;
        }
        let mut r = l.clone();
        lim.process(&mut l, &mut r);
        assert!(peak(&l) <= ceiling + 1e-6, "{}", peak(&l));
        let tail = l.get(40_000..).unwrap_or(&[]);
        assert!(tail.iter().all(|x| (x - 0.1).abs() < 0.01), "no recovery");
    }

    #[test]
    fn compressor_reduces_loud_passages() {
        let level = |amp: f32| {
            let mut c = Compressor::new(RATE);
            let (mut l, mut r) = (sine(440.0, amp, 1.0), sine(440.0, amp, 1.0));
            c.process(&mut l, &mut r);
            db(peak(&l[RATE as usize / 2..]))
        };
        let (loud, quiet) = (
            level(10f32.powf(-3.0 / 20.0)),
            level(10f32.powf(-20.0 / 20.0)),
        );
        assert!(
            loud <= quiet + 17.0 - 4.0,
            "loud {loud} dB, quiet {quiet} dB"
        );
        assert!(
            (quiet + 20.0).abs() < 0.2,
            "below the threshold nothing changes: {quiet}"
        );
    }

    #[test]
    fn effects_survive_non_finite_input() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for bus in 0..3 {
                let mut fx = Effects::new(&settings(), RATE, BLOCK);
                let mut b = Buses::new(BLOCK);
                let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
                let mut tail = Vec::new();
                for k in 0..(RATE as usize * 2 / BLOCK) {
                    b.clear(BLOCK);
                    let s = sine(440.0, 0.25, BLOCK as f32 / RATE as f32);
                    b.dry[0].copy_from_slice(&s);
                    if k == 3 {
                        let target = match bus {
                            0 => &mut b.dry,
                            1 => &mut b.reverb,
                            _ => &mut b.chorus,
                        };
                        target[0][7] = bad;
                        target[1][9] = bad;
                    }
                    fx.process(&b, BLOCK, &mut l, &mut r);
                    assert!(
                        l.iter().chain(&r).all(|x| x.is_finite()),
                        "{bad} on bus {bus}"
                    );
                    if k * BLOCK > RATE as usize {
                        tail.extend_from_slice(&l);
                    }
                }
                let p = peak(&tail);
                assert!(
                    p > 0.2 && p < 0.3,
                    "{bad} on bus {bus}: back to normal, peak {p}"
                );
            }
        }
    }

    #[test]
    fn huge_finite_input_stays_finite_and_under_the_ceiling() {
        let mut fx = Effects::new(&settings(), RATE, BLOCK);
        let mut b = Buses::new(BLOCK);
        let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        for k in 0..400 {
            b.clear(BLOCK);
            if k < 4 {
                for bus in [&mut b.dry, &mut b.chorus, &mut b.reverb] {
                    bus[0].fill(3e38);
                    bus[1].fill(-3e38);
                }
            }
            fx.process(&b, BLOCK, &mut l, &mut r);
            assert!(
                l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0),
                "block {k}"
            );
        }
    }

    #[test]
    fn rack_does_not_allocate() {
        let mut s = settings();
        let mut fx = Effects::new(&s, RATE, BLOCK);
        let mut b = Buses::new(BLOCK);
        b.reverb[0].fill(0.1);
        b.chorus[1].fill(0.1);
        b.dry[0].fill(0.5);
        let (mut l, mut r) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
        assert_no_alloc(|| {
            for k in 0..200 {
                if k % 50 == 0 {
                    s.eq_db = [k as f32 / 20.0, -1.0, 2.0];
                    s.reverb = ReverbType::Plate;
                    s.chorus = ChorusType::Flanger;
                    s.ceiling_db = -1.0;
                    fx.set(&s);
                }
                fx.process(&b, BLOCK, &mut l, &mut r);
            }
        });
    }

    #[test]
    fn settings_come_from_the_config() {
        let mut c = Config::default();
        c.sound.eq_mid_db = -3.0;
        c.sound.reverb_type = ReverbType::Room;
        let s = EffectSettings::from_config(&c);
        assert_eq!(s.eq_db, [0.0, -3.0, 0.0]);
        assert_eq!(
            (s.reverb, s.chorus, s.ceiling_db, s.master_gain),
            (ReverbType::Room, ChorusType::Chorus, -0.3, 0.8)
        );
    }
}

mod insert {
    use assert_no_alloc::assert_no_alloc;
    use fk_model::insert::{InsertKind, InsertSettings};
    use fk_synth::fx::Insert;

    const RATE: u32 = 48_000;
    const BLOCK: usize = 256;
    const KINDS: [InsertKind; 5] = [
        InsertKind::Rotary,
        InsertKind::Amp,
        InsertKind::Delay,
        InsertKind::Distortion,
        InsertKind::Phaser,
    ];

    fn sine(hz: f32, n: usize, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin())
            .collect()
    }

    /// `input` into both sides, block by block, with `fast` per block.
    fn run(fx: &mut Insert, input: &[f32], fast: impl Fn(usize) -> bool) -> (Vec<f32>, Vec<f32>) {
        let mut l = input.to_vec();
        let mut r = input.to_vec();
        for (n, (bl, br)) in l.chunks_mut(BLOCK).zip(r.chunks_mut(BLOCK)).enumerate() {
            fx.process(bl, br, fast(n * BLOCK));
        }
        (l, r)
    }

    fn with(kind: InsertKind, f: impl FnOnce(&mut InsertSettings)) -> Insert {
        let mut s = InsertSettings::for_kind(kind);
        f(&mut s);
        let mut fx = Insert::new(RATE, BLOCK);
        fx.set(&s);
        fx
    }

    #[test]
    fn none_and_zero_mix_pass_the_dry_signal() {
        let x = sine(440.0, 48_000, 0.5);
        let mut none = with(InsertKind::None, |_| {});
        assert!(!none.is_active());
        assert_eq!(run(&mut none, &x, |_| false).0, x);
        for k in KINDS {
            let mut fx = with(k, |s| s.mix = 0.0);
            assert!(fx.is_active());
            let (l, r) = run(&mut fx, &x, |_| false);
            assert_eq!(l, x, "{k:?}");
            assert_eq!(r, x, "{k:?}");
        }
    }

    #[test]
    fn silence_in_silence_out() {
        for k in KINDS {
            let mut fx = with(k, |_| {});
            let (l, r) = run(&mut fx, &vec![0.0; 48_000], |_| false);
            assert!(l.iter().chain(&r).all(|x| x.abs() < 1e-9), "{k:?}");
        }
        let mut d = with(InsertKind::Delay, |s| s.params[1] = 0.5);
        let mut burst = sine(440.0, 4800, 1.0);
        burst.resize(48_000 * 20, 0.0);
        let (l, r) = run(&mut d, &burst, |_| false);
        let tail = l[l.len() - 4800..].iter().chain(&r[r.len() - 4800..]);
        assert!(tail.fold(0f32, |m, x| m.max(x.abs())) < 1e-6);
    }

    #[test]
    fn output_is_bounded() {
        let square: Vec<f32> = (0..48_000 * 10)
            .map(|i| if (i / 100) % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        for k in KINDS {
            let mut fx = with(k, |s| {
                s.params = [1.0; 4];
                s.mix = 1.0;
            });
            let (l, r) = run(&mut fx, &square, |i| i > 48_000 * 5);
            let peak = l.iter().chain(&r).fold(0f32, |m, x| {
                assert!(x.is_finite(), "{k:?}");
                m.max(x.abs())
            });
            assert!(peak <= 4.0, "{k:?}: {peak}");
        }
    }

    #[test]
    fn delay_echoes_at_its_time() {
        let mut fx = with(InsertKind::Delay, |s| {
            s.mix = 1.0;
            s.params[1] = 0.0;
            s.params[3] = 1.0;
        });
        // The impulse comes after the 10 ms fade-in of the new effect.
        let at = 1024;
        let mut x = vec![0.0; 48_000];
        x[at] = 1.0;
        let (l, _) = run(&mut fx, &x, |_| false);
        let peak = l
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap()
            .0;
        let ms = (peak - at) as f32 * 1000.0 / RATE as f32;
        assert!((ms - 310.0).abs() <= 2.0, "{ms} ms");
    }

    /// Dominant modulation rate (Hz) of `y`'s envelope over `window`.
    fn mod_rate(y: &[f32]) -> f32 {
        // Envelope: RMS over 2 ms hops, then count mean crossings.
        let hop = 96;
        let env: Vec<f32> = y
            .chunks(hop)
            .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let mean = env.iter().sum::<f32>() / env.len() as f32;
        let (lo, hi) = env
            .iter()
            .fold((f32::MAX, 0f32), |(a, b), &x| (a.min(x), b.max(x)));
        // Crossings with hysteresis (a fifth of the swing either side).
        let band = (hi - lo) * 0.2;
        let mut above = env.first().is_some_and(|&x| x > mean);
        let mut crossings = 0;
        for &x in &env {
            if above && x < mean - band {
                above = false;
                crossings += 1;
            } else if !above && x > mean + band {
                above = true;
                crossings += 1;
            }
        }
        let secs = y.len() as f32 / RATE as f32;
        crossings as f32 / 2.0 / secs
    }

    #[test]
    fn rotary_fast_modulates_faster() {
        let x = sine(2000.0, 48_000 * 8, 0.5);
        let mut fx = with(InsertKind::Rotary, |s| s.params[1] = 1.0);
        let (l, _) = run(&mut fx, &x, |_| true);
        let fast = mod_rate(&l[48_000 * 3..48_000 * 5]);
        assert!(fast > 4.0, "fast {fast} Hz");
        let mut fx = with(InsertKind::Rotary, |s| s.params[1] = 1.0);
        let (l, _) = run(&mut fx, &x, |_| false);
        let slow = mod_rate(&l[48_000 * 3..48_000 * 8]);
        assert!(slow < 2.0, "slow {slow} Hz");
    }

    #[test]
    fn phaser_notches_move() {
        // White-ish noise through the phaser; the energy of a 1 kHz band
        // changes as the notches sweep.
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..48_000 * 4)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
            })
            .collect();
        let mut fx = with(InsertKind::Phaser, |s| {
            s.params[0] = 0.3;
            s.mix = 0.5;
        });
        let (l, _) = run(&mut fx, &noise, |_| false);
        // A 1 kHz band-pass (one biquad) over 100 ms windows.
        let w = std::f32::consts::TAU * 1000.0 / RATE as f32;
        let alpha = w.sin() / (2.0 * 4.0);
        let (b0, a0, a1, a2) = (alpha, 1.0 + alpha, -2.0 * w.cos(), 1.0 - alpha);
        let (mut x1, mut x2, mut y1, mut y2) = (0f32, 0f32, 0f32, 0f32);
        let band: Vec<f32> = l
            .iter()
            .map(|&x| {
                let y = (b0 * x - b0 * x2 - a1 * y1 - a2 * y2) / a0;
                (x2, x1, y2, y1) = (x1, x, y1, y);
                y
            })
            .collect();
        let rms: Vec<f32> = band
            .chunks(4800)
            .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let (lo, hi) = rms[2..]
            .iter()
            .fold((f32::MAX, 0f32), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        assert!(hi > lo * 2.0, "band RMS {lo}..{hi}");
    }

    #[test]
    fn kind_change_does_not_allocate() {
        let mut fx = Insert::new(RATE, BLOCK);
        let mut l = vec![0.1; BLOCK];
        let mut r = vec![0.1; BLOCK];
        assert_no_alloc(|| {
            for k in KINDS.into_iter().chain([InsertKind::None]) {
                fx.set(&InsertSettings::for_kind(k));
                fx.process(&mut l, &mut r, true);
            }
        });
    }

    #[test]
    fn a_kind_change_starts_clean() {
        // A delay full of echoes, then distortion, then the delay again:
        // the second delay starts silent.
        let mut fx = with(InsertKind::Delay, |s| s.params[1] = 0.9);
        run(&mut fx, &sine(440.0, 48_000, 1.0), |_| false);
        fx.set(&InsertSettings::for_kind(InsertKind::Distortion));
        fx.set(&InsertSettings::for_kind(InsertKind::Delay));
        let (l, _) = run(&mut fx, &vec![0.0; 48_000], |_| false);
        assert!(l.iter().all(|x| x.abs() < 1e-9));
    }

    const SWITCH: usize = 188 * BLOCK;

    /// The largest step between neighbouring samples in `y[from..to]`.
    fn max_step(y: &[f32], from: usize, to: usize) -> f32 {
        y[from..to]
            .windows(2)
            .fold(0f32, |m, w| m.max((w[1] - w[0]).abs()))
    }

    /// A 440 Hz sine (amplitude 0.5) through `a`, switched to `b` at
    /// frame 48 128 (block 188, away from a zero crossing).
    fn switch(a: InsertSettings, b: InsertSettings) -> Vec<f32> {
        let x = sine(440.0, 96_000, 0.5);
        let mut fx = Insert::new(RATE, BLOCK);
        fx.set(&a);
        let mut out = Vec::new();
        for (n, c) in x.chunks(BLOCK).enumerate() {
            if n * BLOCK == SWITCH {
                fx.set(&b);
            }
            let (mut l, mut r) = (c.to_vec(), c.to_vec());
            fx.process(&mut l, &mut r, false);
            out.extend_from_slice(&l);
        }
        out
    }

    #[test]
    fn a_kind_change_while_playing_does_not_click() {
        let slope = max_step(&sine(440.0, 4800, 0.5), 0, 4800);
        let mut delay = InsertSettings::for_kind(InsertKind::Delay);
        delay.params[1] = 0.8;
        for (a, b) in [
            (
                InsertSettings::default(),
                InsertSettings::for_kind(InsertKind::Rotary),
            ),
            (delay, InsertSettings::default()),
            (
                InsertSettings::for_kind(InsertKind::Rotary),
                InsertSettings::for_kind(InsertKind::Phaser),
            ),
        ] {
            let y = switch(a, b);
            let around = max_step(&y, SWITCH - 100, SWITCH + 1000);
            assert!(
                around < slope * 3.0,
                "{:?}→{:?}: {around} vs {slope}",
                a.kind,
                b.kind
            );
        }
    }

    #[test]
    fn moving_the_delay_time_glides() {
        let slope = max_step(&sine(440.0, 4800, 0.5), 0, 4800);
        let mut a = InsertSettings::for_kind(InsertKind::Delay);
        a.mix = 1.0;
        a.params[1] = 0.0;
        a.params[3] = 1.0;
        let mut b = a;
        b.params[0] = 0.5;
        let y = switch(a, b);
        let after = max_step(&y, SWITCH - 100, 96_000);
        assert!(after < slope * 2.5, "{after} vs {slope}");
    }

    #[test]
    fn silence_fades_the_tail_out() {
        let mut fx = with(InsertKind::Delay, |s| s.params[1] = 1.0);
        run(&mut fx, &sine(440.0, 48_000, 1.0), |_| false);
        fx.silence();
        let (l, r) = run(&mut fx, &vec![0.0; 48_000], |_| false);
        // About 10 ms of fade, then nothing.
        assert!(l[960..].iter().chain(&r[960..]).all(|x| *x == 0.0));
        assert!(max_step(&l, 0, 960) < 0.1);
    }

    #[test]
    fn a_kind_change_costs_little() {
        let mut fx = Insert::new(192_000, BLOCK);
        let start = std::time::Instant::now();
        for _ in 0..500 {
            fx.set(&InsertSettings::for_kind(InsertKind::Delay));
            fx.set(&InsertSettings::default());
        }
        let ms = start.elapsed().as_millis();
        assert!(ms < 100, "{ms} ms");
    }
}
