use fk_engine::{Garbage, InputEvent, Render, RenderCommand, RenderEvent, RenderHandle};
use fk_midi::MidiMessage;
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;
use proptest::prelude::*;

use crate::support::{
    BAR, BAR_FRAMES, BLOCK, RHYTHM, marked, near, note, note_frames, render, run, send, style,
};

const A: Variation = Variation::A;
const B: Variation = Variation::B;

fn req(h: &mut RenderHandle, r: Request) {
    send(h, RenderCommand::Transport(r));
}

/// Renders up to absolute frame `to` (a whole number of blocks past it).
fn run_to(r: &mut Render, done: &mut u64, to: u64) {
    if to > *done {
        let frames = (to - *done).div_ceil(BLOCK as u64) * BLOCK as u64;
        run(r, frames as usize);
        *done += frames;
    }
}

fn events(h: &mut RenderHandle) -> Vec<RenderEvent> {
    let mut v = Vec::new();
    while let Ok(e) = h.events.pop() {
        v.push(e);
    }
    v
}

fn started() -> (Render, RenderHandle, u64) {
    let (r, mut h) = render();
    let s = style(vec![(
        Section::Main(A),
        BAR,
        [note(RHYTHM, 60, 480, 480), note(RHYTHM, 62, 1440, 360)].concat(),
    )]);
    send(&mut h, RenderCommand::LoadStyle(s));
    req(&mut h, Request::StartStop);
    (r, h, 0)
}

#[test]
fn events_sound_at_their_frames() {
    let (mut r, mut h, mut done) = started();
    run_to(&mut r, &mut done, BAR_FRAMES);
    // 120 BPM, 480 ppq, 48 kHz: 0.02 ticks per frame.
    near(&note_frames(&r, 60), &[24_000]);
    near(&note_frames(&r, 62), &[72_000]);
    let off = r
        .event_log()
        .iter()
        .find(|e| matches!(e.msg, MidiMessage::NoteOff { key: 60, .. }))
        .map(|e| e.frame);
    assert!(off.is_some_and(|f| f.abs_diff(48_000) <= 1), "{off:?}");
    let _ = events(&mut h);
}

#[test]
fn main_loops_on_its_bar_count() {
    let (mut r, mut h) = render();
    let s = style(vec![(
        Section::Main(A),
        2 * BAR,
        note(RHYTHM, 40, 0, 240).to_vec(),
    )]);
    send(&mut h, RenderCommand::LoadStyle(s));
    req(&mut h, Request::StartStop);
    let mut done = 0;
    run_to(&mut r, &mut done, 5 * BAR_FRAMES + 10);
    near(&note_frames(&r, 40), &[0, 2 * BAR_FRAMES, 4 * BAR_FRAMES]);
}

#[test]
fn degenerate_sections_play_whole_bars() {
    for (len, bars) in [(1, 1), (BAR - 3, 1), (2 * BAR + 5, 2), (0, 1)] {
        let (mut r, mut h) = render();
        let s = style(vec![(
            Section::Main(A),
            len,
            note(RHYTHM, 40, 0, 1).to_vec(),
        )]);
        send(&mut h, RenderCommand::LoadStyle(s));
        req(&mut h, Request::StartStop);
        let mut done = 0;
        run_to(&mut r, &mut done, 2 * bars * BAR_FRAMES + 10);
        near(
            &note_frames(&r, 40),
            &[0, bars * BAR_FRAMES, 2 * bars * BAR_FRAMES],
        );
    }
    // No events at all: still whole bars.
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(Section::Main(A), 2 * BAR, Vec::new())])),
    );
    req(&mut h, Request::StartStop);
    let mut done = 0;
    run_to(&mut r, &mut done, 3 * BAR_FRAMES + BAR_FRAMES / 2);
    assert_eq!(r.position(), Some((Section::Main(A), 2, 3)));
}

#[test]
fn r14_start_and_stop() {
    let (mut r, mut h, mut done) = started();
    run_to(&mut r, &mut done, 36_000);
    assert!(events(&mut h).contains(&RenderEvent::SectionChanged(Some(Section::Main(A)))));
    req(&mut h, Request::StartStop);
    let stop_block = done;
    let next = done + BLOCK as u64;
    run_to(&mut r, &mut done, next);
    let off = r
        .event_log()
        .iter()
        .find(|e| matches!(e.msg, MidiMessage::NoteOff { key: 60, .. }))
        .map(|e| e.frame);
    assert_eq!(off, Some(stop_block));
    let ev = events(&mut h);
    assert!(ev.contains(&RenderEvent::SectionChanged(None)));
    assert!(ev.contains(&RenderEvent::Stopped));
    assert_eq!(h.telemetry.section(), u32::MAX);
    assert_eq!(r.position(), None);
    // Nothing more plays.
    let count = r.event_log().len();
    run_to(&mut r, &mut done, 3 * BAR_FRAMES);
    assert_eq!(r.event_log().len(), count);
}

fn two_mains() -> std::sync::Arc<fk_style::Style> {
    style(vec![
        marked(Section::Main(A), 40),
        marked(Section::Main(B), 50),
        (
            Section::Fill { from: A, to: A },
            BAR,
            [note(RHYTHM, 44, 0, 100), note(RHYTHM, 45, 960, 100)].concat(),
        ),
        (
            Section::Fill { from: B, to: B },
            BAR,
            [note(RHYTHM, 46, 0, 100), note(RHYTHM, 47, 960, 100)].concat(),
        ),
        marked(Section::Ending(A), 70),
        marked(Section::Intro(A), 30),
    ])
}

fn start_two_mains() -> (Render, RenderHandle, u64) {
    let (r, mut h) = render();
    send(&mut h, RenderCommand::LoadStyle(two_mains()));
    req(&mut h, Request::StartStop);
    (r, h, 0)
}

#[test]
fn r73_fill_to_enters_the_fill_and_waits_for_the_bar() {
    let (mut r, mut h, mut done) = start_two_mains();
    run_to(&mut r, &mut done, BAR_FRAMES / 4);
    req(&mut h, Request::FillTo(B));
    run_to(&mut r, &mut done, 3 * BAR_FRAMES + 10);
    // The fill toward B enters at once (R20, early) and Main B starts at
    // the bar line, with auto fill off (the default).
    near(&note_frames(&r, 46), &[]);
    near(&note_frames(&r, 47), &[BAR_FRAMES / 2]);
    near(
        &note_frames(&r, 50),
        &[BAR_FRAMES, 2 * BAR_FRAMES, 3 * BAR_FRAMES],
    );
    near(&note_frames(&r, 40), &[0]);
}

#[test]
fn r16_without_fill_switches_at_the_bar() {
    let (mut r, mut h, mut done) = start_two_mains();
    let arranger = fk_model::config::ArrangerConfig {
        fill_on_change: false,
        ..Default::default()
    };
    send(&mut h, RenderCommand::SetArranger(arranger));
    run_to(&mut r, &mut done, BAR_FRAMES / 4);
    req(&mut h, Request::Variation(B));
    run_to(&mut r, &mut done, 2 * BAR_FRAMES + 10);
    near(&note_frames(&r, 47), &[]);
    near(&note_frames(&r, 50), &[BAR_FRAMES, 2 * BAR_FRAMES]);
}

#[test]
fn r17_ending_then_stop() {
    let (mut r, mut h, mut done) = start_two_mains();
    run_to(&mut r, &mut done, BAR_FRAMES / 4);
    req(&mut h, Request::Ending(A));
    run_to(&mut r, &mut done, 3 * BAR_FRAMES);
    near(&note_frames(&r, 70), &[BAR_FRAMES]);
    near(&note_frames(&r, 40), &[0]);
    assert!(events(&mut h).contains(&RenderEvent::Stopped));
    assert_eq!(r.position(), None);
}

#[test]
fn r19_intro_then_main() {
    let (mut r, mut h) = render();
    send(&mut h, RenderCommand::LoadStyle(two_mains()));
    req(&mut h, Request::Intro(A));
    req(&mut h, Request::StartStop);
    let mut done = 0;
    run_to(&mut r, &mut done, 2 * BAR_FRAMES + 10);
    near(&note_frames(&r, 30), &[0]);
    near(&note_frames(&r, 40), &[BAR_FRAMES, 2 * BAR_FRAMES]);
}

#[test]
fn r20_early_fill_enters_mid_bar() {
    let (mut r, mut h, mut done) = start_two_mains();
    run_to(&mut r, &mut done, BAR_FRAMES / 4);
    req(&mut h, Request::Fill);
    run_to(&mut r, &mut done, BAR_FRAMES + 10);
    // The fill's tick-0 note lies before the entry point.
    near(&note_frames(&r, 44), &[]);
    near(&note_frames(&r, 45), &[BAR_FRAMES / 2]);
    near(&note_frames(&r, 40), &[0, BAR_FRAMES]);
}

#[test]
fn r20_late_fill_waits_for_the_bar() {
    let (mut r, mut h, mut done) = start_two_mains();
    run_to(&mut r, &mut done, BAR_FRAMES * 4 / 5);
    req(&mut h, Request::Fill);
    run_to(&mut r, &mut done, 2 * BAR_FRAMES + 10);
    near(&note_frames(&r, 44), &[BAR_FRAMES]);
    near(&note_frames(&r, 45), &[BAR_FRAMES + BAR_FRAMES / 2]);
    near(&note_frames(&r, 40), &[0, 2 * BAR_FRAMES]);
}

#[test]
fn r24_tempo_change_keeps_position() {
    let (mut r, mut h, mut done) = started();
    run_to(&mut r, &mut done, BAR_FRAMES / 2);
    let at = done;
    req(&mut h, Request::SetTempo(6_000));
    run_to(&mut r, &mut done, 2 * BAR_FRAMES);
    // Half the speed: 0.01 ticks per frame from `at` on.
    let pos = at as f64 * 0.02;
    let want = at + ((1440.0 - pos) / 0.01).ceil() as u64;
    near(&note_frames(&r, 62), &[want]);
    assert_eq!(h.telemetry.tempo(), 6_000);
}

#[test]
fn r13_loading_while_running_switches_at_the_bar() {
    let (mut r, mut h) = render();
    let first = style(vec![marked(Section::Main(A), 40)]);
    send(&mut h, RenderCommand::LoadStyle(first.clone()));
    req(&mut h, Request::StartStop);
    let mut done = 0;
    run_to(&mut r, &mut done, BAR_FRAMES / 4);
    let second = style(vec![marked(Section::Main(A), 60)]);
    send(&mut h, RenderCommand::LoadStyle(second));
    run_to(&mut r, &mut done, BAR_FRAMES / 2);
    assert!(h.garbage.pop().is_err(), "the playing style left too early");
    run_to(&mut r, &mut done, 2 * BAR_FRAMES + 10);
    near(&note_frames(&r, 40), &[0]);
    near(&note_frames(&r, 60), &[BAR_FRAMES, 2 * BAR_FRAMES]);
    match h.garbage.pop() {
        Ok(Garbage::Style(s)) => assert!(std::sync::Arc::ptr_eq(&s, &first)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn position_reports_bar_and_beat() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(Section::Main(A), 2 * BAR, Vec::new())])),
    );
    req(&mut h, Request::StartStop);
    let mut done = 0;
    run_to(&mut r, &mut done, BAR_FRAMES * 8 / 5);
    assert_eq!(r.position(), Some((Section::Main(A), 2, 3)));
    assert_eq!((h.telemetry.bar(), h.telemetry.beat()), (2, 3));
    assert_eq!(h.telemetry.section(), u32::from(Section::Main(A).index()));
}

fn chord_keys(h: &mut RenderHandle, down: bool) {
    for key in [36, 40, 43] {
        let message = if down {
            MidiMessage::NoteOn {
                ch: 0,
                key,
                vel: 100,
            }
        } else {
            MidiMessage::NoteOff { ch: 0, key, vel: 0 }
        };
        assert!(
            h.input
                .push(InputEvent {
                    message,
                    arrival_us: 0
                })
                .is_ok()
        );
    }
}

#[test]
fn r15_sync_start_starts_on_first_chord() {
    let (mut r, mut h) = render();
    send(&mut h, RenderCommand::LoadStyle(two_mains()));
    let mut done = 0;
    run_to(&mut r, &mut done, 10 * BLOCK as u64);
    assert_eq!(r.position(), None);
    chord_keys(&mut h, true);
    let next = done + BLOCK as u64;
    run_to(&mut r, &mut done, next);
    near(&note_frames(&r, 40), &[10 * BLOCK as u64]);
}

#[test]
fn r18_sync_stop_stops_on_release() {
    let (mut r, mut h) = render();
    send(&mut h, RenderCommand::LoadStyle(two_mains()));
    req(&mut h, Request::SetSyncStop(true));
    chord_keys(&mut h, true);
    let mut done = 0;
    run_to(&mut r, &mut done, BAR_FRAMES / 2);
    chord_keys(&mut h, false);
    let next = done + BLOCK as u64;
    run_to(&mut r, &mut done, next);
    assert!(events(&mut h).contains(&RenderEvent::Stopped));
    assert_eq!(r.position(), None);
    let again = done;
    chord_keys(&mut h, true);
    let next = done + BLOCK as u64;
    run_to(&mut r, &mut done, next);
    near(&note_frames(&r, 40), &[0, again]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// Every section that starts from its first tick starts on a bar line
    /// (R23); fills entered early skip their tick-0 marker (R20).
    #[test]
    fn r23_changes_land_on_bar_lines(
        requests in prop::collection::vec((0u64..(6 * BAR_FRAMES), 0u8..5), 1..12)
    ) {
        let (mut r, mut h, mut done) = start_two_mains();
        let mut requests = requests;
        requests.sort_by_key(|(at, _)| *at);
        for (at, which) in requests {
            run_to(&mut r, &mut done, at);
            let request = match which {
                0 => Request::Variation(A),
                1 => Request::Variation(B),
                2 => Request::Fill,
                3 => Request::NextVariation,
                _ => Request::Break,
            };
            req(&mut h, request);
        }
        run_to(&mut r, &mut done, 7 * BAR_FRAMES);
        for key in [40, 50, 44, 46] {
            for f in note_frames(&r, key) {
                let off = f % BAR_FRAMES;
                prop_assert!(off <= 1 || off >= BAR_FRAMES - 1, "key {key} at {f}");
            }
        }
    }
}

#[test]
fn telemetry_publishes_pending_and_held_keys() {
    let (mut r, mut h, mut done) = start_two_mains();
    run_to(&mut r, &mut done, BAR_FRAMES / 4);
    assert_eq!(h.telemetry.pending(), u32::MAX);
    req(&mut h, Request::Variation(B));
    run_to(&mut r, &mut done, BAR_FRAMES / 4 + 256);
    assert_eq!(
        h.telemetry.pending(),
        u32::from(fk_model::section::Section::Main(B).index())
    );
    let key = |on: bool| fk_engine::InputEvent {
        message: if on {
            fk_midi::MidiMessage::NoteOn {
                ch: 0,
                key: 72,
                vel: 90,
            }
        } else {
            fk_midi::MidiMessage::NoteOff {
                ch: 0,
                key: 72,
                vel: 0,
            }
        },
        arrival_us: 0,
    };
    assert!(h.input.push(key(true)).is_ok());
    run_to(&mut r, &mut done, BAR_FRAMES / 4 + 512);
    assert_eq!(h.telemetry.keys(), [0, 1 << (72 - 64)]);
    assert!(h.input.push(key(false)).is_ok());
    run_to(&mut r, &mut done, BAR_FRAMES / 4 + 768);
    assert_eq!(h.telemetry.keys(), [0, 0]);
}

#[test]
fn r9_sync_start_waits_for_the_full_keyboard_chord() {
    let (mut r, mut h) = render();
    let bass = 10;
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(
            Section::Main(A),
            BAR,
            [note(RHYTHM, 40, 0, 240), note(bass, 48, 0, 240)].concat(),
        )])),
    );
    send(
        &mut h,
        RenderCommand::SetArranger(fk_model::config::ArrangerConfig {
            chord_mode: fk_model::config::ChordMode::FullKeyboard,
            chord_window_ms: 50,
            ..fk_model::config::ArrangerConfig::default()
        }),
    );
    let mut done = 0;
    run_to(&mut r, &mut done, 4 * BLOCK as u64);
    chord_keys(&mut h, true);
    // Past the window: the style has started with the chord, so the
    // downbeat's bass note sounds.
    let next = done + 30 * BLOCK as u64;
    run_to(&mut r, &mut done, next);
    let starts = note_frames(&r, 40);
    assert_eq!(starts.len(), 1, "{starts:?}");
    let bass_on = r.event_log().iter().any(|e| {
        usize::from(e.group) == fk_engine::ACCOMPANIMENT
            && matches!(e.msg, MidiMessage::NoteOn { ch, vel, .. } if ch == bass && vel > 0)
    });
    assert!(bass_on, "the downbeat's bass note was dropped");
}
