//! The arpeggiator's steps (Phase 7 design §7.3, R60): one test per
//! pattern and option.

use assert_no_alloc::assert_no_alloc;
use fk_model::arpeggio::{Arp, ArpNote, ArpPattern, ArpRate, ArpSettings};

fn settings(pattern: ArpPattern) -> ArpSettings {
    ArpSettings {
        on: true,
        pattern,
        rate: ArpRate::Sixteenth,
        octaves: 1,
        gate: 50,
        swing: 0,
        latch: false,
        velocity: None,
    }
}

/// The note-ons of `steps` steps, as (step time, keys).
fn ons(arp: &mut Arp, s: &ArpSettings, steps: u32) -> Vec<(f64, Vec<u8>)> {
    let mut out: Vec<(f64, Vec<u8>)> = Vec::new();
    let mut at = 0.0;
    for _ in 0..steps {
        arp.advance(s, 1.0, &mut |t, n| {
            if let ArpNote::On { key, .. } = n {
                match out.last_mut() {
                    Some((when, keys)) if (*when - (at + t)).abs() < 1e-9 => keys.push(key),
                    _ => out.push((at + t, vec![key])),
                }
            }
        });
        at += 1.0;
    }
    out
}

fn keys(v: &[(f64, Vec<u8>)]) -> Vec<u8> {
    v.iter().flat_map(|(_, k)| k.iter().copied()).collect()
}

fn held(pattern: ArpPattern, octaves: u8, order: &[u8]) -> (Arp, ArpSettings) {
    let mut s = settings(pattern);
    s.octaves = octaves;
    let mut arp = Arp::new(16);
    for k in order {
        arp.press(*k, 100, &s);
    }
    (arp, s)
}

#[test]
fn r60_up_climbs_through_the_octaves() {
    let (mut arp, s) = held(ArpPattern::Up, 2, &[64, 60, 67]);
    let got = ons(&mut arp, &s, 7);
    assert_eq!(keys(&got), vec![60, 64, 67, 72, 76, 79, 60]);
    // One step apart, the first at once.
    let times: Vec<f64> = got.iter().map(|g| g.0).collect();
    assert_eq!(times, vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

#[test]
fn r60_down_up_down_and_down_up() {
    let (mut arp, s) = held(ArpPattern::Down, 1, &[60, 64, 67]);
    assert_eq!(keys(&ons(&mut arp, &s, 4)), vec![67, 64, 60, 67]);
    let (mut arp, s) = held(ArpPattern::UpDown, 1, &[60, 64, 67]);
    assert_eq!(keys(&ons(&mut arp, &s, 6)), vec![60, 64, 67, 64, 60, 64]);
    let (mut arp, s) = held(ArpPattern::DownUp, 1, &[60, 64, 67]);
    assert_eq!(keys(&ons(&mut arp, &s, 6)), vec![67, 64, 60, 64, 67, 64]);
    // One key: it repeats.
    let (mut arp, s) = held(ArpPattern::UpDown, 1, &[60]);
    assert_eq!(keys(&ons(&mut arp, &s, 3)), vec![60, 60, 60]);
}

#[test]
fn r60_as_played_keeps_the_order_of_the_keys() {
    let (mut arp, s) = held(ArpPattern::AsPlayed, 2, &[67, 60, 64]);
    assert_eq!(keys(&ons(&mut arp, &s, 6)), vec![67, 60, 64, 79, 72, 76]);
}

#[test]
fn r60_random_plays_only_held_notes_and_varies() {
    let (mut arp, s) = held(ArpPattern::Random, 2, &[60, 64, 67]);
    let got = keys(&ons(&mut arp, &s, 64));
    assert!(got.iter().all(|k| [60, 64, 67, 72, 76, 79].contains(k)));
    let mut distinct = got.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert!(distinct.len() >= 4, "{distinct:?}");
}

#[test]
fn r60_chord_repeats_every_note_an_octave_at_a_time() {
    let (mut arp, s) = held(ArpPattern::Chord, 2, &[60, 64, 67]);
    let got = ons(&mut arp, &s, 3);
    let mut chords: Vec<Vec<u8>> = got.into_iter().map(|g| g.1).collect();
    for c in &mut chords {
        c.sort_unstable();
    }
    assert_eq!(
        chords,
        vec![vec![60, 64, 67], vec![72, 76, 79], vec![60, 64, 67]]
    );
}

#[test]
fn r60_rates_count_steps_to_the_quarter() {
    let expect = [
        (ArpRate::Quarter, 1.0),
        (ArpRate::QuarterTriplet, 1.5),
        (ArpRate::Eighth, 2.0),
        (ArpRate::EighthTriplet, 3.0),
        (ArpRate::Sixteenth, 4.0),
        (ArpRate::SixteenthTriplet, 6.0),
        (ArpRate::ThirtySecond, 8.0),
        (ArpRate::ThirtySecondTriplet, 12.0),
    ];
    for (r, n) in expect {
        assert_eq!(r.steps_per_quarter(), n, "{r:?}");
    }
}

/// Every event of `steps` steps, as (time, note).
fn events(arp: &mut Arp, s: &ArpSettings, steps: u32, dt: f64) -> Vec<(f64, ArpNote)> {
    let mut out = Vec::new();
    let mut at = 0.0;
    let passes = (f64::from(steps) / dt).round() as u32;
    for _ in 0..passes {
        arp.advance(s, dt, &mut |t, n| out.push((at + t, n)));
        at += dt;
    }
    out
}

#[test]
fn r60_gate_sets_how_long_each_note_lasts() {
    let (mut arp, mut s) = held(ArpPattern::Up, 1, &[60, 64]);
    s.gate = 25;
    let ev = events(&mut arp, &s, 2, 0.125);
    let times: Vec<(f64, bool)> = ev
        .iter()
        .map(|(t, n)| (*t, matches!(n, ArpNote::On { .. })))
        .collect();
    assert_eq!(
        times,
        vec![(0.0, true), (0.25, false), (1.0, true), (1.25, false)]
    );
}

#[test]
fn r60_swing_delays_every_second_step() {
    let (mut arp, mut s) = held(ArpPattern::Up, 1, &[60, 64]);
    s.swing = 50;
    let got = ons(&mut arp, &s, 4);
    let times: Vec<f64> = got.iter().map(|g| g.0).collect();
    assert_eq!(times, vec![0.0, 1.5, 2.0, 3.5]);
}

#[test]
fn r60_without_latch_releasing_every_key_stops_the_pattern() {
    let (mut arp, mut s) = held(ArpPattern::Up, 1, &[60, 64]);
    // Full gate: the first note still sounds when the keys go up.
    s.gate = 100;
    let mut first = ons(&mut arp, &s, 1);
    arp.release(60, &s);
    arp.release(64, &s);
    let ev = events(&mut arp, &s, 4, 0.25);
    // The note sounding ends; nothing new starts.
    assert!(ev.iter().all(|(_, n)| matches!(n, ArpNote::Off { .. })));
    assert_eq!(ev.len(), 1);
    // A new key starts a new pattern at once.
    arp.press(67, 90, &s);
    first.clear();
    let got = ons(&mut arp, &s, 2);
    assert_eq!(got, vec![(0.0, vec![67]), (1.0, vec![67])]);
}

#[test]
fn r60_latch_keeps_playing_until_new_keys() {
    let (mut arp, mut s) = held(ArpPattern::Up, 1, &[60, 64]);
    s.latch = true;
    arp.release(60, &s);
    arp.release(64, &s);
    assert_eq!(keys(&ons(&mut arp, &s, 3)), vec![60, 64, 60]);
    // New keys after all were let go replace the latched ones...
    arp.press(70, 100, &s);
    arp.press(72, 100, &s);
    let got = keys(&ons(&mut arp, &s, 3));
    assert!(got.iter().all(|k| [70, 72].contains(k)), "{got:?}");
    // ...and a key added while others are held joins them.
    arp.press(74, 100, &s);
    let got = keys(&ons(&mut arp, &s, 3));
    assert!(got.contains(&74), "{got:?}");
    // Latch switched off: keys not held go.
    s.latch = false;
    arp.release(70, &s);
    arp.unlatch(&s);
    let got = keys(&ons(&mut arp, &s, 4));
    assert!(got.iter().all(|k| [72, 74].contains(k)), "{got:?}");
}

#[test]
fn r60_velocity_as_played_or_fixed() {
    let mut s = settings(ArpPattern::Up);
    let mut arp = Arp::new(16);
    arp.press(60, 30, &s);
    arp.press(64, 110, &s);
    let mut vels = Vec::new();
    for _ in 0..2 {
        arp.advance(&s, 1.0, &mut |_, n| {
            if let ArpNote::On { vel, .. } = n {
                vels.push(vel);
            }
        });
    }
    assert_eq!(vels, vec![30, 110]);
    s.velocity = Some(77);
    vels.clear();
    arp.advance(&s, 1.0, &mut |_, n| {
        if let ArpNote::On { vel, .. } = n {
            vels.push(vel);
        }
    });
    assert_eq!(vels, vec![77]);
}

#[test]
fn r60_the_held_set_never_grows_past_its_size_and_high_notes_are_skipped() {
    let s = settings(ArpPattern::Up);
    let mut arp = Arp::new(4);
    for k in [60, 62, 64, 65, 67, 69] {
        arp.press(k, 100, &s);
    }
    assert_eq!(keys(&ons(&mut arp, &s, 5)), vec![60, 62, 64, 65, 60]);
    let mut high = settings(ArpPattern::Up);
    high.octaves = 2;
    let mut arp = Arp::new(4);
    arp.press(120, 100, &high);
    // 132 is off the keyboard: its step is silent.
    assert_eq!(keys(&ons(&mut arp, &high, 3)), vec![120, 120]);
}

#[test]
fn r60_stop_ends_what_sounds_and_forgets_the_keys() {
    let (mut arp, mut s) = held(ArpPattern::Chord, 1, &[60, 64]);
    s.latch = true;
    s.gate = 100;
    ons(&mut arp, &s, 1);
    let mut offs = Vec::new();
    arp.stop(&mut |n| offs.push(n));
    offs.sort_by_key(|n| match n {
        ArpNote::On { key, .. } | ArpNote::Off { key } => *key,
    });
    assert_eq!(
        offs,
        vec![ArpNote::Off { key: 60 }, ArpNote::Off { key: 64 }]
    );
    assert!(arp.is_idle());
    assert!(ons(&mut arp, &s, 2).is_empty());
}

#[test]
fn r60_stepping_never_allocates() {
    let mut s = settings(ArpPattern::Random);
    s.octaves = 4;
    let mut arp = Arp::new(16);
    let mut n = 0;
    assert_no_alloc(|| {
        for k in 40..56 {
            arp.press(k, 90, &s);
        }
        for p in [
            ArpPattern::Up,
            ArpPattern::UpDown,
            ArpPattern::Random,
            ArpPattern::Chord,
        ] {
            s.pattern = p;
            arp.advance(&s, 37.3, &mut |_, _| n += 1);
        }
        for k in 40..56 {
            arp.release(k, &s);
        }
        arp.stop(&mut |_| n += 1);
    });
    assert!(n > 0);
}

#[test]
fn r60_a_huge_advance_plays_a_bounded_number_of_steps_then_goes_on() {
    let (mut arp, s) = held(ArpPattern::Up, 1, &[60, 64]);
    let mut n = 0;
    arp.advance(&s, 1.0e9, &mut |_, _| n += 1);
    assert!(
        n <= 2 * fk_model::arpeggio::MAX_STEPS_PER_CALL as usize + 2,
        "{n}"
    );
    // It keeps stepping normally afterwards.
    let got = ons(&mut arp, &s, 2);
    assert_eq!(got.len(), 2, "{got:?}");
}
