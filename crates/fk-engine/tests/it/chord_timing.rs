//! Chord changes in time (R81–R83): what the bass plays when the hand lands
//! before, on and after the beat.
#![allow(clippy::unwrap_used)]

use assert_no_alloc::assert_no_alloc;
use fk_engine::{ACCOMPANIMENT, InputEvent, Render, RenderCommand, RenderHandle};
use fk_midi::MidiMessage;
use fk_model::chord::{Chord, ChordType};
use fk_model::config::ChordMode;
use fk_model::note::PitchClass;
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;
use fk_model::transpose::Rtr;

use crate::support::{BAR, BLOCK, RHYTHM, TPQ, note, routed, send, settings};

const MAIN: Section = Section::Main(Variation::A);
const BASS: u8 = 10;
const BEAT: i64 = 24_000;
/// Frames in a millisecond.
const MS: i64 = 48;

struct Take {
    r: Render,
    h: RenderHandle,
    /// Frames played since the style started.
    now: i64,
}

fn play(r: &mut Render, frames: i64) {
    use fk_backends::AudioCallback;
    let mut buf = [0.0f32; 2 * BLOCK];
    let mut left = frames as usize;
    while left > 0 {
        let n = left.min(BLOCK);
        assert_no_alloc(|| r.process(&mut buf[..2 * n], n, 2));
        left -= n;
    }
}

impl Take {
    /// A bass C of `length` ticks and a drum on every beat, on C major.
    fn new(mode: ChordMode, rtr: Rtr, length: u32) -> Take {
        let mut s = settings();
        s.arranger.chord_mode = mode;
        let (r, h) = Render::new(&s);
        let mut t = Take { r, h, now: 0 };
        let events = (0..4)
            .flat_map(|b| {
                let mut e = note(BASS, 36, b * TPQ, length).to_vec();
                e.extend(note(RHYTHM, 40, b * TPQ, 60));
                e
            })
            .collect();
        let style = routed(vec![], vec![(MAIN, BAR, events)], |c| {
            for rules in c.iter_mut().flatten() {
                for n in &mut rules.rules {
                    n.rtr = rtr;
                }
            }
        });
        send(&mut t.h, RenderCommand::LoadStyle(style));
        send(
            &mut t.h,
            RenderCommand::Transport(Request::SetSyncStart(false)),
        );
        for k in [36, 40, 43] {
            t.key(k, true);
        }
        play(&mut t.r, 100 * MS);
        for k in [36, 40, 43] {
            t.key(k, false);
        }
        play(&mut t.r, BLOCK as i64);
        send(&mut t.h, RenderCommand::Transport(Request::StartStop));
        t
    }

    fn key(&mut self, key: u8, on: bool) {
        let vel = if on { 100 } else { 0 };
        let e = InputEvent {
            message: MidiMessage::NoteOn { ch: 0, key, vel },
            arrival_us: 0,
        };
        assert!(self.h.input.push(e).is_ok());
    }

    /// Plays up to `frame`.
    fn to(&mut self, frame: i64) {
        // The log keeps the last events only: enough for one beat.
        play(&mut self.r, frame - self.now);
        self.now = frame;
    }

    /// Strikes `keys` 8 ms apart from `ms` after beat 2, and plays to a
    /// little before beat 3.
    fn strike(&mut self, ms: i64, keys: &[u8]) {
        self.strike_until(ms, keys, 2 * BEAT - 10 * MS);
    }

    fn strike_until(&mut self, ms: i64, keys: &[u8], until: i64) {
        self.to(BEAT + (ms - 1).min(-150) * MS);
        self.r.clear_event_log();
        for (i, k) in keys.iter().enumerate() {
            self.to(BEAT + (ms + 8 * i as i64) * MS);
            self.key(*k, true);
        }
        self.to(until);
    }

    /// The notes of `ch` since the strike: key and milliseconds from
    /// beat 2, note-offs as negative keys, a bend as key + 1000.
    fn heard(&self, ch: u8) -> Vec<(i32, i64)> {
        let log = self.r.event_log();
        let start = self.start();
        log.iter()
            .filter(|e| usize::from(e.group) == ACCOMPANIMENT)
            .filter_map(|e| {
                let ms = (e.frame as i64 - start - BEAT).div_euclid(MS);
                match e.msg {
                    _ if e.shifted_to.is_some() => e.shifted_to.map(|k| (1000 + i32::from(k), ms)),
                    MidiMessage::NoteOn { ch: c, key, vel } if c == ch && vel > 0 => {
                        Some((i32::from(key), ms))
                    }
                    MidiMessage::NoteOff { ch: c, key, .. }
                    | MidiMessage::NoteOn { ch: c, key, .. }
                        if c == ch =>
                    {
                        Some((-i32::from(key), ms))
                    }
                    _ => None,
                }
            })
            .collect()
    }

    /// The frame the style started on.
    fn start(&self) -> i64 {
        100 * MS + BLOCK as i64
    }
}

/// The bass's attacks and bends about beat 2.
fn attacks(t: &Take) -> Vec<(i32, i64)> {
    t.heard(BASS).into_iter().filter(|(k, _)| *k > 0).collect()
}

fn near(got: &[(i32, i64)], want: &[(i32, i64)]) -> bool {
    got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| g.0 == w.0 && (g.1 - w.1).abs() <= 3)
}

const F: [u8; 3] = [41, 45, 48];

#[test]
fn a_triad_ahead_of_the_beat_or_on_it_sounds_right_from_its_attack() {
    for rtr in [Rtr::PitchShift, Rtr::Retrigger, Rtr::Stop] {
        for (ms, want) in [(-80, 0), (-30, 0), (-8, 8), (-1, 15)] {
            let mut t = Take::new(ChordMode::SingleFinger, rtr, 400);
            t.strike(ms, &F);
            let got = attacks(&t);
            assert!(near(&got, &[(41, want)]), "{rtr:?} {ms}: {got:?}");
            assert!(
                near(&t.heard(RHYTHM)[..1], &[(40, 0)]),
                "the drums keep time"
            );
        }
    }
}

#[test]
fn r82_a_one_finger_chord_waits_for_its_reading() {
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike(-1, &[41]);
    let got = attacks(&t);
    assert!(near(&got, &[(41, 49)]), "{got:?}");
    // F minor in two keys: read a window after the second.
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike(-1, &[41, 39]);
    let got = attacks(&t);
    assert!(near(&got, &[(41, 57)]), "{got:?}");
    // Keys that keep coming do not put the note off for ever.
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike(-10, &[41, 42, 43, 44, 46, 47, 48, 49, 50, 51]);
    let first = attacks(&t)[0].1;
    assert!((98..=104).contains(&first), "{first}");
}

#[test]
fn r82_striking_the_sounding_chord_again_delays_nothing() {
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike(-5, &[36]);
    let got = attacks(&t);
    assert!(near(&got, &[(36, 0)]), "{got:?}");
}

#[test]
fn r82_a_melody_over_the_whole_keyboard_delays_nothing() {
    let mut t = Take::new(ChordMode::FullKeyboard, Rtr::PitchShift, 400);
    t.strike(-9, &[77, 79]);
    let got = attacks(&t);
    assert!(near(&got, &[(36, 0)]), "{got:?}");
}

#[test]
fn r82_a_note_shorter_than_the_wait_keeps_its_length() {
    // 40 ticks at 120 BPM and 480 per quarter: about 42 ms.
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, TPQ / 12);
    t.strike(-1, &[41]);
    let got = t.heard(BASS);
    assert!(near(&got, &[(41, 49), (-41, 91)]), "{got:?}");
}

#[test]
fn r82_more_notes_than_there_is_room_for_play_and_end() {
    let mut s = settings();
    s.arranger.chord_mode = ChordMode::SingleFinger;
    s.sounding_notes_per_part = 8;
    let (mut r, mut h) = Render::new(&s);
    let chord = (0..12)
        .flat_map(|k| note(BASS, 36 + k, TPQ, TPQ / 12))
        .collect();
    let style = routed(vec![], vec![(MAIN, BAR, chord)], |_| {});
    send(&mut h, RenderCommand::LoadStyle(style));
    let c = Chord {
        root: PitchClass::new(0),
        kind: ChordType::Major,
        bass: None,
    };
    send(&mut h, RenderCommand::SetChord(Some(c)));
    send(&mut h, RenderCommand::Transport(Request::StartStop));
    play(&mut r, BEAT - 5 * MS);
    r.clear_event_log();
    let message = MidiMessage::NoteOn {
        ch: 0,
        key: 41,
        vel: 100,
    };
    let arrival_us = 0;
    assert!(
        h.input
            .push(InputEvent {
                message,
                arrival_us
            })
            .is_ok()
    );
    play(&mut r, BEAT);
    let mut sounding = std::collections::BTreeSet::new();
    let mut attacks = 0;
    for e in r.event_log() {
        match e.msg {
            MidiMessage::NoteOn { ch: BASS, key, vel } if vel > 0 => {
                attacks += 1;
                sounding.insert(key);
            }
            MidiMessage::NoteOff { ch: BASS, key, .. } => {
                sounding.remove(&key);
            }
            _ => {}
        }
    }
    assert!(attacks >= 12, "{attacks}");
    assert!(sounding.is_empty(), "{sounding:?}");
}

#[test]
fn r82_a_stop_leaves_no_held_note_behind() {
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.to(BEAT - 5 * MS);
    t.r.clear_event_log();
    t.key(41, true);
    t.to(BEAT + 20 * MS);
    send(&mut t.h, RenderCommand::Transport(Request::StopNow));
    t.to(2 * BEAT);
    assert_eq!(attacks(&t), []);
}

#[test]
fn r83_a_note_just_attacked_attacks_again_on_the_late_chord() {
    for rtr in [Rtr::PitchShift, Rtr::Retrigger, Rtr::Stop] {
        for (ms, keys, read) in [(30, &F[..], 46), (60, &F[..], 76), (30, &F[..1], 80)] {
            let mut t = Take::new(ChordMode::SingleFinger, rtr, 400);
            t.strike(ms, keys);
            let got = attacks(&t);
            assert!(near(&got, &[(36, 0), (41, read)]), "{rtr:?} {ms}: {got:?}");
        }
    }
}

#[test]
fn r83_an_older_note_follows_its_rule() {
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike(120, &F);
    let got = attacks(&t);
    assert!(near(&got, &[(36, 0), (1041, 136)]), "{got:?}");
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::Stop, 400);
    t.strike(120, &F);
    let got = attacks(&t);
    assert!(near(&got, &[(36, 0)]), "{got:?}");
}

#[test]
fn r83_a_transpose_still_bends() {
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike(-200, &[]);
    t.to(2 * BEAT + 20 * MS);
    t.r.clear_event_log();
    send(&mut t.h, RenderCommand::Transport(Request::SetTranspose(2)));
    t.to(2 * BEAT + 40 * MS);
    assert!(
        attacks(&t).iter().all(|(k, _)| *k == 1038),
        "{:?}",
        attacks(&t)
    );
    assert_eq!(attacks(&t).len(), 1);
}

/// Strikes `keys` at `ms` after beat 2 and lifts them all 15 ms after the
/// last.
fn tap(t: &mut Take, ms: i64, keys: &[u8]) {
    t.strike_until(ms, keys, BEAT + (ms + 8 * keys.len() as i64 + 7) * MS);
    for k in keys {
        t.key(*k, false);
    }
    t.to(2 * BEAT - 10 * MS);
}

#[test]
fn r81_a_quick_four_note_chord_is_read_whole() {
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    tap(&mut t, 0, &[41, 45, 48, 51]);
    let c = t.r.chord().unwrap();
    assert_eq!((c.root.get(), c.kind), (5, ChordType::Seventh));
    // A triad stays what it was, whichever finger lifts first.
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike_until(0, &F, BEAT + 24 * MS);
    t.key(45, false);
    t.to(2 * BEAT - 10 * MS);
    let c = t.r.chord().unwrap();
    assert_eq!((c.root.get(), c.kind), (5, ChordType::Major));
}

#[test]
fn r81_moving_finger_by_finger_reads_no_chord_on_the_way() {
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike_until(-400, &[36, 40, 43], BEAT - 5 * MS);
    t.r.clear_event_log();
    // C to F over C: A minor is on the way.
    t.key(43, false);
    t.key(45, true);
    t.to(BEAT + 8 * MS);
    t.key(40, false);
    t.key(41, true);
    t.to(2 * BEAT - 10 * MS);
    assert!(
        attacks(&t).iter().all(|(k, _)| k % 12 == 5),
        "{:?}",
        attacks(&t)
    );
}

#[test]
fn r82_a_staccato_note_does_not_shrink_to_a_blip() {
    // Milliseconds are close to ticks at 120 BPM and 480 per quarter.
    for ticks in [48, 52, 60, 80] {
        let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, ticks);
        t.strike(-1, &[41]);
        let got = t.heard(BASS);
        let length = i64::from(ticks) * 500 / i64::from(TPQ);
        assert!(
            near(&got, &[(41, 49), (-41, 49 + length)]),
            "{ticks}: {got:?}"
        );
    }
}

#[test]
fn r82_a_repeated_key_under_a_rolled_chord_never_hangs() {
    for (step, length, keys) in [(50, 40, 4), (40, 30, 3), (30, 30, 4)] {
        let mut s = settings();
        s.arranger.chord_mode = ChordMode::SingleFinger;
        let (r, h) = Render::new(&s);
        let mut t = Take { r, h, now: 0 };
        let events = (0..16)
            .flat_map(|i| note(BASS, 36, TPQ + i * step, length))
            .collect();
        send(
            &mut t.h,
            RenderCommand::LoadStyle(routed(vec![], vec![(MAIN, 2 * BAR, events)], |_| {})),
        );
        let c = Chord {
            root: PitchClass::new(0),
            kind: ChordType::Major,
            bass: None,
        };
        send(&mut t.h, RenderCommand::SetChord(Some(c)));
        send(&mut t.h, RenderCommand::Transport(Request::StartStop));
        t.to(BEAT - 5 * MS);
        t.r.clear_event_log();
        for k in [41, 42, 45, 51].iter().take(keys) {
            t.key(*k, true);
            t.to(t.now + 20 * MS);
        }
        t.to(4 * BEAT);
        let mut on = std::collections::BTreeSet::new();
        for (k, _) in t.heard(BASS) {
            match k {
                1000.. => {}
                1.. => drop(on.insert(k)),
                _ => drop(on.remove(&-k)),
            }
        }
        assert!(on.is_empty(), "{step} {length} {keys}: {on:?}");
    }
}

#[test]
fn r83_a_rolled_fingered_chord_attacks_again_once() {
    for rtr in [Rtr::PitchShift, Rtr::Retrigger, Rtr::Stop] {
        let mut t = Take::new(ChordMode::Fingered, rtr, 400);
        t.strike(10, &[45, 48, 53]);
        let got = attacks(&t);
        let again: Vec<_> = got.iter().filter(|(k, _)| *k < 1000).collect();
        assert_eq!(again.len(), 2, "{rtr:?}: {got:?}");
        assert_eq!(got.last().map(|a| a.0 % 12), Some(5), "{rtr:?}: {got:?}");
        assert!(got.iter().all(|a| a.1 <= 29), "{rtr:?}: {got:?}");
    }
}

#[test]
fn r76_a_chord_is_recorded_where_the_hand_struck_it() {
    use fk_model::chord_loop::LoopRequest;
    use fk_model::config::ChordGrid;
    for keys in [&F[..1], &F[..]] {
        let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
        let config = fk_model::config::ChordLoopConfig {
            quantise: ChordGrid::Off,
            ..Default::default()
        };
        send(&mut t.h, RenderCommand::SetLoopConfig(config));
        send(&mut t.h, RenderCommand::ChordLoop(LoopRequest::Record));
        // From the next bar: beat 2 of the second bar, then the start of
        // the third.
        t.to(4 * BEAT);
        t.now -= 4 * BEAT;
        t.strike(-1, keys);
        for k in keys {
            t.key(*k, false);
        }
        t.to(4 * BEAT - 3 * MS);
        t.key(43, true);
        t.to(5 * BEAT);
        send(&mut t.h, RenderCommand::ChordLoop(LoopRequest::Record));
        t.to(9 * BEAT);
        let l = std::iter::from_fn(|| t.h.garbage.pop().ok()).find_map(|g| match g {
            fk_engine::Garbage::RecordedLoop(l, _) => Some(l),
            _ => None,
        });
        let l = l.unwrap();
        // 960 to a quarter: a millisecond is about 2.
        let at: Vec<_> = l.chords.iter().map(|c| (c.bar, c.at)).collect();
        assert_eq!(at.len(), 3, "{at:?}");
        assert!(at[1].0 == 0 && at[1].1.abs_diff(958) <= 6, "{at:?}");
        assert!(at[2].0 == 0 && at[2].1.abs_diff(3834) <= 6, "{at:?}");
    }
}
