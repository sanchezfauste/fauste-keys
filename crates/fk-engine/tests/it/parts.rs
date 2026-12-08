use fk_engine::{ACCOMPANIMENT, InputEvent, Render, RenderCommand, RenderHandle};
use fk_midi::MidiMessage;
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;
use fk_style::{StyleEvent, StyleEventKind};

use crate::support::{
    BAR, BAR_FRAMES, BLOCK, RHYTHM, note, note_frames, render, run, send, settings, style,
    style_with_setup,
};

const A: Variation = Variation::A;
/// The bass part's channel (0-based): part 2.
const BASS: u8 = 10;

fn req(h: &mut RenderHandle, r: Request) {
    send(h, RenderCommand::Transport(r));
}

fn keys(h: &mut RenderHandle, keys: &[u8], down: bool) {
    for &key in keys {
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

/// The accompaniment group's messages on `ch`.
fn on_channel(r: &Render, ch: u8) -> Vec<MidiMessage> {
    r.event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT)
        .map(|e| e.msg)
        .filter(|m| match *m {
            MidiMessage::NoteOn { ch: c, .. }
            | MidiMessage::NoteOff { ch: c, .. }
            | MidiMessage::ControlChange { ch: c, .. }
            | MidiMessage::ProgramChange { ch: c, .. } => c == ch,
            _ => false,
        })
        .collect()
}

fn ons(r: &Render, ch: u8) -> Vec<u8> {
    on_channel(r, ch)
        .into_iter()
        .filter_map(|m| match m {
            MidiMessage::NoteOn { key, vel, .. } if vel > 0 => Some(key),
            _ => None,
        })
        .collect()
}

fn offs(r: &Render, ch: u8) -> Vec<u8> {
    on_channel(r, ch)
        .into_iter()
        .filter_map(|m| match m {
            MidiMessage::NoteOff { key, .. } => Some(key),
            _ => None,
        })
        .collect()
}

/// Loads a one-section style, plays `chord` (chord-zone keys) and starts.
fn play(events: Vec<StyleEvent>, chord: &[u8]) -> (Render, RenderHandle) {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(Section::Main(A), BAR, events)])),
    );
    req(&mut h, Request::SetSyncStart(false));
    keys(&mut h, chord, true);
    run(&mut r, BLOCK);
    req(&mut h, Request::StartStop);
    (r, h)
}

#[test]
fn rhythm_parts_are_never_transposed() {
    let events = [note(8, 60, 0, 100), note(RHYTHM, 61, 0, 100)].concat();
    let (mut r, _h) = play(events, &[41, 45, 48]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, 8), vec![60]);
    assert_eq!(ons(&r, RHYTHM), vec![61]);
}

#[test]
fn stand_in_moves_by_the_root() {
    // F major: +5; G major: −5; B major: −1.
    for (chord, want) in [([41, 45, 48], 53), ([43, 47, 50], 43), ([35, 39, 42], 47)] {
        let (mut r, _h) = play(note(BASS, 48, 0, 100).to_vec(), &chord);
        run(&mut r, BAR_FRAMES as usize / 2);
        assert_eq!(ons(&r, BASS), vec![want], "chord {chord:?}");
    }
}

#[test]
fn r2b_without_chord_only_rhythm_plays() {
    let events = [note(RHYTHM, 61, 0, 100), note(BASS, 48, 0, 100)].concat();
    let (mut r, _h) = play(events, &[]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, RHYTHM), vec![61]);
    assert_eq!(ons(&r, BASS), Vec::<u8>::new());
}

#[test]
fn r2b_accompaniment_off_releases_the_other_parts() {
    let events = [note(RHYTHM, 61, 0, 1800), note(BASS, 48, 0, 1800)].concat();
    let (mut r, mut h) = play(events, &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 4);
    req(&mut h, Request::Accompaniment(false));
    run(&mut r, BLOCK);
    assert_eq!(offs(&r, BASS), vec![48]);
    assert_eq!(offs(&r, RHYTHM), Vec::<u8>::new());
    assert_eq!(r.chord(), None);
}

#[test]
fn r26_mute_releases_and_silences_but_keeps_position() {
    let events = [note(BASS, 48, 0, 1800), note(RHYTHM, 61, 0, 100)].concat();
    let (mut r, mut h) = play(events, &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 4);
    req(&mut h, Request::ToggleMute(2));
    run(&mut r, BLOCK);
    assert_eq!(offs(&r, BASS), vec![48]);
    run(&mut r, BAR_FRAMES as usize);
    // Muted: the second bar's bass note does not play; the rhythm does.
    assert_eq!(ons(&r, BASS), vec![48]);
    assert_eq!(ons(&r, RHYTHM), vec![61, 61]);
    req(&mut h, Request::ToggleMute(2));
    run(&mut r, BAR_FRAMES as usize);
    assert_eq!(ons(&r, BASS), vec![48, 48]);
}

#[test]
fn chord_change_releases_by_the_played_key() {
    let (mut r, mut h) = play(note(BASS, 48, 0, 960).to_vec(), &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 4);
    keys(&mut h, &[36, 40, 43], false);
    keys(&mut h, &[41, 45, 48], true);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, BASS), vec![48]);
    assert_eq!(offs(&r, BASS), vec![48]);
}

#[test]
fn full_sounding_table_releases_the_oldest() {
    let mut s = settings();
    s.sounding_notes_per_part = 8;
    let (mut r, mut h) = Render::new(&s);
    let events: Vec<StyleEvent> = (0..10u8)
        .map(|i| StyleEvent {
            tick: u32::from(i),
            kind: StyleEventKind::Channel(MidiMessage::NoteOn {
                ch: RHYTHM,
                key: 60 + i,
                vel: 100,
            }),
        })
        .collect();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(Section::Main(A), BAR, events)])),
    );
    req(&mut h, Request::StartStop);
    run(&mut r, BLOCK * 4);
    assert_eq!(offs(&r, RHYTHM), vec![60, 61]);
    assert_eq!(ons(&r, RHYTHM).len(), 10);
}

#[test]
fn r33_setup_applied_on_load_and_start() {
    let (mut r, mut h) = render();
    let setup = vec![
        StyleEvent {
            tick: 0,
            kind: StyleEventKind::Channel(MidiMessage::ProgramChange {
                ch: RHYTHM,
                program: 5,
            }),
        },
        StyleEvent {
            tick: 0,
            kind: StyleEventKind::Channel(MidiMessage::ControlChange {
                ch: BASS,
                cc: 7,
                value: 90,
            }),
        },
        StyleEvent {
            tick: 0,
            kind: StyleEventKind::SysEx(vec![0x7E, 0x7F, 0x09, 0x01, 0xF7]),
        },
    ];
    send(
        &mut h,
        RenderCommand::LoadStyle(style_with_setup(
            setup,
            vec![(Section::Main(A), BAR, Vec::new())],
        )),
    );
    run(&mut r, BLOCK);
    let pc = MidiMessage::ProgramChange {
        ch: RHYTHM,
        program: 5,
    };
    let cc = MidiMessage::ControlChange {
        ch: BASS,
        cc: 7,
        value: 90,
    };
    assert_eq!(on_channel(&r, RHYTHM), vec![pc]);
    assert_eq!(on_channel(&r, BASS), vec![cc]);
    assert_eq!(h.telemetry.sysex_ignored(), 1);
    req(&mut h, Request::StartStop);
    run(&mut r, BLOCK);
    assert_eq!(on_channel(&r, RHYTHM), vec![pc, pc]);
    assert_eq!(h.telemetry.sysex_ignored(), 2);
}

#[test]
fn foreign_channel_events_are_counted() {
    let events = [note(0, 60, 0, 100), note(RHYTHM, 61, 0, 100)].concat();
    let (mut r, h) = play(events, &[]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(note_frames(&r, 60), Vec::<u64>::new());
    // The note-on and its note-off.
    assert_eq!(h.telemetry.foreign_channel_events(), 2);
}

#[test]
fn r25_transpose_moves_a_held_chord() {
    let (mut r, mut h) = play(note(BASS, 48, 0, 100).to_vec(), &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 2);
    req(&mut h, Request::Transpose(2));
    run(&mut r, BAR_FRAMES as usize);
    assert_eq!(
        r.chord().map(|c| c.root.get()),
        Some(2),
        "the held C chord follows the transpose to D"
    );
    assert_eq!(ons(&r, BASS), vec![48, 50]);
}
