//! Chord changes in time (R81–R83): what the bass plays when the hand lands
//! before, on and after the beat.

use assert_no_alloc::assert_no_alloc;
use fk_engine::{ACCOMPANIMENT, InputEvent, Render, RenderCommand, RenderHandle};
use fk_midi::MidiMessage;
use fk_model::config::ChordMode;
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
        self.to(BEAT - 150 * MS);
        self.r.clear_event_log();
        for (i, k) in keys.iter().enumerate() {
            self.to(BEAT + (ms + 8 * i as i64) * MS);
            self.key(*k, true);
        }
        self.to(2 * BEAT - 10 * MS);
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
fn r82_a_one_finger_chord_waits_a_window_at_most() {
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike(-1, &[41]);
    let got = attacks(&t);
    assert!(near(&got, &[(41, 49)]), "{got:?}");
    // Keys that keep coming do not put the note off for ever.
    let mut t = Take::new(ChordMode::SingleFinger, Rtr::PitchShift, 400);
    t.strike(-10, &[41, 42, 43, 44, 46, 47, 48, 49, 50, 51]);
    let first = attacks(&t)[0].1;
    assert!((48..=54).contains(&first), "{first}");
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
