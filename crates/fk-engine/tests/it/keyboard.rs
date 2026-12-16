use fk_engine::{InputEvent, KEYBOARD, Render, RenderCommand, RenderEvent, RenderHandle};
use fk_midi::MidiMessage;
use fk_model::chord::{Chord, ChordType};
use fk_model::config::ArrangerConfig;
use fk_model::note::PitchClass;
use fk_model::touch::VelocityCurve;
use fk_model::transport::Request;
use fk_model::zones::{KeyboardPart, PartsMask, ZoneSettings};

use crate::support::{BLOCK, render, run, send, settings};

fn input(h: &mut RenderHandle, message: MidiMessage) {
    assert!(
        h.input
            .push(InputEvent {
                message,
                arrival_us: 0
            })
            .is_ok()
    );
}

fn down(h: &mut RenderHandle, key: u8) {
    input(
        h,
        MidiMessage::NoteOn {
            ch: 0,
            key,
            vel: 100,
        },
    );
}

fn up(h: &mut RenderHandle, key: u8) {
    input(h, MidiMessage::NoteOff { ch: 0, key, vel: 0 });
}

fn zones(split_point: u8, parts: &[KeyboardPart]) -> RenderCommand {
    let mut enabled = PartsMask::default();
    for p in parts {
        enabled.insert(*p);
    }
    RenderCommand::SetZones(ZoneSettings {
        split_point,
        accompaniment: true,
        enabled,
    })
}

/// The keyboard group's messages since the last call.
fn played(r: &mut Render) -> Vec<MidiMessage> {
    let out = r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) == KEYBOARD)
        .map(|e| e.msg)
        .collect();
    r.clear_event_log();
    out
}

fn chord(root: u8, kind: ChordType) -> Chord {
    Chord {
        root: PitchClass::new(root),
        kind,
        bass: None,
    }
}

fn accompaniment(h: &mut RenderHandle, on: bool) {
    send(h, RenderCommand::Transport(Request::Accompaniment(on)));
}

#[test]
fn r1_split_routes_right_and_left() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        zones(54, &[KeyboardPart::Right1, KeyboardPart::Left]),
    );
    down(&mut h, 60);
    down(&mut h, 40);
    run(&mut r, BLOCK);
    assert_eq!(
        played(&mut r),
        vec![
            MidiMessage::NoteOn {
                ch: 0,
                key: 60,
                vel: 100
            },
            MidiMessage::NoteOn {
                ch: 3,
                key: 40,
                vel: 100
            },
        ]
    );
}

#[test]
fn r1_right_layers_sound_together() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        zones(54, &[KeyboardPart::Right1, KeyboardPart::Right2]),
    );
    down(&mut h, 60);
    run(&mut r, BLOCK);
    assert_eq!(
        played(&mut r),
        vec![
            MidiMessage::NoteOn {
                ch: 0,
                key: 60,
                vel: 100
            },
            MidiMessage::NoteOn {
                ch: 1,
                key: 60,
                vel: 100
            },
        ]
    );
}

#[test]
fn r2_accompaniment_feeds_chords_without_sound() {
    let (mut r, mut h) = render();
    send(&mut h, zones(54, &[KeyboardPart::Right1]));
    accompaniment(&mut h, true);
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![]);
    assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));
    let mut changed = Vec::new();
    while let Ok(e) = h.events.pop() {
        if let RenderEvent::ChordChanged(c) = e {
            changed.push(c);
        }
    }
    assert_eq!(changed.last(), Some(&Some(chord(0, ChordType::Major))));
}

#[test]
fn r2_without_accompaniment_the_whole_keyboard_plays_right() {
    let (mut r, mut h) = render();
    send(&mut h, zones(54, &[KeyboardPart::Right1]));
    accompaniment(&mut h, false);
    down(&mut h, 40);
    run(&mut r, BLOCK);
    assert_eq!(
        played(&mut r),
        vec![MidiMessage::NoteOn {
            ch: 0,
            key: 40,
            vel: 100
        }]
    );
    assert_eq!(r.chord(), None);
}

#[test]
fn r3_note_off_follows_its_note_on() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        zones(54, &[KeyboardPart::Right1, KeyboardPart::Left]),
    );
    down(&mut h, 50);
    run(&mut r, BLOCK);
    send(&mut h, zones(40, &[KeyboardPart::Right1]));
    send(
        &mut h,
        RenderCommand::SetOctave {
            part: KeyboardPart::Left,
            octave: 1,
        },
    );
    send(&mut h, RenderCommand::Transport(Request::Transpose(3)));
    up(&mut h, 50);
    run(&mut r, BLOCK);
    assert_eq!(
        played(&mut r),
        vec![
            MidiMessage::NoteOn {
                ch: 3,
                key: 50,
                vel: 100
            },
            MidiMessage::NoteOff {
                ch: 3,
                key: 50,
                vel: 0
            },
        ]
    );
}

#[test]
fn r3_octave_shifts_the_part() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::SetOctave {
            part: KeyboardPart::Right1,
            octave: 1,
        },
    );
    down(&mut h, 60);
    run(&mut r, BLOCK);
    assert_eq!(
        played(&mut r),
        vec![MidiMessage::NoteOn {
            ch: 0,
            key: 72,
            vel: 100
        }]
    );
}

#[test]
fn r4_pedals_reach_every_part() {
    let (mut r, mut h) = render();
    for cc in [64, 66, 67] {
        input(
            &mut h,
            MidiMessage::ControlChange {
                ch: 0,
                cc,
                value: 127,
            },
        );
    }
    input(
        &mut h,
        MidiMessage::ControlChange {
            ch: 0,
            cc: 1,
            value: 50,
        },
    );
    run(&mut r, BLOCK);
    let log = played(&mut r);
    for cc in [64, 66, 67] {
        for ch in 0..4 {
            assert!(log.contains(&MidiMessage::ControlChange { ch, cc, value: 127 }));
        }
    }
    let modulation: Vec<_> = log
        .iter()
        .filter(|m| matches!(m, MidiMessage::ControlChange { cc: 1, .. }))
        .collect();
    assert_eq!(
        modulation,
        vec![&MidiMessage::ControlChange {
            ch: 0,
            cc: 1,
            value: 50
        }]
    );
}

#[test]
fn r5_touch_curve_maps_velocity() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::SetTouch(Box::new(VelocityCurve::Fixed(127))),
    );
    input(
        &mut h,
        MidiMessage::NoteOn {
            ch: 0,
            key: 60,
            vel: 30,
        },
    );
    run(&mut r, BLOCK);
    assert_eq!(
        played(&mut r),
        vec![MidiMessage::NoteOn {
            ch: 0,
            key: 60,
            vel: 127
        }]
    );
    assert!(matches!(h.garbage.pop(), Ok(fk_engine::Garbage::Touch(_))));
}

#[test]
fn r6_r7_chord_from_held_keys() {
    let (mut r, mut h) = render();
    // A-C-E-G is A minor seventh (R7: the lowest key's pitch class first).
    for k in [33, 36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), Some(chord(9, ChordType::Minor7)));
    // A key added that makes a set matching nothing keeps the chord (R6):
    // A-C-D#-E-G has both a flat and a natural fifth.
    down(&mut h, 39);
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), Some(chord(9, ChordType::Minor7)));
}

#[test]
fn r11_left_hold_keeps_or_clears() {
    let (mut r, mut h) = render();
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    for k in [36, 40, 43] {
        up(&mut h, k);
    }
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));

    let arranger = ArrangerConfig {
        left_hold: false,
        chord_mode: fk_model::config::ChordMode::Fingered,
        ..ArrangerConfig::default()
    };
    send(&mut h, RenderCommand::SetArranger(arranger));
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    for k in [36, 40, 43] {
        up(&mut h, k);
    }
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), None);
    let mut last = None;
    while let Ok(e) = h.events.pop() {
        if let RenderEvent::ChordChanged(c) = e {
            last = Some(c);
        }
    }
    assert_eq!(last, Some(None));
}

#[test]
fn r12_chord_changes_at_the_next_block() {
    let (mut r, mut h) = render();
    run(&mut r, BLOCK);
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    // One block: the chord is there when it ends.
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));
    assert_eq!(h.telemetry.chord(), 1);
}

#[test]
fn r25_transpose_moves_keys_and_chord() {
    let (mut r, mut h) = render();
    send(&mut h, RenderCommand::Transport(Request::Transpose(2)));
    down(&mut h, 60);
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    assert_eq!(
        played(&mut r),
        vec![MidiMessage::NoteOn {
            ch: 0,
            key: 62,
            vel: 100
        }]
    );
    assert_eq!(r.chord(), Some(chord(2, ChordType::Major)));
}

#[test]
fn input_transpose_applies_before_zones() {
    let mut s = settings();
    s.input_transpose = 12;
    let (mut r, mut h) = Render::new(&s);
    down(&mut h, 50);
    run(&mut r, BLOCK);
    assert_eq!(
        played(&mut r),
        vec![MidiMessage::NoteOn {
            ch: 0,
            key: 62,
            vel: 100
        }]
    );
    assert_eq!(r.chord(), None);
}

#[test]
fn r6_releasing_keys_one_by_one_keeps_the_chord() {
    let (mut r, mut h) = render();
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    for k in [36, 40, 43] {
        up(&mut h, k);
        run(&mut r, BLOCK);
        assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));
    }
}

#[test]
fn panic_forgets_the_held_keys() {
    let (mut r, mut h) = render();
    down(&mut h, 60);
    run(&mut r, BLOCK);
    assert_ne!(h.telemetry.keys(), [0, 0]);
    send(&mut h, RenderCommand::Transport(Request::Panic));
    run(&mut r, BLOCK);
    assert_eq!(h.telemetry.keys(), [0, 0]);
}

fn full_keyboard(h: &mut RenderHandle, window_ms: u16) {
    let arranger = ArrangerConfig {
        chord_mode: fk_model::config::ChordMode::FullKeyboard,
        chord_window_ms: window_ms,
        ..ArrangerConfig::default()
    };
    send(h, RenderCommand::SetArranger(arranger));
}

/// Frames that cover `ms`, rounded up to whole blocks.
fn ms(ms: usize) -> usize {
    (crate::support::SR as usize * ms / 1000).div_ceil(BLOCK) * BLOCK
}

#[test]
fn r9_full_keyboard_chord_follows_both_hands() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        zones(54, &[KeyboardPart::Right1, KeyboardPart::Left]),
    );
    full_keyboard(&mut h, 50);
    // C low, E and G above the split: one chord, all on Right 1.
    for k in [36, 64, 79] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), None, "the window has not ended");
    let notes: Vec<u8> = played(&mut r)
        .into_iter()
        .filter_map(|m| match m {
            MidiMessage::NoteOn { ch: 0, key, .. } => Some(key),
            _ => None,
        })
        .collect();
    assert_eq!(notes, vec![36, 64, 79], "every key sounds Right 1");
    run(&mut r, ms(50));
    assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));
}

#[test]
fn r9_full_keyboard_melody_note_keeps_the_chord() {
    let (mut r, mut h) = render();
    full_keyboard(&mut h, 0);
    for k in [48, 52, 55] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));
    // C-E-G-F# matches no chord: the melody note keeps C.
    down(&mut h, 78);
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));
    // A single note after release is not a chord either.
    for k in [48, 52, 55, 78] {
        up(&mut h, k);
    }
    down(&mut h, 74);
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));
}

#[test]
fn r9_full_keyboard_release_cancels_the_window() {
    let (mut r, mut h) = render();
    full_keyboard(&mut h, 50);
    for k in [48, 52, 55] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    for k in [48, 52, 55] {
        up(&mut h, k);
    }
    run(&mut r, ms(100));
    assert_eq!(r.chord(), None);
}

#[test]
fn r9_full_keyboard_without_accompaniment_splits() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        zones(54, &[KeyboardPart::Right1, KeyboardPart::Left]),
    );
    full_keyboard(&mut h, 0);
    accompaniment(&mut h, false);
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), None);
    assert!(
        played(&mut r)
            .iter()
            .all(|m| matches!(m, MidiMessage::NoteOn { ch: 3, .. }))
    );
}

#[test]
fn r9_full_keyboard_added_note_keeps_the_triad() {
    let (mut r, mut h) = render();
    full_keyboard(&mut h, 0);
    for k in [48, 52, 55] {
        down(&mut h, k);
    }
    run(&mut r, BLOCK);
    // D, A, B over C-E-G would read Cadd9, C6, Cmaj7: one new note keeps C.
    for k in [74, 81, 83] {
        down(&mut h, k);
        run(&mut r, BLOCK);
        assert_eq!(r.chord(), Some(chord(0, ChordType::Major)));
        up(&mut h, k);
        run(&mut r, BLOCK);
    }
}

#[test]
fn r8_single_finger_reads_a_struck_chord_once() {
    let (mut r, mut h) = render();
    let arranger = ArrangerConfig {
        chord_mode: fk_model::config::ChordMode::SingleFinger,
        chord_window_ms: 50,
        ..ArrangerConfig::default()
    };
    send(&mut h, RenderCommand::SetArranger(arranger));
    // F-A-C struck a few milliseconds apart: never A7 on the way.
    for k in [41, 45, 48] {
        down(&mut h, k);
        run(&mut r, BLOCK);
    }
    run(&mut r, ms(60));
    let mut chords = Vec::new();
    while let Ok(e) = h.events.pop() {
        if let RenderEvent::ChordChanged(c) = e {
            chords.push(c);
        }
    }
    assert_eq!(chords, vec![Some(chord(5, ChordType::Major))]);
}

#[test]
fn r8_single_finger_short_tap_still_changes_the_chord() {
    let (mut r, mut h) = render();
    let arranger = ArrangerConfig {
        chord_mode: fk_model::config::ChordMode::SingleFinger,
        chord_window_ms: 50,
        ..ArrangerConfig::default()
    };
    send(&mut h, RenderCommand::SetArranger(arranger));
    down(&mut h, 43);
    run(&mut r, BLOCK);
    up(&mut h, 43);
    run(&mut r, ms(60));
    // Left hold keeps the tapped G.
    assert_eq!(r.chord(), Some(chord(7, ChordType::Major)));
}

fn harmony(h: &mut RenderHandle, kind: fk_model::harmony::HarmonyType) {
    let mut a = settings().arranger;
    a.harmony.enabled = true;
    a.harmony.kind = kind;
    send(h, RenderCommand::SetArranger(a));
}

/// Right 1 above 54 with the accompaniment on and C major held below.
fn c_major_held(r: &mut Render, h: &mut RenderHandle) {
    send(h, zones(54, &[KeyboardPart::Right1]));
    accompaniment(h, true);
    for k in [36, 40, 43] {
        down(h, k);
    }
    run(r, BLOCK);
    played(r);
}

fn on(key: u8, vel: u8) -> MidiMessage {
    MidiMessage::NoteOn { ch: 0, key, vel }
}

fn off(key: u8) -> MidiMessage {
    MidiMessage::NoteOff { ch: 0, key, vel: 0 }
}

#[test]
fn r35_harmony_adds_chord_tones_under_right_1() {
    use fk_model::harmony::HarmonyType;
    let (mut r, mut h) = render();
    harmony(&mut h, HarmonyType::Duet);
    c_major_held(&mut r, &mut h);
    down(&mut h, 76);
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![on(76, 100), on(72, 80)]);
}

#[test]
fn r35_without_a_chord_right_1_plays_alone() {
    use fk_model::harmony::HarmonyType;
    let (mut r, mut h) = render();
    harmony(&mut h, HarmonyType::Block);
    send(&mut h, zones(54, &[KeyboardPart::Right1]));
    down(&mut h, 76);
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![on(76, 100)]);
}

#[test]
fn r37_harmony_ends_with_its_melody_key_whatever_changed() {
    use fk_model::harmony::HarmonyType;
    let (mut r, mut h) = render();
    harmony(&mut h, HarmonyType::Duet);
    c_major_held(&mut r, &mut h);
    down(&mut h, 76);
    // Past the chord window: a new chord no longer revoices the key.
    run(&mut r, 48_000 / 5);
    played(&mut r);
    // The chord becomes F, the transpose moves, harmony goes off.
    for k in [36, 40, 43] {
        up(&mut h, k);
    }
    for k in [41, 45, 48] {
        down(&mut h, k);
    }
    send(&mut h, RenderCommand::Transport(Request::Transpose(3)));
    send(&mut h, RenderCommand::SetArranger(settings().arranger));
    run(&mut r, BLOCK);
    played(&mut r);
    up(&mut h, 76);
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![off(72), off(76)]);
}

#[test]
fn r37_panic_ends_harmony_notes() {
    use fk_model::harmony::HarmonyType;
    let (mut r, mut h) = render();
    harmony(&mut h, HarmonyType::Octave);
    c_major_held(&mut r, &mut h);
    down(&mut h, 76);
    run(&mut r, BLOCK);
    played(&mut r);
    send(&mut h, RenderCommand::Transport(Request::Panic));
    run(&mut r, BLOCK);
    let out = played(&mut r);
    assert!(out.contains(&off(76)) && out.contains(&off(64)), "{out:?}");
}

#[test]
fn r36_echo_repeats_each_note_softer_while_held() {
    use fk_model::harmony::{EchoValue, HarmonyType, echo_frames};
    let (mut r, mut h) = render();
    harmony(&mut h, HarmonyType::Echo);
    send(&mut h, RenderCommand::Transport(Request::SetTempo(12_000)));
    send(&mut h, zones(54, &[KeyboardPart::Right1]));
    down(&mut h, 76);
    let gap = echo_frames(crate::support::SR, 12_000, EchoValue::Eighth) as usize;
    run(&mut r, 5 * gap);
    let ons: Vec<MidiMessage> = played(&mut r)
        .into_iter()
        .filter(|m| matches!(m, MidiMessage::NoteOn { .. }))
        .collect();
    assert_eq!(ons, vec![on(76, 100), on(76, 70), on(76, 49), on(76, 34)]);
}

#[test]
fn r36_echo_stops_when_the_key_is_let_go() {
    use fk_model::harmony::{EchoValue, HarmonyType, echo_frames};
    let (mut r, mut h) = render();
    harmony(&mut h, HarmonyType::Echo);
    send(&mut h, RenderCommand::Transport(Request::SetTempo(12_000)));
    send(&mut h, zones(54, &[KeyboardPart::Right1]));
    down(&mut h, 76);
    run(&mut r, BLOCK);
    up(&mut h, 76);
    let gap = echo_frames(crate::support::SR, 12_000, EchoValue::Eighth) as usize;
    run(&mut r, 5 * gap);
    assert_eq!(played(&mut r), vec![on(76, 100), off(76)]);
}

/// The style's events (not the keyboard's) and the frames they sounded at,
/// with Right 1's key 76 held and harmony as `kind` says.
fn style_frames_with(kind: Option<fk_model::harmony::HarmonyType>) -> Vec<(u64, MidiMessage)> {
    use fk_model::section::{Section, Variation};
    let (mut r, mut h) = render();
    // A drum hit on every tick, so some fall inside the blocks echoes do.
    let events = (0..1900u32)
        .flat_map(|i| crate::support::note(9, 36, i, 1))
        .collect();
    send(
        &mut h,
        RenderCommand::LoadStyle(crate::support::style(vec![(
            Section::Main(Variation::A),
            1920,
            events,
        )])),
    );
    if let Some(kind) = kind {
        harmony(&mut h, kind);
    }
    send(&mut h, RenderCommand::Transport(Request::SetTempo(12_000)));
    send(&mut h, zones(54, &[KeyboardPart::Right1]));
    send(&mut h, RenderCommand::Transport(Request::StartStop));
    down(&mut h, 76);
    run(&mut r, 48_000);
    let out = r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) != KEYBOARD)
        .map(|e| (e.frame, e.msg))
        .collect();
    r.clear_event_log();
    out
}

#[test]
fn r36_echo_never_delays_the_style() {
    let plain = style_frames_with(None);
    assert!(plain.len() > 20, "the style played: {}", plain.len());
    assert_eq!(
        style_frames_with(Some(fk_model::harmony::HarmonyType::Echo)),
        plain
    );
}

#[test]
fn r37_a_note_two_keys_share_ends_with_the_last_of_them() {
    use fk_model::harmony::HarmonyType;
    let (mut r, mut h) = render();
    harmony(&mut h, HarmonyType::Duet);
    c_major_held(&mut r, &mut h);
    // C5 held; E5's harmony would be C5 too: not struck again.
    down(&mut h, 72);
    down(&mut h, 76);
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![on(72, 100), on(67, 80), on(76, 100)]);
    // Letting E5 go keeps the C5 still held.
    up(&mut h, 76);
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![off(76)]);
    up(&mut h, 72);
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![off(67), off(72)]);
}

#[test]
fn r37_a_melody_key_on_a_harmony_note_outlasts_it() {
    use fk_model::harmony::HarmonyType;
    let (mut r, mut h) = render();
    harmony(&mut h, HarmonyType::Duet);
    c_major_held(&mut r, &mut h);
    down(&mut h, 76);
    run(&mut r, BLOCK);
    played(&mut r);
    // C5 struck as a melody key while it sounds as E5's harmony.
    down(&mut h, 72);
    run(&mut r, BLOCK);
    played(&mut r);
    up(&mut h, 76);
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![off(76)]);
    up(&mut h, 72);
    run(&mut r, BLOCK);
    assert!(played(&mut r).contains(&off(72)));
}

#[test]
fn r35_harmony_follows_a_chord_struck_with_the_melody() {
    use fk_model::config::ChordMode;
    use fk_model::harmony::HarmonyType;
    let (mut r, mut h) = render();
    let mut a = settings().arranger;
    a.chord_mode = ChordMode::SingleFinger;
    a.harmony.enabled = true;
    a.harmony.kind = HarmonyType::Duet;
    send(&mut h, RenderCommand::SetArranger(a));
    send(&mut h, zones(54, &[KeyboardPart::Right1]));
    accompaniment(&mut h, true);
    // The melody lands first, the chord a moment later in its window.
    down(&mut h, 76);
    run(&mut r, BLOCK);
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, 48_000 / 5);
    assert_eq!(played(&mut r), vec![on(76, 100), on(72, 80)]);
}

#[test]
fn r35_full_keyboard_harmonizes_only_above_the_split() {
    use fk_model::config::ChordMode;
    use fk_model::harmony::HarmonyType;
    let (mut r, mut h) = render();
    let mut a = settings().arranger;
    a.chord_mode = ChordMode::FullKeyboard;
    a.harmony.enabled = true;
    a.harmony.kind = HarmonyType::Octave;
    send(&mut h, RenderCommand::SetArranger(a));
    send(&mut h, zones(54, &[KeyboardPart::Right1]));
    accompaniment(&mut h, true);
    for k in [36, 40, 43] {
        down(&mut h, k);
    }
    run(&mut r, 48_000 / 5);
    // The chord keys sound on Right 1, with no harmony under them.
    assert_eq!(played(&mut r), vec![on(36, 100), on(40, 100), on(43, 100)]);
    down(&mut h, 76);
    run(&mut r, BLOCK);
    assert_eq!(played(&mut r), vec![on(76, 100), on(64, 80)]);
}

#[test]
fn each_held_key_shows_its_velocity_and_pressure() {
    let (mut r, mut h) = render();
    input(
        &mut h,
        MidiMessage::NoteOn {
            ch: 0,
            key: 60,
            vel: 30,
        },
    );
    input(
        &mut h,
        MidiMessage::NoteOn {
            ch: 0,
            key: 64,
            vel: 120,
        },
    );
    run(&mut r, BLOCK);
    let t = std::sync::Arc::clone(&h.telemetry);
    assert_eq!(t.key_velocity(60), 30);
    assert_eq!(t.key_velocity(64), 120);
    assert_eq!(t.key_pressure(60), 0);
    input(&mut h, MidiMessage::ChannelPressure { ch: 0, value: 80 });
    input(
        &mut h,
        MidiMessage::PolyPressure {
            ch: 0,
            key: 64,
            value: 100,
        },
    );
    run(&mut r, BLOCK);
    assert_eq!(t.key_pressure(60), 80, "channel pressure presses every key");
    assert_eq!(t.key_pressure(64), 100, "the stronger of the two");
    input(
        &mut h,
        MidiMessage::NoteOff {
            ch: 0,
            key: 60,
            vel: 0,
        },
    );
    run(&mut r, BLOCK);
    assert_eq!(t.key_velocity(60), 0);
    assert_eq!(t.key_pressure(60), 0, "a key let go is pressed no more");
    assert_eq!(t.key_velocity(200), 0);
}

#[test]
fn the_inputs_pitch_bend_shows_for_the_wheel() {
    let (mut r, mut h) = render();
    let t = std::sync::Arc::clone(&h.telemetry);
    run(&mut r, BLOCK);
    assert_eq!(t.input_bend(), 0, "centred before any bend");
    input(&mut h, MidiMessage::PitchBend { ch: 0, value: 4000 });
    run(&mut r, BLOCK);
    assert_eq!(t.input_bend(), 4000);
    input(
        &mut h,
        MidiMessage::PitchBend {
            ch: 0,
            value: -8192,
        },
    );
    run(&mut r, BLOCK);
    assert_eq!(t.input_bend(), -8192);
    send(&mut h, RenderCommand::Transport(Request::Panic));
    run(&mut r, BLOCK);
    assert_eq!(t.input_bend(), 0, "a panic centres it");
}
