#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::sync::Arc;

use assert_no_alloc::assert_no_alloc;
use fk_model::chord::{Chord, ChordType};
use fk_model::chord_loop::{
    ChordLoop, ChordLooper, LOOP_TPQ, LoopChord, LoopLight, LoopRequest::*,
};
use fk_model::config::{ChordGrid, ChordLoopConfig, Config};
use fk_model::note::PitchClass;
use fk_model::registration::Registration;
use fk_model::section::{Section, Variation as V};

const Q: u32 = LOOP_TPQ;
const BAR: u32 = 4 * Q;
const MAIN: Section = Section::Main(V::A);

fn c(root: u8) -> Chord {
    Chord {
        root: PitchClass::new(root),
        kind: ChordType::Major,
        bass: None,
    }
}

fn looper() -> ChordLooper {
    ChordLooper::new(ChordLoopConfig::default())
}

fn at(bar: u32, at: u32, root: u8) -> LoopChord {
    LoopChord {
        bar,
        at,
        chord: c(root),
    }
}

fn chords(bars: u32, list: &[LoopChord]) -> Arc<ChordLoop> {
    Arc::new(ChordLoop {
        bars,
        chords: list.to_vec(),
    })
}

/// A looper playing `l` at its first bar in a main.
fn playing(l: Arc<ChordLoop>) -> ChordLooper {
    let mut p = looper();
    p.load(l);
    p.request(Loop);
    p.started(MAIN, None);
    p
}

/// Records from the start of a main: C, then `more` in bar 0.
fn recording(more: &[(u32, u8)]) -> ChordLooper {
    let mut p = looper();
    p.request(Record);
    p.started(MAIN, Some(c(0)));
    for (at, root) in more {
        p.struck(c(*root), *at, 0, BAR);
    }
    p
}

#[test]
fn r75_recording_starts_at_the_bar_line_with_the_sounding_chord() {
    let mut p = looper();
    p.started(MAIN, Some(c(0)));
    p.request(Record);
    assert_eq!(p.recording(), LoopLight::Waiting);
    p.struck(c(5), Q, 0, BAR);
    p.bar_line(Some(MAIN), Some(c(5)));
    assert_eq!(p.recording(), LoopLight::On);
    p.struck(c(7), 2 * Q, 0, BAR);
    p.request(Loop);
    assert_eq!(p.recording(), LoopLight::On, "until the bar line");
    p.bar_line(Some(MAIN), Some(c(7)));
    assert_eq!(p.recording(), LoopLight::Off);
    assert_eq!(p.looping(), LoopLight::On);
    let l = p.take_recorded().unwrap();
    assert_eq!(*l, *chords(1, &[at(0, 0, 5), at(0, 2 * Q, 7)]));
    assert!(p.take_recorded().is_none());
}

#[test]
fn r75_recording_waits_for_the_first_bar_of_a_main() {
    let mut p = looper();
    p.request(Record);
    p.started(Section::Intro(V::A), Some(c(0)));
    p.bar_line(Some(Section::Intro(V::A)), Some(c(0)));
    assert_eq!(p.recording(), LoopLight::Waiting);
    p.bar_line(Some(MAIN), Some(c(2)));
    assert_eq!(p.recording(), LoopLight::On);
    p.request(Record);
    p.bar_line(Some(MAIN), Some(c(2)));
    assert_eq!(p.take_recorded().unwrap().first_chord(), Some(c(2)));
}

#[test]
fn r75_a_second_press_before_it_starts_cancels_the_recording() {
    let mut p = looper();
    p.request(Record);
    p.request(Record);
    p.started(MAIN, Some(c(0)));
    assert_eq!(p.recording(), LoopLight::Off);
}

#[test]
fn r75_recording_ends_and_plays_at_the_most_bars() {
    let mut p = ChordLooper::new(ChordLoopConfig {
        max_bars: 2,
        ..ChordLoopConfig::default()
    });
    p.request(Record);
    p.started(MAIN, Some(c(0)));
    p.bar_line(Some(MAIN), Some(c(0)));
    assert_eq!(p.recording(), LoopLight::On);
    p.bar_line(Some(MAIN), Some(c(0)));
    assert_eq!((p.looping(), p.bars()), (LoopLight::On, 2));
}

#[test]
fn r75_a_stop_or_an_ending_keeps_the_whole_bars_and_the_loop_off() {
    let mut p = recording(&[]);
    p.bar_line(Some(MAIN), Some(c(0)));
    p.struck(c(7), Q, 0, BAR);
    p.stopped();
    assert_eq!(p.looping(), LoopLight::Off);
    assert_eq!(*p.take_recorded().unwrap(), *chords(1, &[at(0, 0, 0)]));

    let mut p = recording(&[]);
    p.bar_line(Some(Section::Ending(V::A)), Some(c(0)));
    assert_eq!(p.looping(), LoopLight::Off);
    assert_eq!(p.take_recorded().unwrap().bars, 1);
    p.bar_line(Some(Section::Ending(V::A)), Some(c(0)));
    assert!(!p.is_playing());

    let mut p = recording(&[]);
    p.bar_line(None, Some(c(0)));
    assert_eq!(p.take_recorded().unwrap().bars, 1, "stopped at a bar line");
}

#[test]
fn r75_with_no_whole_bar_or_no_chord_the_previous_loop_stays() {
    let old = chords(3, &[at(0, 0, 9)]);
    let mut p = looper();
    p.load(Arc::clone(&old));
    p.request(Record);
    p.started(MAIN, Some(c(0)));
    p.stopped();
    assert!(p.take_recorded().is_none());
    assert_eq!(p.bars(), 3);
    p.request(Record);
    p.started(MAIN, None);
    p.request(Record);
    p.bar_line(Some(MAIN), None);
    assert!(p.take_recorded().is_none(), "no chord, no loop");
    assert_eq!((p.bars(), p.looping()), (3, LoopLight::Off));
}

#[test]
fn r75_without_a_blank_the_recording_waits_for_one() {
    let mut p = recording(&[]);
    p.request(Record);
    p.bar_line(Some(MAIN), Some(c(0)));
    p.request(Record);
    p.bar_line(Some(MAIN), Some(c(0)));
    assert_eq!(p.recording(), LoopLight::Waiting);
    assert!(!p.is_playing(), "the left hand gives the chords");
    assert!(p.set_blank(Arc::new(ChordLoop::blank(4))).is_none());
    p.bar_line(Some(MAIN), Some(c(0)));
    assert_eq!(p.recording(), LoopLight::On);
    assert!(p.set_blank(Arc::new(ChordLoop::blank(4))).is_some());
}

#[test]
fn r76_chords_snap_to_the_grid() {
    let mut p = recording(&[
        (Q + 100, 2),
        (2 * Q - 100, 4),
        (2 * Q + 100, 5),
        (BAR - 100, 7),
    ]);
    p.bar_line(Some(MAIN), Some(c(7)));
    p.struck(c(9), BAR - 100, 0, BAR);
    p.request(Record);
    p.bar_line(Some(MAIN), Some(c(9)));
    assert_eq!(
        *p.take_recorded().unwrap(),
        *chords(2, &[at(0, 0, 0), at(0, Q, 2), at(0, 2 * Q, 5), at(1, 0, 7)]),
        "the last one is the loop coming round"
    );
}

#[test]
fn r76_with_the_grid_off_chords_stay_where_they_were_played() {
    let mut p = recording(&[]);
    p.set_config(ChordLoopConfig {
        quantise: ChordGrid::Off,
        ..ChordLoopConfig::default()
    });
    p.struck(c(2), 1234, 0, BAR);
    p.request(Record);
    p.bar_line(Some(MAIN), None);
    assert_eq!(p.take_recorded().unwrap().chords[1], at(0, 1234, 2));
}

#[test]
fn r76_another_meter_keeps_the_bars() {
    let l = chords(2, &[at(0, 0, 0), at(0, 3 * Q, 7), at(1, Q, 5)]);
    let p = playing(Arc::clone(&l));
    assert_eq!(p.next_change(0, BAR), Some(3 * Q));
    assert_eq!(p.next_change(0, 3 * Q), None, "past a shorter bar");
    let mut p = playing(l);
    p.bar_line(Some(MAIN), None);
    assert_eq!(p.chord_at(0, 3 * Q), Some(c(0)), "it was not played");
    assert_eq!(p.chord_at(0, 5 * Q), Some(c(7)));
    assert_eq!(p.chord_at(4 * Q, 5 * Q), Some(c(5)), "the last holds");
}

#[test]
fn r77_the_loop_starts_at_the_bar_line_and_stops_at_once() {
    let mut p = looper();
    p.request(Loop);
    assert_eq!(p.looping(), LoopLight::Off, "there is no loop");
    p.load(chords(2, &[at(0, 0, 0), at(1, 0, 7)]));
    p.started(MAIN, None);
    p.request(Loop);
    assert_eq!(p.looping(), LoopLight::Waiting);
    assert_eq!(p.chord_at(0, BAR), None);
    p.bar_line(Some(MAIN), None);
    assert_eq!(p.chord_at(0, BAR), Some(c(0)));
    p.bar_line(
        Some(Section::Fill {
            from: V::A,
            to: V::A,
        }),
        None,
    );
    assert_eq!(p.chord_at(0, BAR), Some(c(7)), "through a fill");
    p.bar_line(Some(Section::Main(V::B)), None);
    assert_eq!(p.chord_at(0, BAR), Some(c(0)), "round again");
    p.request(Loop);
    assert_eq!((p.looping(), p.chord_at(0, BAR)), (LoopLight::Off, None));
}

#[test]
fn r77_intro_and_ending_play_on_the_first_chord() {
    let mut p = looper();
    p.load(chords(2, &[at(0, 0, 0), at(0, Q, 5), at(1, 0, 7)]));
    p.request(Loop);
    p.started(Section::Intro(V::A), None);
    assert_eq!(p.chord_at(2 * Q, BAR), Some(c(0)));
    p.bar_line(Some(Section::Intro(V::A)), None);
    assert_eq!((p.chord_at(2 * Q, BAR), p.bar()), (Some(c(0)), 0));
    p.bar_line(Some(MAIN), None);
    assert_eq!((p.chord_at(2 * Q, BAR), p.bar()), (Some(c(5)), 0));
    p.bar_line(Some(Section::Ending(V::A)), None);
    assert_eq!(p.chord_at(2 * Q, BAR), Some(c(0)));
    assert_eq!(p.next_change(0, BAR), None);
}

#[test]
fn r77_a_stop_rewinds_the_loop_and_leaves_it_waiting() {
    let mut p = playing(chords(2, &[at(0, 0, 0), at(1, 0, 7)]));
    p.bar_line(Some(MAIN), None);
    p.stopped();
    assert_eq!(p.looping(), LoopLight::Waiting);
    assert!(!p.is_playing());
    p.started(MAIN, None);
    assert_eq!(p.chord_at(0, BAR), Some(c(0)));
}

#[test]
fn r79_the_loop_goes_to_the_nearest_bar_line() {
    let l = chords(3, &[at(0, 0, 0), at(1, 0, 5), at(2, 0, 7)]);
    let mut p = playing(l);
    p.restarted(MAIN, 0.4, None);
    assert_eq!(p.bar(), 0);
    p.restarted(MAIN, 0.6, None);
    assert_eq!(p.bar(), 1);
    p.request(Loop);
    p.request(Loop);
    p.restarted(MAIN, 0.6, None);
    assert_eq!(p.looping(), LoopLight::Waiting, "it still waits");
}

#[test]
fn r79_the_recording_goes_to_the_nearest_bar_line() {
    let mut p = recording(&[(Q, 5)]);
    p.restarted(MAIN, 0.3, Some(c(5)));
    p.struck(c(7), 2 * Q, 0, BAR);
    p.restarted(MAIN, 0.7, Some(c(7)));
    assert_eq!(p.bar(), 1);
    p.request(Record);
    p.bar_line(Some(MAIN), Some(c(7)));
    assert_eq!(
        *p.take_recorded().unwrap(),
        *chords(2, &[at(0, 0, 5), at(0, 2 * Q, 7)])
    );
}

#[test]
fn r80_a_recalled_loop_is_ready_or_takes_over_at_the_bar_line() {
    let mut p = looper();
    p.load(chords(1, &[at(0, 0, 0)]));
    assert_eq!((p.looping(), p.bars()), (LoopLight::Off, 1));
    let mut p = playing(chords(4, &[at(0, 0, 0)]));
    p.load(chords(2, &[at(0, 0, 2)]));
    assert!(p.take_gone().is_none());
    p.load(chords(3, &[at(0, 0, 7)]));
    assert!(p.take_gone().is_some(), "only the last takes over");
    assert_eq!(p.chord_at(0, BAR), Some(c(0)));
    p.bar_line(Some(MAIN), None);
    assert_eq!((p.chord_at(0, BAR), p.bar(), p.bars()), (Some(c(7)), 0, 3));
    assert_eq!(p.take_gone().unwrap().bars, 4);
    assert!(!p.has_unsent());
}

#[test]
fn r80_a_damaged_loop_keeps_what_can_be_read() {
    let mut reg: Registration = serde_json::from_str(
        r#"{"name":"x","chord_loop":{"bars":2,"chords":[
            {"bar":1,"at":0,"chord":{"root":7,"kind":"Major","bass":null}},
            {"bar":0,"at":0,"chord":{"root":0,"kind":"Major","bass":null}},
            {"bar":9,"at":0,"chord":{"root":0,"kind":"Major","bass":null}},
            {"bar":0,"at":0,"chord":{"root":0,"kind":"NoSuchChord"}},
            {"bar":-1}, 7]}}"#,
    )
    .unwrap();
    reg.sanitize();
    assert_eq!(
        reg.chord_loop.as_ref(),
        Some(&*chords(2, &[at(0, 0, 0), at(1, 0, 7)]))
    );
    let back: Registration = serde_json::from_str(&serde_json::to_string(&reg).unwrap()).unwrap();
    assert_eq!(back, reg);
    for bad in [
        r#"{}"#,
        r#"{"chord_loop":7}"#,
        r#"{"chord_loop":{"bars":0,"chords":[]}}"#,
        r#"{"chord_loop":{"bars":2,"chords":"x"}}"#,
    ] {
        let reg: Registration = serde_json::from_str(bad).unwrap();
        assert_eq!(reg.chord_loop, None, "{bad}");
    }
}

#[test]
fn the_next_chord_is_the_next_different_one() {
    let p = playing(chords(2, &[at(0, 0, 0), at(1, 0, 0), at(1, Q, 7)]));
    assert_eq!(p.next_chord(0, BAR), Some(c(7)));
    let p = playing(chords(2, &[at(0, 0, 0)]));
    assert_eq!(p.next_chord(0, BAR), None);
}

#[test]
fn suspended_the_loop_waits_and_ignores_the_style() {
    let mut p = playing(chords(1, &[at(0, 0, 0)]));
    p.suspend(true);
    p.started(MAIN, Some(c(3)));
    p.bar_line(Some(MAIN), Some(c(3)));
    p.request(Record);
    assert_eq!((p.is_playing(), p.chord_at(0, BAR)), (false, None));
    p.stopped();
    p.suspend(false);
    assert_eq!(
        (p.looping(), p.recording()),
        (LoopLight::Waiting, LoopLight::Off)
    );
}

#[test]
fn a_recording_never_allocates_however_many_chords() {
    let mut p = ChordLooper::new(ChordLoopConfig {
        max_bars: 1,
        quantise: ChordGrid::Off,
    });
    assert_no_alloc(|| {
        p.request(Record);
        p.started(MAIN, Some(c(0)));
        for n in 1..200u32 {
            p.struck(c((n % 12) as u8), n, 0, BAR);
        }
        p.bar_line(Some(MAIN), Some(c(0)));
    });
    assert_eq!(p.take_recorded().unwrap().chords.len(), 16);
}

#[test]
fn chord_loop_configuration_is_clamped() {
    let mut cfg = Config::default();
    assert_eq!(cfg.chord_loop.max_bars, 64);
    assert_eq!(cfg.chord_loop.quantise, ChordGrid::Eighth);
    cfg.chord_loop.max_bars = 0;
    assert_eq!(cfg.validate().len(), 1);
    assert_eq!(cfg.chord_loop.max_bars, 1);
    cfg.chord_loop.max_bars = 9999;
    cfg.validate();
    assert_eq!(cfg.chord_loop.max_bars, 256);
}

#[test]
fn r80_a_recalled_loop_ends_a_recording_without_keeping_it() {
    let other = chords(1, &[at(0, 0, 9)]);
    // Under way.
    let mut p = recording(&[(2 * Q, 5)]);
    p.bar_line(Some(MAIN), Some(c(5)));
    p.load(Arc::clone(&other));
    assert_eq!(p.recording(), LoopLight::Off);
    p.stopped();
    assert!(p.take_recorded().is_none());
    p.request(Loop);
    p.started(MAIN, None);
    assert_eq!(p.chord_at(0, BAR), Some(c(9)));
    // Waiting.
    let mut p = looper();
    p.request(Record);
    p.load(other);
    assert_eq!(p.recording(), LoopLight::Off);
}

#[test]
fn r77_a_recording_that_closes_into_an_intro_holds_the_first_chord() {
    let mut p = recording(&[(2 * Q, 5)]);
    p.request(Record);
    p.bar_line(Some(Section::Intro(V::A)), Some(c(5)));
    assert_eq!(p.chord_at(2 * Q, BAR), Some(c(0)));
    p.bar_line(Some(MAIN), Some(c(0)));
    assert_eq!((p.bar(), p.chord_at(2 * Q, BAR)), (0, Some(c(5))));
}

#[test]
fn r75_recording_over_a_playing_loop_gives_the_chord_back_to_the_hand() {
    let mut p = playing(chords(1, &[at(0, 0, 9)]));
    p.request(Record);
    assert!(!p.is_playing(), "the first chord can be struck ahead");
    p.bar_line(Some(MAIN), Some(c(7)));
    assert_eq!(p.recording(), LoopLight::On);
    p.stopped();
    assert_eq!(p.bars(), 1, "the loop before stays");
}

#[test]
fn r80_a_loop_from_a_file_has_no_more_chords_than_one_recorded() {
    let mut l = ChordLoop {
        bars: 1,
        chords: (0..100_000).map(|n| at(0, BAR + n, 0)).collect(),
    };
    assert!(l.sanitize());
    assert_eq!(l.chords.len(), 4096);
}

#[test]
fn r76_a_chord_counts_from_when_it_was_struck() {
    let mut p = ChordLooper::new(ChordLoopConfig {
        quantise: ChordGrid::Off,
        ..ChordLoopConfig::default()
    });
    p.request(Record);
    p.started(MAIN, Some(c(0)));
    // Ahead of the first bar line.
    p.struck(c(2), 20, 100, BAR);
    p.struck(c(5), Q + 50, 60, BAR);
    p.bar_line(Some(MAIN), Some(c(5)));
    p.struck(c(7), 40, 50, BAR);
    p.request(Loop);
    p.bar_line(Some(MAIN), Some(c(7)));
    assert_eq!(
        p.take_recorded().as_deref(),
        Some(&*chords(
            2,
            &[at(0, 0, 2), at(0, Q - 10, 5), at(0, BAR - 10, 7)]
        ))
    );
}
