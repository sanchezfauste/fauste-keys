//! Engraving (Phase 7 design §7.2, R55–R56): one test per rule.

use fk_model::config::Quantum;
use fk_model::score::{
    Accidental, Base, Score, ScoreInput, ScoreNote, Staves, Symbol, engrave, estimate_key,
    melody_channel,
};

const Q: u64 = 480;

fn n(start: u64, len: u64, key: u8) -> ScoreNote {
    ScoreNote {
        start,
        end: start + len,
        key,
    }
}

fn score(notes: &[ScoreNote], meters: &[(u64, u8, u8)], keys: &[(u64, i8)], length: u64) -> Score {
    engrave(&ScoreInput {
        notes,
        ticks_per_quarter: Q as u32,
        meters,
        keys,
        quantum: Quantum::Sixteenth,
        length,
        staves: None,
        max_bars: 10_000,
    })
}

/// The notes (not rests) of a staff, as (at, units, keys).
fn notes(syms: &[Symbol]) -> Vec<(u32, u32, Vec<u8>)> {
    syms.iter()
        .filter(|s| !s.heads.is_empty())
        .map(|s| (s.at, s.value.units, s.heads.iter().map(|h| h.key).collect()))
        .collect()
}

#[test]
fn r55_quarter_notes_sit_on_the_beats_of_a_treble_staff() {
    let s = score(
        &[n(0, Q, 60), n(Q, Q, 62), n(2 * Q, Q, 64), n(3 * Q, Q, 65)],
        &[(0, 4, 4)],
        &[(0, 0)],
        4 * Q,
    );
    assert_eq!(s.staves, Staves::Treble);
    assert_eq!(s.bars.len(), 1);
    let bar = &s.bars[0];
    assert_eq!(bar.length, 96);
    assert_eq!(
        notes(&bar.treble),
        vec![
            (0, 24, vec![60]),
            (24, 24, vec![62]),
            (48, 24, vec![64]),
            (72, 24, vec![65])
        ]
    );
    assert!(bar.treble.iter().all(|s| s.value.base == Base::Quarter));
    // Middle C is two steps under the bottom line (E), F one above it.
    assert_eq!(bar.treble[0].heads[0].step, -2);
    assert_eq!(bar.treble[3].heads[0].step, 1);
}

#[test]
fn r55_late_and_early_notes_snap_to_sixteenths() {
    let s = score(
        &[
            n(10, Q - 20, 67),
            n(Q - 15, Q, 69),
            n(2 * Q + 125, Q / 4, 71),
        ],
        &[(0, 4, 4)],
        &[(0, 0)],
        4 * Q,
    );
    let got: Vec<u32> = notes(&s.bars[0].treble).iter().map(|n| n.0).collect();
    assert_eq!(got, vec![0, 24, 54]);
}

#[test]
fn r55_three_notes_in_a_beat_are_eighth_note_triplets() {
    let s = score(
        &[n(0, 160, 72), n(160, 160, 74), n(320, 160, 76)],
        &[(0, 4, 4)],
        &[(0, 0)],
        4 * Q,
    );
    let t = &s.bars[0].treble;
    let ns: Vec<&Symbol> = t.iter().filter(|s| !s.heads.is_empty()).collect();
    assert_eq!(ns.len(), 3);
    assert!(
        ns.iter()
            .all(|s| s.value.triplet && s.value.base == Base::Eighth)
    );
    assert_eq!(ns.iter().map(|s| s.at).collect::<Vec<_>>(), vec![0, 8, 16]);
}

#[test]
fn r55_a_note_over_the_bar_line_is_tied_into_the_next_bar() {
    let s = score(&[n(3 * Q, 2 * Q, 67)], &[(0, 4, 4)], &[(0, 0)], 8 * Q);
    assert_eq!(s.bars.len(), 2);
    let a = s.bars[0].treble.last().unwrap();
    assert_eq!((a.at, a.value.units, a.tie), (72, 24, true));
    let b = &s.bars[1].treble[0];
    assert_eq!(
        (b.at, b.value.units, b.tie, b.heads[0].key),
        (0, 24, false, 67)
    );
}

#[test]
fn r55_an_offbeat_note_is_split_on_its_beats_and_tied() {
    // A quarter starting on the second sixteenth.
    let s = score(&[n(Q / 4, Q, 67)], &[(0, 4, 4)], &[(0, 0)], 4 * Q);
    let ns: Vec<&Symbol> = s.bars[0]
        .treble
        .iter()
        .filter(|s| !s.heads.is_empty())
        .collect();
    let parts: Vec<(u32, u32, bool)> = ns.iter().map(|s| (s.at, s.value.units, s.tie)).collect();
    assert_eq!(parts, vec![(6, 6, true), (12, 12, true), (24, 6, false)]);
}

#[test]
fn r55_rests_fill_the_bar_and_an_empty_bar_is_one_rest() {
    let s = score(&[n(0, Q, 60)], &[(0, 4, 4)], &[(0, 0)], 8 * Q);
    let rests: Vec<(u32, u32)> = s.bars[0]
        .treble
        .iter()
        .filter(|s| s.heads.is_empty())
        .map(|s| (s.at, s.value.units))
        .collect();
    assert_eq!(rests, vec![(24, 24), (48, 48)]);
    assert_eq!(s.bars[1].treble.len(), 1);
    assert!(s.bars[1].treble[0].heads.is_empty());
    assert_eq!(s.bars[1].treble[0].value.units, 96);
}

#[test]
fn r55_the_staff_follows_the_range() {
    let low = score(&[n(0, Q, 40), n(Q, Q, 52)], &[(0, 4, 4)], &[(0, 0)], 4 * Q);
    assert_eq!(low.staves, Staves::Bass);
    // G2 sits on the bass staff's bottom line; E2 is two steps under it.
    assert_eq!(low.bars[0].bass[0].heads[0].step, -2);
    let wide = score(&[n(0, Q, 40), n(0, Q, 76)], &[(0, 4, 4)], &[(0, 0)], 4 * Q);
    assert_eq!(wide.staves, Staves::Grand);
    assert_eq!(notes(&wide.bars[0].treble)[0].2, vec![76]);
    assert_eq!(notes(&wide.bars[0].bass)[0].2, vec![40]);
}

#[test]
fn r55_accidentals_follow_the_key_and_last_the_bar() {
    // F major: B flat needs no sign; B natural does, once per bar.
    let s = score(
        &[n(0, Q, 70), n(Q, Q, 71), n(2 * Q, Q, 71), n(4 * Q, Q, 71)],
        &[(0, 4, 4)],
        &[(0, -1)],
        8 * Q,
    );
    let acc = |b: usize, i: usize| {
        s.bars[b]
            .treble
            .iter()
            .filter(|s| !s.heads.is_empty())
            .nth(i)
            .unwrap()
            .heads[0]
            .accidental
    };
    assert_eq!(acc(0, 0), None);
    assert_eq!(acc(0, 1), Some(Accidental::Natural));
    assert_eq!(acc(0, 2), None);
    assert_eq!(acc(1, 0), Some(Accidental::Natural));
    // E flat major spells a black key with flats; C major with sharps.
    let flat = score(&[n(0, Q, 61)], &[(0, 4, 4)], &[(0, -3)], 4 * Q);
    let h = flat.bars[0].treble[0].heads[0];
    assert_eq!((h.accidental, h.step), (Some(Accidental::Flat), -1));
    let sharp = score(&[n(0, Q, 61)], &[(0, 4, 4)], &[(0, 0)], 4 * Q);
    let h = sharp.bars[0].treble[0].heads[0];
    assert_eq!((h.accidental, h.step), (Some(Accidental::Sharp), -2));
}

#[test]
fn r55_eighths_are_beamed_by_beat_and_compound_meters_by_dotted_beat() {
    let even: Vec<ScoreNote> = (0..8).map(|i| n(i * Q / 2, Q / 2, 67)).collect();
    let s = score(&even, &[(0, 4, 4)], &[(0, 0)], 4 * Q);
    let beams: Vec<Option<u16>> = s.bars[0].treble.iter().map(|s| s.beam).collect();
    assert_eq!(beams.iter().flatten().count(), 8);
    assert_eq!(beams[0], beams[1]);
    assert_ne!(beams[1], beams[2]);
    let six: Vec<ScoreNote> = (0..6).map(|i| n(i * Q / 2, Q / 2, 67)).collect();
    let s = score(&six, &[(0, 6, 8)], &[(0, 0)], 3 * Q);
    let beams: Vec<Option<u16>> = s.bars[0].treble.iter().map(|s| s.beam).collect();
    assert_eq!(beams[0], beams[2]);
    assert_ne!(beams[2], beams[3]);
    assert_eq!(beams[3], beams[5]);
    // A lone eighth keeps its flag.
    let lone = score(&[n(0, Q / 2, 67)], &[(0, 4, 4)], &[(0, 0)], 4 * Q);
    assert_eq!(lone.bars[0].treble[0].beam, None);
}

#[test]
fn r55_one_voice_per_staff_chords_join_and_overlaps_are_cut() {
    let s = score(
        &[n(0, Q, 60), n(0, Q, 64), n(Q, 2 * Q, 67), n(2 * Q, Q, 69)],
        &[(0, 4, 4)],
        &[(0, 0)],
        4 * Q,
    );
    assert_eq!(
        notes(&s.bars[0].treble),
        vec![
            (0, 24, vec![60, 64]),
            (24, 24, vec![67]),
            (48, 24, vec![69])
        ]
    );
}

#[test]
fn r55_meter_changes_set_the_bars() {
    let s = score(
        &[n(0, Q, 60)],
        &[(0, 4, 4), (4 * Q, 3, 4)],
        &[(0, 0)],
        7 * Q,
    );
    assert_eq!(s.bars.len(), 2);
    assert_eq!(
        (s.bars[1].meter, s.bars[1].length, s.bars[1].start),
        ((3, 4), 72, 4 * Q)
    );
}

#[test]
fn r55_a_key_is_estimated_when_the_song_gives_none() {
    let g_major: Vec<ScoreNote> = [67, 69, 71, 72, 74, 76, 78, 79, 74, 71, 67]
        .iter()
        .enumerate()
        .map(|(i, k)| n(i as u64 * Q, Q, *k))
        .collect();
    assert_eq!(estimate_key(&g_major), 1);
    assert_eq!(estimate_key(&[]), 0);
    let s = score(&g_major, &[(0, 4, 4)], &[], 12 * Q);
    assert!(s.bars.iter().all(|b| b.fifths == 1));
}

#[test]
fn r56_the_melody_is_the_hint_else_the_highest_busy_channel() {
    let high: Vec<ScoreNote> = (0..8).map(|i| n(i * 4 * Q, Q, 76)).collect();
    let low: Vec<ScoreNote> = (0..8).map(|i| n(i * 4 * Q, Q, 48)).collect();
    let once: Vec<ScoreNote> = vec![n(0, Q, 96)];
    let drums: Vec<ScoreNote> = (0..8).map(|i| n(i * 4 * Q, Q, 99)).collect();
    let bar_of = |t: u64| (t / (4 * Q)) as u32;
    let channels: Vec<(u8, &[ScoreNote])> = vec![(0, &low), (1, &high), (2, &once), (9, &drums)];
    assert_eq!(melody_channel(&channels, None, 8, bar_of), Some(1));
    assert_eq!(melody_channel(&channels, Some(0), 8, bar_of), Some(0));
    // A hint without notes is passed over.
    assert_eq!(melody_channel(&channels, Some(5), 8, bar_of), Some(1));
    assert_eq!(melody_channel(&[], None, 8, bar_of), None);
}

#[test]
fn r55_odd_input_still_engraves() {
    // No notes: one empty bar.
    let s = score(&[], &[], &[], 0);
    assert_eq!(s.bars.len(), 1);
    assert_eq!(s.bars[0].meter, (4, 4));
    // A zero time base and notes past the length.
    let s = engrave(&ScoreInput {
        notes: &[n(0, 5, 60), n(9, 3, 127), n(2, 1, 0)],
        ticks_per_quarter: 0,
        meters: &[(0, 0, 3), (u64::MAX, 4, 4)],
        keys: &[(0, 100)],
        quantum: Quantum::ThirtySecond,
        length: 0,
        staves: None,
        max_bars: 10_000,
    });
    assert!(!s.bars.is_empty());
    assert!(s.bars.iter().all(|b| (-7..=7).contains(&b.fifths)));
    for b in &s.bars {
        for staff in [&b.treble, &b.bass] {
            if !staff.is_empty() {
                let total: u32 = staff
                    .iter()
                    .filter(|s| s.at < b.length)
                    .map(|s| s.value.units)
                    .sum();
                assert_eq!(total, b.length);
            }
        }
    }
}

#[test]
fn r55_seven_sharps_and_seven_flats_spell_white_keys() {
    // C sharp major writes C (key 60) as B sharp, on the B under it; C
    // flat major writes B
    // (key 71) as C flat, on the C above it. Neither needs a sign.
    let s = score(&[n(0, Q, 60)], &[(0, 4, 4)], &[(0, 7)], 4 * Q);
    let h = s.bars[0].treble[0].heads[0];
    assert_eq!((h.step, h.accidental), (-3, None));
    let s = score(&[n(0, Q, 71)], &[(0, 4, 4)], &[(0, -7)], 4 * Q);
    let h = s.bars[0].treble[0].heads[0];
    assert_eq!((h.step, h.accidental), (5, None));
}

#[test]
fn r55_every_bar_adds_up_over_a_long_busy_channel() {
    // Ten thousand notes of uneven, overlapping lengths over 3/4 and 7/8.
    let notes: Vec<ScoreNote> = (0..10_000u64)
        .map(|i| {
            n(
                i * 97 + (i % 7) * 13,
                50 + (i % 11) * 61,
                36 + (i * 7 % 60) as u8,
            )
        })
        .collect();
    let s = score(&notes, &[(0, 3, 4), (200 * Q, 7, 8)], &[(0, 2)], 0);
    assert_eq!(s.staves, Staves::Grand);
    for b in &s.bars {
        for staff in [&b.treble, &b.bass] {
            let mut at = 0;
            for sym in staff {
                assert_eq!(sym.at, at, "bar at {}", b.start);
                at += sym.value.units;
            }
            assert_eq!(at, b.length, "bar at {}", b.start);
        }
    }
}

#[test]
fn r58_the_live_staff_is_always_grand_and_split_at_middle_c() {
    let s = engrave(&ScoreInput {
        notes: &[n(0, Q, 72), n(Q, Q, 59)],
        ticks_per_quarter: Q as u32,
        meters: &[],
        keys: &[(0, 0)],
        quantum: Quantum::Sixteenth,
        length: 4 * Q,
        staves: Some(Staves::Grand),
        max_bars: 10_000,
    });
    assert_eq!(s.staves, Staves::Grand);
    assert_eq!(notes(&s.bars[0].treble), vec![(0, 24, vec![72])]);
    assert_eq!(notes(&s.bars[0].bass), vec![(24, 24, vec![59])]);
}

#[test]
fn r55_a_huge_song_length_is_cut_at_the_bar_limit() {
    // One tick per quarter and a note far away: billions of bars.
    let notes = [n(0, 1, 60), n(6_000_000_000, 1, 62)];
    let s = engrave(&ScoreInput {
        notes: &notes,
        ticks_per_quarter: 1,
        meters: &[(0, 4, 4)],
        keys: &[(0, 0)],
        quantum: Quantum::Sixteenth,
        length: u64::MAX,
        staves: None,
        max_bars: 1000,
    });
    assert_eq!(s.bars.len(), 1000);
    assert!(s.truncated);
    assert!(!score(&[n(0, Q, 60)], &[(0, 4, 4)], &[(0, 0)], 4 * Q).truncated);
}

#[test]
fn r55_many_meter_changes_engrave_in_linear_time() {
    // A meter change on every bar line.
    let meters: Vec<(u64, u8, u8)> = (0..100_000u64).map(|i| (i * 3 * Q, 3, 4)).collect();
    let t = std::time::Instant::now();
    let s = engrave(&ScoreInput {
        notes: &[n(0, Q, 60)],
        ticks_per_quarter: Q as u32,
        meters: &meters,
        keys: &[(0, 0)],
        quantum: Quantum::Sixteenth,
        length: 100_000 * 3 * Q,
        staves: None,
        max_bars: 100_000,
    });
    assert_eq!(s.bars.len(), 100_000);
    assert!(
        t.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        t.elapsed()
    );
}

#[test]
fn r55_short_notes_keep_the_grid_of_their_beat() {
    // Staccato eighths under the eighth quantum: plain eighths and rests.
    let notes: Vec<ScoreNote> = (0..8).map(|i| n(i * Q / 2, 40, 67)).collect();
    let s = engrave(&ScoreInput {
        notes: &notes,
        ticks_per_quarter: Q as u32,
        meters: &[(0, 4, 4)],
        keys: &[(0, 0)],
        quantum: Quantum::Eighth,
        length: 4 * Q,
        staves: None,
        max_bars: 10_000,
    });
    for sym in &s.bars[0].treble {
        assert!(!sym.value.triplet, "{sym:?}");
        assert_eq!(sym.at % 12, 0, "{sym:?}");
    }
}

#[test]
fn r55_a_tie_carries_its_accidental_to_the_tied_note_only() {
    // F sharp tied over the bar line, then struck again in that bar.
    let s = score(
        &[n(3 * Q, 2 * Q, 66), n(6 * Q, Q, 66)],
        &[(0, 4, 4)],
        &[(0, 0)],
        8 * Q,
    );
    let heads: Vec<_> = s.bars[1]
        .treble
        .iter()
        .filter(|s| !s.heads.is_empty())
        .map(|s| s.heads[0].accidental)
        .collect();
    assert_eq!(heads, vec![None, Some(Accidental::Sharp)]);
}
