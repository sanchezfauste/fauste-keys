//! Phrase pads in the render (Phase 5 design §5.4, R38, R39).

use std::sync::Arc;

use fk_engine::pads::{PadRequest, Phrase};
use fk_engine::{InputEvent, KEYBOARD, Render, RenderCommand, RenderHandle};
use fk_midi::MidiMessage;
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;
use fk_model::zones::{KeyboardPart, PartsMask, ZoneSettings};

use crate::support::{BLOCK, note, render, run, send, style};

/// 120 BPM at 48 kHz.
const BEAT: u64 = 24_000;
const BAR: u64 = 4 * BEAT;

/// A one-bar phrase: key `key` on each beat, an eighth long.
fn phrase(key: u8, drum: bool) -> Arc<Phrase> {
    let mut events = Vec::new();
    for beat in 0..4u64 {
        events.push((
            beat * 480,
            MidiMessage::NoteOn {
                ch: 0,
                key,
                vel: 100,
            },
        ));
        events.push((
            beat * 480 + 240,
            MidiMessage::NoteOff { ch: 0, key, vel: 0 },
        ));
    }
    Arc::new(Phrase {
        tpq: 480,
        bar: 1920,
        length: 1920,
        events,
        bank: 0,
        program: 0,
        drum,
    })
}

fn set_pad(h: &mut RenderHandle, looped: bool, p: Arc<Phrase>) {
    send(
        h,
        RenderCommand::SetPad {
            pad: 0,
            phrase: Some(p),
            looped,
            transpose: true,
        },
    );
    send(h, RenderCommand::Transport(Request::SetTempo(12_000)));
}

fn press(h: &mut RenderHandle) {
    send(h, RenderCommand::Pad(PadRequest::Press(0)));
}

/// The pad's note-ons (channel 5) since the start: frame and key.
fn pad_ons(r: &Render) -> Vec<(u64, u8)> {
    r.event_log()
        .iter()
        .filter(|e| usize::from(e.group) == KEYBOARD)
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOn { ch: 4, key, vel } if vel > 0 => Some((e.frame, key)),
            _ => None,
        })
        .collect()
}

fn pad_offs(r: &Render) -> Vec<u8> {
    r.event_log()
        .iter()
        .filter(|e| usize::from(e.group) == KEYBOARD)
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOff { ch: 4, key, .. } => Some(key),
            _ => None,
        })
        .collect()
}

fn running_style(h: &mut RenderHandle) {
    let events = [note(9, 36, 0, 100), note(9, 38, 960, 100)].concat();
    send(
        h,
        RenderCommand::LoadStyle(style(vec![(Section::Main(Variation::A), 1920, events)])),
    );
    send(h, RenderCommand::Transport(Request::SetTempo(12_000)));
    send(h, RenderCommand::Transport(Request::StartStop));
}

#[test]
fn r39_a_pad_starts_at_once_when_the_style_is_stopped() {
    let (mut r, mut h) = render();
    set_pad(&mut h, false, phrase(60, false));
    press(&mut h);
    run(&mut r, BLOCK);
    assert_eq!(pad_ons(&r), vec![(0, 60)]);
}

#[test]
fn r39_a_pad_waits_for_the_next_beat_while_the_style_runs() {
    let (mut r, mut h) = render();
    running_style(&mut h);
    set_pad(&mut h, false, phrase(60, false));
    run(&mut r, 5_000);
    press(&mut h);
    run(&mut r, BEAT as usize);
    let ons = pad_ons(&r);
    let first = ons.first().map(|o| o.0).unwrap_or(0);
    assert!((BEAT..BEAT + BLOCK as u64).contains(&first), "{ons:?}");
}

#[test]
fn r39_a_once_pad_plays_its_phrase_and_a_looped_one_repeats() {
    let (mut r, mut h) = render();
    set_pad(&mut h, false, phrase(60, false));
    press(&mut h);
    run(&mut r, 2 * BAR as usize);
    assert_eq!(pad_ons(&r).len(), 4);
    let (mut r, mut h) = render();
    set_pad(&mut h, true, phrase(60, false));
    press(&mut h);
    run(&mut r, 2 * BAR as usize);
    assert_eq!(pad_ons(&r).len(), 8);
}

#[test]
fn r39_pressing_again_stops_it_at_the_end_of_the_bar() {
    let (mut r, mut h) = render();
    set_pad(&mut h, true, phrase(60, false));
    press(&mut h);
    run(&mut r, (BEAT + BEAT / 2) as usize);
    press(&mut h);
    run(&mut r, 2 * BAR as usize);
    let ons = pad_ons(&r);
    assert_eq!(ons.len(), 4, "{ons:?}");
    assert_eq!(pad_offs(&r).len(), 4);
}

#[test]
fn r39_a_pad_stops_with_the_style() {
    let (mut r, mut h) = render();
    running_style(&mut h);
    set_pad(&mut h, true, phrase(60, false));
    run(&mut r, BLOCK);
    press(&mut h);
    run(&mut r, (BEAT + BEAT / 4) as usize);
    send(&mut h, RenderCommand::Transport(Request::StartStop));
    run(&mut r, 2 * BAR as usize);
    let ons = pad_ons(&r).len();
    assert!(ons <= 2, "{ons}");
    assert_eq!(pad_offs(&r).len(), ons);
}

#[test]
fn r38_pad_notes_follow_the_chord_and_end_where_they_started() {
    let (mut r, mut h) = render();
    let mut enabled = PartsMask::default();
    enabled.insert(KeyboardPart::Right1);
    send(
        &mut h,
        RenderCommand::SetZones(ZoneSettings {
            split_point: 54,
            accompaniment: true,
            enabled,
        }),
    );
    send(
        &mut h,
        RenderCommand::Transport(Request::Accompaniment(true)),
    );
    let key = |h: &mut RenderHandle, key: u8, on: bool| {
        let message = if on {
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
    };
    // F major held.
    for k in [41, 45, 48] {
        key(&mut h, k, true);
    }
    set_pad(&mut h, false, phrase(60, false));
    press(&mut h);
    run(&mut r, BLOCK);
    // The chord becomes G before the note ends.
    for k in [41, 45, 48] {
        key(&mut h, k, false);
    }
    for k in [43, 47, 50] {
        key(&mut h, k, true);
    }
    run(&mut r, BEAT as usize);
    let ons = pad_ons(&r);
    assert_eq!(ons.first().map(|o| o.1), Some(65));
    assert_eq!(ons.get(1).map(|o| o.1), Some(55));
    assert_eq!(pad_offs(&r).first(), Some(&65));
}

#[test]
fn r38_drum_phrases_are_never_moved() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::SetChord(Some(fk_model::chord::Chord {
            root: fk_model::note::PitchClass::new(5),
            kind: fk_model::chord::ChordType::Major,
            bass: None,
        })),
    );
    set_pad(&mut h, false, phrase(38, true));
    press(&mut h);
    run(&mut r, BLOCK);
    assert_eq!(pad_ons(&r), vec![(0, 38)]);
}

#[test]
fn panic_ends_pad_notes_and_stops_the_pads() {
    let (mut r, mut h) = render();
    set_pad(&mut h, true, phrase(60, false));
    press(&mut h);
    run(&mut r, BLOCK);
    send(&mut h, RenderCommand::Transport(Request::Panic));
    run(&mut r, BAR as usize);
    assert_eq!(pad_ons(&r).len(), 1);
    assert_eq!(pad_offs(&r), vec![60]);
}

#[test]
fn the_pads_state_is_published() {
    let (mut r, mut h) = render();
    set_pad(&mut h, true, phrase(60, false));
    press(&mut h);
    run(&mut r, BLOCK);
    assert_eq!(h.telemetry.pads() & 0b1, 1);
}

#[test]
fn a_phrase_is_the_files_first_channel_with_notes() {
    use fk_midi::testing::{SmfWriter, meta};
    // Channel 3: program 40 then two notes; channel 1 only a controller.
    let events: Vec<(u32, Vec<u8>)> = vec![
        (0, meta(0x58, &[3, 2, 24, 8])),
        (0, vec![0xB0, 7, 90]),
        (0, vec![0xC2, 40]),
        (0, vec![0x92, 60, 100]),
        (240, vec![0x82, 60, 0]),
        (1200, vec![0x92, 64, 100]),
        (240, vec![0x82, 64, 0]),
    ];
    let bytes = SmfWriter::new(0, 480).track(&events).build();
    let smf = fk_midi::parse_smf(&bytes, usize::MAX).expect("parses");
    let p = Phrase::from_song(&fk_midi::Song::from_smf(&smf)).expect("has notes");
    assert_eq!((p.program, p.drum, p.tpq), (40, false, 480));
    // 3/4: a bar is 1440 ticks; 1920 ticks of events make two bars.
    assert_eq!((p.bar, p.length), (1440, 2880));
    assert_eq!(
        p.events,
        vec![
            (
                0,
                MidiMessage::NoteOn {
                    ch: 0,
                    key: 60,
                    vel: 100
                }
            ),
            (
                240,
                MidiMessage::NoteOff {
                    ch: 0,
                    key: 60,
                    vel: 0
                }
            ),
            (
                1440,
                MidiMessage::NoteOn {
                    ch: 0,
                    key: 64,
                    vel: 100
                }
            ),
            (
                1680,
                MidiMessage::NoteOff {
                    ch: 0,
                    key: 64,
                    vel: 0
                }
            ),
        ]
    );
}

#[test]
fn a_stopped_pad_lets_go_of_its_pedal_and_controllers() {
    let (mut r, mut h) = render();
    let p = Arc::new(Phrase {
        events: vec![
            (
                0,
                MidiMessage::ControlChange {
                    ch: 0,
                    cc: 64,
                    value: 127,
                },
            ),
            (
                0,
                MidiMessage::NoteOn {
                    ch: 0,
                    key: 60,
                    vel: 100,
                },
            ),
            (
                240,
                MidiMessage::NoteOff {
                    ch: 0,
                    key: 60,
                    vel: 0,
                },
            ),
        ],
        ..(*phrase(60, false)).clone()
    });
    set_pad(&mut h, true, p);
    press(&mut h);
    run(&mut r, BLOCK);
    send(&mut h, RenderCommand::Pad(PadRequest::StopAll));
    run(&mut r, BLOCK);
    let log: Vec<MidiMessage> = r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) == KEYBOARD)
        .map(|e| e.msg)
        .collect();
    assert!(
        log.contains(&MidiMessage::ControlChange {
            ch: 4,
            cc: 64,
            value: 0
        }),
        "{log:?}"
    );
    assert!(log.contains(&MidiMessage::ControlChange {
        ch: 4,
        cc: 121,
        value: 0
    }));
}

#[test]
fn a_pad_follows_the_transpose_with_or_without_a_chord() {
    let (mut r, mut h) = render();
    send(&mut h, RenderCommand::Transport(Request::Transpose(2)));
    // No chord held, following the chord.
    set_pad(&mut h, false, phrase(60, false));
    // Pad 2 plays as written: still transposed.
    send(
        &mut h,
        RenderCommand::SetPad {
            pad: 1,
            phrase: Some(phrase(64, false)),
            looped: false,
            transpose: false,
        },
    );
    press(&mut h);
    send(&mut h, RenderCommand::Pad(PadRequest::Press(1)));
    run(&mut r, BLOCK);
    let ons: Vec<(u8, u8)> = r
        .event_log()
        .iter()
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOn { ch, key, vel } if vel > 0 && ch >= 4 => Some((ch, key)),
            _ => None,
        })
        .collect();
    assert_eq!(ons, vec![(4, 62), (5, 66)]);
}
