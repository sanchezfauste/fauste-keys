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
        (ChorusType::Chorus, 15.0f32, 5.0f32),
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
