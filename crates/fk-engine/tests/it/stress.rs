use std::collections::HashMap;
use std::sync::Arc;

use assert_no_alloc::assert_no_alloc;
use fk_backends::AudioCallback;
use fk_engine::{
    ACCOMPANIMENT, InputEvent, KEYBOARD, Render, RenderCommand, RenderHandle, RenderSettings,
    SoundAdjust,
};
use fk_midi::MidiMessage;
use fk_model::section::{Section, Variation};
use fk_model::touch::VelocityCurve;
use fk_model::transport::Request;
use fk_model::zones::{KeyboardPart, PartsMask, ZoneSettings};
use fk_style::{Style, StyleEvent};
use proptest::prelude::*;

use crate::support::{BAR, BLOCK, RHYTHM, note, run, send, settings, sine, style};

const A: Variation = Variation::A;
const B: Variation = Variation::B;

fn input(h: &mut RenderHandle, message: MidiMessage) {
    let _ = h.input.push(InputEvent {
        message,
        arrival_us: 0,
    });
}

/// Sounds on every keyboard and accompaniment channel.
fn with_sounds(s: &RenderSettings) -> (Render, RenderHandle) {
    let (mut r, mut h) = Render::new(s);
    let inst = sine();
    for ch in 0..4 {
        send(
            &mut h,
            RenderCommand::SetInstrument {
                group: KEYBOARD as u8,
                channel: ch,
                instrument: Some(inst.clone()),
                adjust: SoundAdjust::NEUTRAL,
            },
        );
    }
    run(&mut r, BLOCK);
    for ch in 8..16 {
        send(
            &mut h,
            RenderCommand::SetInstrument {
                group: ACCOMPANIMENT as u8,
                channel: ch,
                instrument: Some(inst.clone()),
                adjust: SoundAdjust::NEUTRAL,
            },
        );
    }
    run(&mut r, BLOCK);
    (r, h)
}

/// A style whose parts hold notes across bar lines.
fn busy_style(base: u8) -> Arc<Style> {
    let part = |ch: u8, key: u8| -> Vec<StyleEvent> {
        [
            note(ch, key, 0, 1500),
            note(ch, key + 4, 960, 1800),
            note(ch, key + 7, 1700, 100),
        ]
        .concat()
    };
    let section = |s: Section, k: u8| {
        (
            s,
            2 * BAR,
            [part(RHYTHM, k), part(10, k + 1), part(11, k + 2)].concat(),
        )
    };
    style(vec![
        section(Section::Main(A), base),
        section(Section::Main(B), base + 12),
        section(Section::Fill { from: A, to: A }, base + 3),
        section(Section::Fill { from: B, to: B }, base + 5),
        section(Section::Ending(A), base + 7),
        section(Section::Intro(A), base + 9),
    ])
}

#[test]
fn r27_panic_silences_everything_and_keeps_settings() {
    let (mut r, mut h) = with_sounds(&settings());
    send(
        &mut h,
        RenderCommand::SetTouch(Box::new(VelocityCurve::Fixed(127))),
    );
    send(&mut h, RenderCommand::LoadStyle(busy_style(48)));
    input(
        &mut h,
        MidiMessage::ControlChange {
            ch: 0,
            cc: 64,
            value: 127,
        },
    );
    for key in [36, 40, 43, 60, 64] {
        input(
            &mut h,
            MidiMessage::NoteOn {
                ch: 0,
                key,
                vel: 90,
            },
        );
    }
    run(&mut r, 48_000);
    assert!(r.position().is_some());
    assert!(h.telemetry.voices() > 3);
    send(&mut h, RenderCommand::Transport(Request::Panic));
    run(&mut r, 2 * BLOCK);
    assert_eq!(h.telemetry.voices(), 0);
    assert_eq!(r.position(), None);
    assert_eq!(r.chord(), None);
    // Held keys were forgotten: releasing them sends nothing.
    r.clear_event_log();
    input(
        &mut h,
        MidiMessage::NoteOff {
            ch: 0,
            key: 60,
            vel: 0,
        },
    );
    run(&mut r, BLOCK);
    assert!(r.event_log().is_empty(), "{:?}", r.event_log());
    // Settings stay: the touch curve still applies.
    input(
        &mut h,
        MidiMessage::NoteOn {
            ch: 0,
            key: 72,
            vel: 10,
        },
    );
    run(&mut r, BLOCK);
    assert!(r.event_log().iter().any(|e| e.msg
        == MidiMessage::NoteOn {
            ch: 0,
            key: 72,
            vel: 127
        }));
}

#[derive(Clone, Debug)]
enum Op {
    Down(u8),
    Up(u8),
    Pedal(u8),
    Zones(u8, u8),
    Octave(u8, i8),
    Transpose(i8),
    Request(u8),
    Tempo(u32),
    Mute(u8),
    Load(bool),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (24u8..96).prop_map(Op::Down),
        4 => (24u8..96).prop_map(Op::Up),
        1 => (0u8..2).prop_map(Op::Pedal),
        1 => (36u8..72, 0u8..16).prop_map(|(s, m)| Op::Zones(s, m)),
        1 => (0u8..4, -2i8..=2).prop_map(|(p, o)| Op::Octave(p, o)),
        1 => (-3i8..=3).prop_map(Op::Transpose),
        2 => (0u8..9).prop_map(Op::Request),
        1 => (6_000u32..24_000).prop_map(Op::Tempo),
        1 => (0u8..8).prop_map(Op::Mute),
        1 => any::<bool>().prop_map(Op::Load),
    ]
}

/// Applies one operation; `held` tracks the keys down.
fn apply(op: &Op, h: &mut RenderHandle, held: &mut [bool; 128], styles: &[Arc<Style>; 2]) {
    let command = |h: &mut RenderHandle, c: RenderCommand| {
        let _ = h.commands.push(c);
    };
    match *op {
        Op::Down(k) => {
            held[usize::from(k)] = true;
            input(
                h,
                MidiMessage::NoteOn {
                    ch: 0,
                    key: k,
                    vel: 80,
                },
            );
        }
        Op::Up(k) => {
            held[usize::from(k)] = false;
            input(
                h,
                MidiMessage::NoteOff {
                    ch: 0,
                    key: k,
                    vel: 0,
                },
            );
        }
        Op::Pedal(v) => input(
            h,
            MidiMessage::ControlChange {
                ch: 0,
                cc: 64,
                value: v * 127,
            },
        ),
        Op::Zones(split, mask) => {
            let mut enabled = PartsMask::default();
            for (i, p) in KeyboardPart::ALL.into_iter().enumerate() {
                if mask & (1 << i) != 0 {
                    enabled.insert(p);
                }
            }
            command(
                h,
                RenderCommand::SetZones(ZoneSettings {
                    split_point: split,
                    accompaniment: true,
                    enabled,
                }),
            );
        }
        Op::Octave(p, o) => command(
            h,
            RenderCommand::SetOctave {
                part: KeyboardPart::ALL[usize::from(p)],
                octave: o,
            },
        ),
        Op::Transpose(d) => command(h, RenderCommand::Transport(Request::Transpose(d))),
        Op::Request(i) => {
            let r = match i {
                0 => Request::StartStop,
                1 => Request::Variation(A),
                2 => Request::Variation(B),
                3 => Request::Fill,
                4 => Request::Break,
                5 => Request::NextVariation,
                6 => Request::Ending(A),
                7 => Request::Accompaniment(true),
                _ => Request::Accompaniment(false),
            };
            command(h, RenderCommand::Transport(r));
        }
        Op::Tempo(t) => command(h, RenderCommand::Transport(Request::SetTempo(t))),
        Op::Mute(p) => command(h, RenderCommand::Transport(Request::ToggleMute(p))),
        Op::Load(which) => command(
            h,
            RenderCommand::LoadStyle(styles[usize::from(which)].clone()),
        ),
    }
}

/// Every note-on in the log is followed by its note-off (or an all-notes
/// message on its channel).
fn unmatched(r: &Render) -> Vec<(u8, u8, u8)> {
    let mut open: HashMap<(u8, u8, u8), u32> = HashMap::new();
    for e in r.event_log() {
        if let (Some(to), MidiMessage::NoteOff { ch, key, .. }) = (e.shifted_to, e.msg) {
            // A shift: the note left `key` and plays `to`.
            if let Some(n) = open.get_mut(&(e.group, ch, key)) {
                *n = n.saturating_sub(1);
            }
            *open.entry((e.group, ch, to)).or_default() += 1;
            continue;
        }
        match e.msg {
            MidiMessage::NoteOn { ch, key, vel } if vel > 0 => {
                *open.entry((e.group, ch, key)).or_default() += 1
            }
            // A note-off ends every voice of its key on the channel (the
            // synth's rule): a note shifted onto a key that then plays
            // again ends with that key's one note-off.
            MidiMessage::NoteOn { ch, key, .. } | MidiMessage::NoteOff { ch, key, .. } => {
                open.remove(&(e.group, ch, key));
            }
            MidiMessage::ControlChange {
                ch, cc: 120 | 123, ..
            } => {
                open.retain(|(g, c, _), _| !(*g == e.group && *c == ch));
            }
            _ => {}
        }
    }
    open.into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(k, _)| k)
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn no_note_on_without_its_note_off(ops in prop::collection::vec((1usize..40, op()), 1..80)) {
        let mut s = settings();
        s.event_log = 1 << 20;
        let (mut r, mut h) = with_sounds(&s);
        let styles = [busy_style(48), busy_style(52)];
        send(&mut h, RenderCommand::LoadStyle(styles[0].clone()));
        let mut held = [false; 128];
        for (blocks, op) in &ops {
            apply(op, &mut h, &mut held, &styles);
            run(&mut r, blocks * BLOCK);
            while h.garbage.pop().is_ok() {}
            while h.events.pop().is_ok() {}
        }
        for k in 0..128u8 {
            if held[usize::from(k)] {
                input(&mut h, MidiMessage::NoteOff { ch: 0, key: k, vel: 0 });
            }
        }
        input(&mut h, MidiMessage::ControlChange { ch: 0, cc: 64, value: 0 });
        run(&mut r, BLOCK);
        if r.position().is_some() {
            send(&mut h, RenderCommand::Transport(Request::StartStop));
        }
        // An ending may be playing: Start/Stop cuts it.
        run(&mut r, BLOCK);
        if r.position().is_some() {
            send(&mut h, RenderCommand::Transport(Request::StartStop));
        }
        run(&mut r, 48_000);
        prop_assert!(r.event_log().len() < 1 << 20, "event log full");
        prop_assert_eq!(unmatched(&r), Vec::<(u8, u8, u8)>::new());
        prop_assert_eq!(h.telemetry.voices(), 0);
    }
}

/// Deterministic random play for `seconds` of audio, inside
/// `assert_no_alloc` (debug builds check it).
fn random_play(seconds: u64) {
    let (mut r, mut h) = with_sounds(&settings());
    let styles = [busy_style(48), busy_style(55)];
    send(&mut h, RenderCommand::LoadStyle(styles[0].clone()));
    let mut held = [false; 128];
    let mut rng: u32 = 0x9E37_79B9;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng
    };
    let mut buf = vec![0.0f32; BLOCK * 2];
    let blocks = seconds * u64::from(crate::support::SR) / BLOCK as u64;
    assert_no_alloc(|| {
        for _ in 0..blocks {
            let x = next();
            if x % 4 == 0 {
                let op = match (x >> 8) % 12 {
                    0..=3 => Op::Down(24 + ((x >> 16) % 72) as u8),
                    4..=6 => Op::Up(24 + ((x >> 16) % 72) as u8),
                    7 => Op::Pedal(((x >> 16) % 2) as u8),
                    8 => Op::Request(((x >> 16) % 9) as u8),
                    9 => Op::Mute(((x >> 16) % 8) as u8),
                    10 => Op::Load((x >> 16) % 2 == 0),
                    _ => Op::Transpose(((x >> 16) % 7) as i8 - 3),
                };
                apply(&op, &mut h, &mut held, &styles);
            }
            r.process(&mut buf, BLOCK, 2);
            while h.garbage.pop().is_ok() {}
            while h.events.pop().is_ok() {}
        }
    });
    assert_eq!(h.telemetry.retire_overflows(), 0);
    assert!(buf.iter().all(|x| x.is_finite()));
}

#[test]
fn rt_safety_under_assert_no_alloc() {
    random_play(60);
}

/// Three hours of simulated play (`--release`: no allocation check there,
/// but no panic and sane counters).
#[test]
#[ignore = "hours of simulated time; run with --release"]
fn hours_of_random_play_do_not_allocate() {
    random_play(3 * 3600);
}
