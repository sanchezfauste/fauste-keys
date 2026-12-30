//! The chord loop and section restart (R75–R80), through the render and the
//! conductor.

use std::sync::Arc;

use assert_no_alloc::assert_no_alloc;
use fk_engine::conductor::Command;
use fk_engine::snapshot::LoopView;
use fk_engine::{
    ACCOMPANIMENT, Garbage, InputEvent, KEYBOARD, Render, RenderCommand, RenderEvent, RenderHandle,
};
use fk_midi::MidiMessage;
use fk_model::chord::{Chord, ChordType};
use fk_model::chord_loop::{ChordLoop, LOOP_TPQ, LoopChord, LoopLight, LoopRequest};
use fk_model::config::{ChordMode, Config};
use fk_model::control::ControlAction;
use fk_model::note::PitchClass;
use fk_model::panel::Panel;
use fk_model::registration::{Bank, FreezeGroup};
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;

use crate::conductor::{Rig, running, two_mains_file};
use crate::support::{
    BAR, BAR_FRAMES, BLOCK, RHYTHM, TPQ, note, render, run, send, settings, style, style_file,
};

const MAIN: Section = Section::Main(Variation::A);
/// The bass part's channel.
const BASS: u8 = 10;
const BEAT: usize = 24_000;

fn c(root: u8) -> Chord {
    Chord {
        root: PitchClass::new(root),
        kind: ChordType::Major,
        bass: None,
    }
}

fn a_loop(bars: u32, chords: &[(u32, u32, u8)]) -> Arc<ChordLoop> {
    Arc::new(ChordLoop {
        bars,
        chords: chords
            .iter()
            .map(|(bar, beat, root)| LoopChord {
                bar: *bar,
                at: beat * LOOP_TPQ,
                chord: c(*root),
            })
            .collect(),
    })
}

fn key(h: &mut RenderHandle, key: u8, on: bool) {
    let message = if on {
        MidiMessage::NoteOn {
            ch: 0,
            key,
            vel: 100,
        }
    } else {
        MidiMessage::NoteOff { ch: 0, key, vel: 0 }
    };
    let e = InputEvent {
        message,
        arrival_us: 0,
    };
    assert!(h.input.push(e).is_ok());
}

/// Strikes and lets go of a major chord in the chord zone.
fn strike(r: &mut Render, h: &mut RenderHandle, root: u8) {
    for k in [0, 4, 7] {
        key(h, 36 + root + k, true);
    }
    quiet_run(r, BLOCK);
    for k in [0, 4, 7] {
        key(h, 36 + root + k, false);
    }
}

fn quiet_run(r: &mut Render, frames: usize) {
    use fk_backends::AudioCallback;
    let mut buf = [0.0f32; 2 * BLOCK];
    let mut left = frames;
    while left > 0 {
        let n = left.min(BLOCK);
        assert_no_alloc(|| r.process(&mut buf[..2 * n], n, 2));
        left -= n;
    }
}

fn request(h: &mut RenderHandle, r: Request) {
    send(h, RenderCommand::Transport(r));
}

/// A one-bar main with a bass note on every beat, stopped.
fn with_bass() -> (Render, RenderHandle) {
    let (mut r, mut h) = render();
    let events = (0..4).flat_map(|b| note(BASS, 36, b * TPQ, 240)).collect();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(MAIN, BAR, events)])),
    );
    request(&mut h, Request::SetSyncStart(false));
    run(&mut r, BLOCK);
    (r, h)
}

/// The bass part's notes: the beat they start on and their pitch class.
fn bass(r: &mut Render, from: u64) -> Vec<(u64, u8)> {
    let out = r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT)
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOn { ch: BASS, key, vel } if vel > 0 => {
                Some(((e.frame - from + 2) / BEAT as u64, key % 12))
            }
            _ => None,
        })
        .collect();
    r.clear_event_log();
    out
}

fn view(h: &RenderHandle) -> LoopView {
    LoopView::from_bits(h.telemetry.chord_loop())
}

fn start_loop(r: &mut Render, h: &mut RenderHandle, l: &Arc<ChordLoop>) -> u64 {
    send(h, RenderCommand::LoadChordLoop(Arc::clone(l), 0));
    send(h, RenderCommand::ChordLoop(LoopRequest::Loop));
    request(h, Request::StartStop);
    r.clear_event_log();
    BLOCK as u64
}

#[test]
fn r77_the_loop_plays_its_chords_on_the_beat() {
    let (mut r, mut h) = with_bass();
    let l = a_loop(2, &[(0, 0, 0), (0, 2, 5), (1, 0, 7), (1, 3, 2)]);
    let from = start_loop(&mut r, &mut h, &l);
    quiet_run(&mut r, 3 * BAR_FRAMES as usize - BLOCK);
    let want = [0, 0, 5, 5, 7, 7, 7, 2, 0, 0, 5, 5];
    let want: Vec<(u64, u8)> = (0..).zip(want).collect();
    assert_eq!(bass(&mut r, from), want);
    let v = view(&h);
    assert_eq!((v.looping, v.bar, v.bars), (LoopLight::On, 1, 2));
    assert_eq!(v.next, 7 * 64 + 1, "G comes next");
}

#[test]
fn r77_a_chord_changes_on_its_frame_under_a_sounding_note() {
    let (mut r, mut h) = render();
    let events = note(BASS, 36, 0, BAR - 10).to_vec();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(MAIN, BAR, events)])),
    );
    let from = start_loop(&mut r, &mut h, &a_loop(1, &[(0, 0, 0), (0, 1, 7)]));
    quiet_run(&mut r, 2 * BEAT);
    let change = r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT && e.frame > 100)
        .map(|e| e.frame)
        .next()
        .unwrap_or(0);
    let _ = from;
    assert!(change.abs_diff(BEAT as u64) <= 1, "{change}");
}

#[test]
fn r75_a_recording_plays_again_and_comes_back() {
    let (mut r, mut h) = with_bass();
    strike(&mut r, &mut h, 0);
    send(&mut h, RenderCommand::ChordLoop(LoopRequest::Record));
    request(&mut h, Request::StartStop);
    r.clear_event_log();
    // A little late on beat 3 of bar 1 and ahead of bar 2.
    quiet_run(&mut r, 2 * BEAT + 1000);
    assert_eq!(view(&h).recording, LoopLight::On);
    strike(&mut r, &mut h, 5);
    quiet_run(&mut r, 2 * BEAT - 3000);
    strike(&mut r, &mut h, 7);
    send(&mut h, RenderCommand::ChordLoop(LoopRequest::Loop));
    quiet_run(&mut r, 3000);
    let v = view(&h);
    assert_eq!((v.recording, v.looping), (LoopLight::Off, LoopLight::On));
    let recorded = std::iter::from_fn(|| h.garbage.pop().ok()).find_map(|g| match g {
        Garbage::RecordedLoop(l, _) => Some(l),
        _ => None,
    });
    assert_eq!(recorded, Some(a_loop(1, &[(0, 0, 0), (0, 2, 5)])));
    assert_eq!(r.chord(), Some(c(0)), "the G was the loop coming round");
}

#[test]
fn r76_transposing_moves_the_loop() {
    let (mut r, mut h) = with_bass();
    start_loop(&mut r, &mut h, &a_loop(1, &[(0, 0, 0), (0, 2, 5)]));
    request(&mut h, Request::SetTranspose(2));
    quiet_run(&mut r, BLOCK);
    assert_eq!(r.chord(), Some(c(2)));
    quiet_run(&mut r, 2 * BEAT);
    assert_eq!(r.chord(), Some(c(7)));
    // Recorded transposed, it is kept as played.
    let (mut r, mut h) = with_bass();
    request(&mut h, Request::SetTranspose(2));
    strike(&mut r, &mut h, 0);
    assert_eq!(r.chord(), Some(c(2)));
    send(&mut h, RenderCommand::ChordLoop(LoopRequest::Record));
    request(&mut h, Request::StartStop);
    quiet_run(&mut r, BLOCK);
    send(&mut h, RenderCommand::ChordLoop(LoopRequest::Loop));
    quiet_run(&mut r, 4 * BEAT);
    let recorded = std::iter::from_fn(|| h.garbage.pop().ok()).find_map(|g| match g {
        Garbage::RecordedLoop(l, _) => Some(l),
        _ => None,
    });
    assert_eq!(recorded, Some(a_loop(1, &[(0, 0, 0)])));
}

#[test]
fn r78_the_left_hand_is_free_while_the_loop_plays() {
    for mode in [
        ChordMode::Fingered,
        ChordMode::SingleFinger,
        ChordMode::FullKeyboard,
    ] {
        let mut s = settings();
        s.arranger.chord_mode = mode;
        s.arranger.left_hold = false;
        let (mut r, mut h) = Render::new(&s);
        send(
            &mut h,
            RenderCommand::LoadStyle(style(vec![(MAIN, BAR, Vec::new())])),
        );
        request(&mut h, Request::SetSyncStop(true));
        send(
            &mut h,
            RenderCommand::LoadChordLoop(a_loop(1, &[(0, 0, 5)]), 0),
        );
        // Sync start from the keys, which stay down.
        for k in [36, 40, 43] {
            key(&mut h, k, true);
        }
        request(&mut h, Request::SetSyncStart(true));
        quiet_run(&mut r, 40 * BLOCK);
        assert!(r.position().is_some(), "{mode:?}: sync start");
        assert_eq!(r.chord(), Some(c(0)), "{mode:?}");
        send(&mut h, RenderCommand::ChordLoop(LoopRequest::Loop));
        quiet_run(&mut r, 4 * BEAT);
        assert_eq!(r.chord(), Some(c(5)), "{mode:?}");
        r.clear_event_log();
        for k in [36, 40, 43] {
            key(&mut h, k, false);
        }
        for k in [38, 42, 45] {
            key(&mut h, k, true);
        }
        quiet_run(&mut r, 40 * BLOCK);
        assert_eq!(r.chord(), Some(c(5)), "{mode:?}");
        assert!(r.position().is_some(), "{mode:?}: sync stop must not act");
        let right: Vec<u8> = r
            .event_log()
            .iter()
            .filter(|e| usize::from(e.group) == KEYBOARD)
            .filter_map(|e| match e.msg {
                MidiMessage::NoteOn { ch: 0, key, .. } => Some(key),
                _ => None,
            })
            .collect();
        assert_eq!(right, [38, 42, 45], "{mode:?}: the right part sounds");
        // Off at once: the chord holds, and the next one is the hand's.
        for k in [38, 42, 45] {
            key(&mut h, k, false);
        }
        quiet_run(&mut r, BLOCK);
        send(&mut h, RenderCommand::ChordLoop(LoopRequest::Loop));
        quiet_run(&mut r, BLOCK);
        assert_eq!(r.chord(), Some(c(5)), "{mode:?}");
        for k in [43, 47, 50] {
            key(&mut h, k, true);
        }
        quiet_run(&mut r, 40 * BLOCK);
        assert_eq!(r.chord(), Some(c(7)), "{mode:?}");
    }
}

/// The chords the render told of since the last call.
fn news(h: &mut RenderHandle) -> Vec<Option<Chord>> {
    std::iter::from_fn(|| h.events.pop().ok())
        .filter_map(|e| match e {
            RenderEvent::ChordChanged(c) => Some(c),
            _ => None,
        })
        .collect()
}

#[test]
fn r78_keys_around_the_bar_line_change_nothing_after_it() {
    let mut s = settings();
    s.arranger.chord_mode = ChordMode::SingleFinger;
    s.arranger.left_hold = false;
    let (mut r, mut h) = Render::new(&s);
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(MAIN, BAR, Vec::new())])),
    );
    send(
        &mut h,
        RenderCommand::LoadChordLoop(a_loop(1, &[(0, 0, 5)]), 0),
    );
    request(&mut h, Request::StartStop);
    quiet_run(&mut r, 4 * BEAT - 2 * BLOCK);
    send(&mut h, RenderCommand::ChordLoop(LoopRequest::Loop));
    // Read a chord window later: the loop plays by then.
    for k in [36, 40, 43] {
        key(&mut h, k, true);
    }
    quiet_run(&mut r, 40 * BLOCK);
    assert_eq!(news(&mut h), [Some(c(5))]);
    for k in [36, 40, 43] {
        key(&mut h, k, false);
    }
    quiet_run(&mut r, 4 * BLOCK);
    assert_eq!(news(&mut h), []);
}

#[test]
fn r79_the_section_starts_again_at_once() {
    let (mut r, mut h) = render();
    let mut events = note(RHYTHM, 36, 0, 240).to_vec();
    events.extend(note(RHYTHM, 38, 2 * TPQ, BAR));
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(MAIN, 2 * BAR, events)])),
    );
    request(&mut h, Request::StartStop);
    quiet_run(&mut r, 5 * BEAT);
    assert_eq!(r.position(), Some((MAIN, 2, 2)));
    r.clear_event_log();
    request(&mut h, Request::RestartSection);
    quiet_run(&mut r, BLOCK);
    assert_eq!(r.position(), Some((MAIN, 1, 1)));
    let msgs: Vec<_> = r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT)
        .map(|e| e.msg)
        .collect();
    assert!(
        matches!(
            msgs.as_slice(),
            [
                MidiMessage::NoteOff { key: 38, .. },
                MidiMessage::NoteOn { key: 36, .. }
            ]
        ),
        "{msgs:?}"
    );
}

#[test]
fn accompaniment_off_the_loop_keeps_its_place() {
    let (mut r, mut h) = with_bass();
    start_loop(&mut r, &mut h, &a_loop(2, &[(0, 0, 0), (1, 0, 7)]));
    request(&mut h, Request::Accompaniment(false));
    quiet_run(&mut r, 4 * BEAT);
    assert_eq!(r.chord(), None);
    request(&mut h, Request::Accompaniment(true));
    quiet_run(&mut r, 2 * BLOCK);
    assert_eq!(r.chord(), Some(c(7)));
}

#[test]
fn replaced_loops_leave_through_the_garbage_queue() {
    let (mut r, mut h) = with_bass();
    let loops: Vec<_> = (1..6).map(|n| a_loop(n, &[(0, 0, 0)])).collect();
    start_loop(&mut r, &mut h, &loops[0]);
    quiet_run(&mut r, BLOCK);
    for l in &loops[1..] {
        send(&mut h, RenderCommand::LoadChordLoop(Arc::clone(l), 0));
    }
    quiet_run(&mut r, 4 * BEAT + 8 * BLOCK);
    assert_eq!(view(&h).bars, 5);
    while h.garbage.pop().is_ok() {}
    let held: Vec<_> = loops.iter().map(Arc::strong_count).collect();
    assert_eq!(held, [1, 1, 1, 1, 2]);
}

// The conductor.

fn act(rig: &mut Rig, a: ControlAction) {
    rig.send(Command::Control(a));
    rig.tick(10);
    rig.tick(10);
}

fn rig_with(cfg: Config) -> Rig {
    let mut rig = Rig::new(cfg);
    let r = rig.file("R.sty", &two_mains_file());
    rig.send(Command::SetBanks(vec![Bank::new("One")]));
    rig.send(Command::SetMixes(fk_model::mixer::MixMemory::default()));
    rig.send(Command::RestorePanel(None));
    rig.send(Command::OpenStyle(r));
    rig.tick(10);
    rig.tick(10);
    rig
}

fn rig_key(rig: &mut Rig, key: u8, on: bool) {
    let vel = if on { 100 } else { 0 };
    let message = MidiMessage::NoteOn { ch: 0, key, vel };
    assert!(
        rig.input
            .push(InputEvent {
                message,
                arrival_us: 0
            })
            .is_ok()
    );
}

/// Records one bar of the major chord on `root` and leaves the style
/// playing the loop.
fn record(rig: &mut Rig, root: u8) {
    for k in [0, 4, 7] {
        rig_key(rig, 36 + root + k, true);
    }
    rig.tick(10);
    for k in [0, 4, 7] {
        rig_key(rig, 36 + root + k, false);
    }
    rig.tick(10);
    act(rig, ControlAction::ChordRecord);
    if !running(rig) {
        act(rig, ControlAction::StartStop);
    } else {
        run(&mut rig.r, BAR_FRAMES as usize);
    }
    act(rig, ControlAction::ChordRecord);
    run(&mut rig.r, BAR_FRAMES as usize);
    rig.tick(10);
}

fn rig_view(rig: &Rig) -> LoopView {
    LoopView::from_bits(rig.h.telemetry.chord_loop())
}

fn stop(rig: &mut Rig) {
    rig.send(Command::Transport(Request::StopNow));
    rig.tick(10);
}

fn store(rig: &mut Rig, slot: usize, chord_loop: bool) {
    rig.send(Command::StoreRegistration {
        slot,
        name: "x".into(),
        chord_loop,
    });
    rig.tick(10);
}

fn stored(rig: &Rig, slot: usize) -> Option<ChordLoop> {
    rig.snap().banks[0].slots[slot]
        .as_ref()
        .and_then(|r| r.chord_loop.clone())
}

#[test]
fn r80_a_registration_keeps_the_loop_and_brings_it_back() {
    let mut rig = rig_with(Config::default());
    record(&mut rig, 5);
    assert_eq!(
        rig.snap()
            .chord_loop
            .as_ref()
            .map(|l| (l.chords.bars, l.fresh)),
        Some((1, true))
    );
    store(&mut rig, 0, true);
    store(&mut rig, 1, false);
    assert_eq!(stored(&rig, 0), Some((*a_loop(1, &[(0, 0, 5)])).clone()));
    assert_eq!(stored(&rig, 1), None);
    // Another one is recorded, though the first plays.
    act(&mut rig, ControlAction::ChordLoop);
    record(&mut rig, 7);
    assert_eq!(rig.r.chord(), Some(c(7)));
    act(&mut rig, ControlAction::Registration(1));
    assert_eq!(rig.snap().chord_loop.as_ref().map(|l| l.fresh), Some(false));
    run(&mut rig.r, BAR_FRAMES as usize);
    assert_eq!(rig.r.chord(), Some(c(7)), "none leaves the loop alone");
    act(&mut rig, ControlAction::Registration(0));
    run(&mut rig.r, BAR_FRAMES as usize);
    assert_eq!(rig.r.chord(), Some(c(5)));
}

#[test]
fn r80_recalled_with_the_loop_off_it_is_ready_and_off() {
    let mut rig = rig_with(Config::default());
    record(&mut rig, 5);
    store(&mut rig, 0, true);
    act(&mut rig, ControlAction::ChordLoop);
    act(&mut rig, ControlAction::Registration(0));
    let v = rig_view(&rig);
    assert_eq!((v.looping, v.bars), (LoopLight::Off, 1));
}

#[test]
fn r80_the_frozen_style_group_leaves_the_loop_alone() {
    let mut rig = rig_with(Config::default());
    record(&mut rig, 5);
    store(&mut rig, 0, true);
    act(&mut rig, ControlAction::ChordLoop);
    record(&mut rig, 7);
    let mut cfg = (*rig.snap().config).clone();
    cfg.registration.freeze = vec![FreezeGroup::Style];
    rig.send(Command::SetConfig(Box::new(cfg)));
    act(&mut rig, ControlAction::Registration(0));
    run(&mut rig.r, BAR_FRAMES as usize);
    assert_eq!(rig.r.chord(), Some(c(7)));
}

#[test]
fn r80_storing_from_a_control_keeps_the_loop_when_it_is_this_tunes() {
    let mut rig = rig_with(Config::default());
    let store_at = |rig: &mut Rig, slot| {
        act(rig, ControlAction::StoreMode);
        act(rig, ControlAction::Registration(slot));
    };
    record(&mut rig, 5);
    act(&mut rig, ControlAction::ChordLoop);
    store_at(&mut rig, 0);
    assert!(stored(&rig, 0).is_some(), "just recorded");
    act(&mut rig, ControlAction::Registration(0));
    store_at(&mut rig, 1);
    assert!(stored(&rig, 1).is_none(), "off, and from another recall");
    act(&mut rig, ControlAction::ChordLoop);
    store_at(&mut rig, 2);
    assert!(stored(&rig, 2).is_some(), "on");
}

#[test]
fn r80_the_panel_brings_the_loop_back_off() {
    let mut rig = rig_with(Config::default());
    record(&mut rig, 5);
    for _ in 0..25 {
        rig.tick(100);
    }
    let panel = (*rig.snap().panel).clone();
    assert!(panel.chord_loop.is_some());
    let mut next = Rig::new(Config::default());
    next.send(Command::SetBanks(vec![Bank::new("One")]));
    next.send(Command::RestorePanel(Some(Box::new(Panel {
        style: None,
        ..panel
    }))));
    next.tick(10);
    next.tick(10);
    let v = rig_view(&next);
    assert_eq!((v.looping, v.bars), (LoopLight::Off, 1));
    assert_eq!(
        next.snap().chord_loop.as_ref().map(|l| l.fresh),
        Some(false)
    );
}

#[test]
fn a_preview_leaves_the_loop_waiting() {
    let mut rig = rig_with(Config::default());
    record(&mut rig, 5);
    stop(&mut rig);
    let b = rig.file("B.sty", &style_file());
    rig.send(Command::Preview(Some(b)));
    for _ in 0..3 {
        rig.tick(10);
    }
    assert!(running(&rig));
    assert_eq!(rig.r.chord(), Some(c(0)), "the preview's own chord");
    act(&mut rig, ControlAction::ChordRecord);
    assert_eq!(rig_view(&rig).recording, LoopLight::Off);
    rig.send(Command::Preview(None));
    for _ in 0..3 {
        rig.tick(10);
    }
    assert_eq!(rig_view(&rig).looping, LoopLight::Waiting);
    act(&mut rig, ControlAction::StartStop);
    assert_eq!(rig.r.chord(), Some(c(5)));
}

#[test]
fn the_most_bars_can_change_while_playing() {
    let mut rig = rig_with(Config::default());
    let mut cfg = (*rig.snap().config).clone();
    cfg.chord_loop.max_bars = 1;
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    act(&mut rig, ControlAction::ChordRecord);
    for k in [36, 40, 43] {
        rig_key(&mut rig, k, true);
    }
    rig.tick(10);
    if !running(&rig) {
        act(&mut rig, ControlAction::StartStop);
    }
    run(&mut rig.r, BAR_FRAMES as usize);
    assert_eq!(rig_view(&rig).looping, LoopLight::On);
}

#[test]
fn r80_a_recall_right_after_a_recording_closes_keeps_the_recalled_loop() {
    let mut rig = rig_with(Config::default());
    record(&mut rig, 5);
    store(&mut rig, 0, true);
    act(&mut rig, ControlAction::ChordLoop);
    for k in [43, 47, 50] {
        rig_key(&mut rig, k, true);
    }
    rig.tick(10);
    act(&mut rig, ControlAction::ChordRecord);
    run(&mut rig.r, BAR_FRAMES as usize);
    act(&mut rig, ControlAction::ChordRecord);
    // It closes, and the conductor hears of the recall first.
    run(&mut rig.r, BAR_FRAMES as usize);
    act(&mut rig, ControlAction::Registration(0));
    run(&mut rig.r, BAR_FRAMES as usize);
    rig.tick(10);
    assert_eq!(rig.r.chord(), Some(c(5)));
    assert_eq!(rig.snap().chord_loop.as_ref().map(|l| l.fresh), Some(false));
    store(&mut rig, 1, true);
    assert_eq!(stored(&rig, 1), Some((*a_loop(1, &[(0, 0, 5)])).clone()));
    for k in [43, 47, 50] {
        rig_key(&mut rig, k, false);
    }
    // Another recording still has a blank to go in.
    act(&mut rig, ControlAction::ChordLoop);
    record(&mut rig, 2);
    assert_eq!(rig.r.chord(), Some(c(2)));
}

#[test]
fn r80_storing_again_in_the_loops_own_slot_keeps_it() {
    let mut rig = rig_with(Config::default());
    record(&mut rig, 5);
    store(&mut rig, 0, true);
    act(&mut rig, ControlAction::ChordLoop);
    act(&mut rig, ControlAction::Registration(0));
    for slot in [0, 1] {
        act(&mut rig, ControlAction::StoreMode);
        act(&mut rig, ControlAction::Registration(slot));
    }
    assert!(stored(&rig, 0).is_some());
    assert!(stored(&rig, 1).is_none());
}

#[test]
fn r35_harmony_follows_the_loops_chord_under_a_note_struck_ahead() {
    let mut s = settings();
    s.arranger.harmony.enabled = true;
    s.arranger.harmony.kind = fk_model::harmony::HarmonyType::Duet;
    let (mut r, mut h) = Render::new(&s);
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(MAIN, BAR, Vec::new())])),
    );
    start_loop(&mut r, &mut h, &a_loop(1, &[(0, 0, 0), (0, 2, 5)]));
    quiet_run(&mut r, 2 * BEAT - 4 * BLOCK);
    r.clear_event_log();
    key(&mut h, 77, true);
    quiet_run(&mut r, 8 * BLOCK);
    let sounding = |r: &Render| {
        let mut on = std::collections::BTreeSet::new();
        for e in r.event_log() {
            match e.msg {
                MidiMessage::NoteOn { ch: 0, key, vel } if vel > 0 => on.insert(key),
                MidiMessage::NoteOn { ch: 0, key, .. }
                | MidiMessage::NoteOff { ch: 0, key, .. } => on.remove(&key),
                _ => false,
            };
        }
        on.into_iter().collect::<Vec<_>>()
    };
    assert_eq!(r.chord(), Some(c(5)));
    assert_eq!(sounding(&r), [72, 77], "C under F, not C major's E");
}

#[test]
fn a_restart_keeps_the_style_editors_times_going_forward() {
    let (mut r, mut h) = with_bass();
    request(&mut h, Request::StartStop);
    send(&mut h, RenderCommand::SetEditorTap(Some(2)));
    quiet_run(&mut r, 2 * BEAT);
    key(&mut h, 60, true);
    quiet_run(&mut r, BLOCK);
    request(&mut h, Request::RestartSection);
    quiet_run(&mut r, BLOCK);
    key(&mut h, 60, false);
    quiet_run(&mut r, BLOCK);
    let times: Vec<(u32, u32)> = std::iter::from_fn(|| h.events.pop().ok())
        .filter_map(|e| match e {
            RenderEvent::EditorNote { tick, lap, .. } => Some((lap, tick)),
            _ => None,
        })
        .collect();
    assert!(times.len() == 2 && times[0] < times[1], "{times:?}");
}
