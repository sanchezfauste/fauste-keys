use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use arc_swap::ArcSwap;
use crossbeam_channel::Receiver;
use fk_control::{InputHub, Sink};
use fk_midi::MidiMessage;
use fk_model::control::{Binding, ControlAction, ControlEvent, ControlSource, default_bindings};

struct Rig {
    hub: InputHub,
    got: Arc<Mutex<Vec<MidiMessage>>>,
    events: Receiver<ControlEvent>,
    learning: Arc<AtomicBool>,
}

/// A hub whose render side takes at most `room` messages.
fn rig_with(bindings: Vec<Binding>, room: usize) -> Rig {
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = Arc::clone(&got);
    let sink: Sink = Box::new(move |m, _| {
        let mut v = g.lock().unwrap_or_else(|e| e.into_inner());
        if v.len() >= room {
            return false;
        }
        v.push(m);
        true
    });
    let (tx, events) = crossbeam_channel::bounded(4);
    let learning = Arc::new(AtomicBool::new(false));
    let hub = InputHub::new(
        sink,
        tx,
        Arc::new(ArcSwap::from_pointee(bindings)),
        Arc::clone(&learning),
        64,
        8,
        40,
    );
    Rig {
        hub,
        got,
        events,
        learning,
    }
}

fn rig() -> Rig {
    rig_with(default_bindings(), usize::MAX)
}

impl Rig {
    fn got(&self) -> Vec<MidiMessage> {
        self.got.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn events(&self) -> Vec<ControlEvent> {
        self.events.try_iter().collect()
    }
}

#[test]
fn unbound_messages_reach_the_render() {
    let r = rig();
    r.hub.receive(0, &[0x90, 60, 100], 1);
    r.hub.receive(0, &[0xB0, 64, 127], 2);
    r.hub.receive(0, &[0xF8], 3);
    assert_eq!(
        r.got(),
        vec![
            MidiMessage::NoteOn {
                ch: 0,
                key: 60,
                vel: 100
            },
            MidiMessage::ControlChange {
                ch: 0,
                cc: 64,
                value: 127
            },
        ]
    );
    assert!(r.events().is_empty());
}

#[test]
fn a_bound_pedal_becomes_an_action_and_is_consumed() {
    let r = rig();
    r.hub.receive(0, &[0xB3, 67, 127], 1);
    r.hub.receive(0, &[0xB3, 67, 0], 2);
    r.hub.receive(0, &[0xB0, 66, 100], 3);
    assert!(r.got().is_empty());
    assert_eq!(
        r.events(),
        vec![
            ControlEvent::Action(ControlAction::NextVariation),
            ControlEvent::Action(ControlAction::StartStop),
        ]
    );
}

#[test]
fn a_switch_burst_triggers_once() {
    let r = rig();
    // A cheap pedal sweeps its value on every press.
    for v in [0, 20, 64, 90, 127, 100, 60, 127, 80] {
        r.hub.receive(0, &[0xB0, 67, v], 1);
    }
    assert_eq!(
        r.events(),
        vec![ControlEvent::Action(ControlAction::NextVariation)]
    );
    for v in [40, 10, 0] {
        r.hub.receive(0, &[0xB0, 67, v], 1);
    }
    r.hub.receive(0, &[0xB0, 67, 70], 1_000_000);
    assert_eq!(
        r.events(),
        vec![ControlEvent::Action(ControlAction::NextVariation)]
    );
}

#[test]
fn learning_reports_the_next_control_and_consumes_it() {
    let r = rig_with(Vec::new(), usize::MAX);
    r.learning.store(true, Ordering::Relaxed);
    // A note-off and a pedal release are not presses.
    r.hub.receive(0, &[0x80, 40, 0], 1);
    r.hub.receive(0, &[0xB0, 4, 10], 1);
    r.hub.receive(0, &[0xB0, 4, 127], 2);
    r.hub.receive(0, &[0x90, 60, 100], 3);
    assert_eq!(
        r.events(),
        vec![ControlEvent::Learned(ControlSource::Cc {
            channel: None,
            controller: 4
        })]
    );
    assert!(!r.learning.load(Ordering::Relaxed));
    assert_eq!(
        r.got(),
        vec![
            MidiMessage::NoteOff {
                ch: 0,
                key: 40,
                vel: 0
            },
            MidiMessage::ControlChange {
                ch: 0,
                cc: 4,
                value: 10
            },
            MidiMessage::NoteOn {
                ch: 0,
                key: 60,
                vel: 100
            },
        ]
    );
}

#[test]
fn a_full_queue_counts_drops() {
    let r = rig_with(Vec::new(), 2);
    for k in 0..5 {
        r.hub.receive(0, &[0x90, 60 + k, 100], 1);
    }
    assert_eq!(r.got().len(), 2);
    assert_eq!(r.hub.input_dropped(), 3);
    // The control channel holds 4: the rest are counted.
    let r = rig();
    for _ in 0..6 {
        r.hub.receive(0, &[0xC0, 1], 1);
    }
    let r2 = rig_with(
        vec![Binding {
            source: ControlSource::Program {
                channel: None,
                program: 1,
            },
            action: ControlAction::Fill,
        }],
        usize::MAX,
    );
    for _ in 0..6 {
        r2.hub.receive(0, &[0xC0, 1], 1);
    }
    assert_eq!(r2.hub.control_dropped(), 2);
    assert!(r.hub.control_dropped() == 0);
}

#[test]
fn a_lost_port_releases_held_keys_and_pedal() {
    let r = rig();
    for k in [60, 64, 67] {
        r.hub.receive(1, &[0x92, k, 100], 1);
    }
    r.hub.receive(1, &[0x80 | 2, 64, 0], 1);
    r.hub.receive(1, &[0x90 | 2, 72, 100], 1);
    r.hub.receive(1, &[0xB2, 64, 127], 1);
    // Another port's keys are not touched.
    r.hub.receive(0, &[0x90, 50, 100], 1);
    let before = r.got().len();
    r.hub.port_lost(1);
    let after: Vec<MidiMessage> = r.got().split_off(before);
    let mut offs: Vec<u8> = after
        .iter()
        .filter_map(|m| match m {
            MidiMessage::NoteOff { ch: 2, key, .. } => Some(*key),
            _ => None,
        })
        .collect();
    offs.sort_unstable();
    assert_eq!(offs, vec![60, 67, 72]);
    assert!(after.contains(&MidiMessage::ControlChange {
        ch: 2,
        cc: 64,
        value: 0
    }));
    assert_eq!(after.len(), 4);
    // Lost twice: nothing more.
    r.hub.port_lost(1);
    assert_eq!(r.got().len(), before + 4);
}

#[test]
fn a_bouncing_switch_triggers_once() {
    let r = rig();
    // 127, 0, 127 within a few milliseconds of the press.
    for (v, t) in [(127, 1_000), (0, 3_000), (127, 5_000)] {
        r.hub.receive(0, &[0xB0, 67, v], t);
    }
    assert_eq!(
        r.events(),
        vec![ControlEvent::Action(ControlAction::NextVariation)]
    );
}

#[test]
fn port_loss_releases_every_pedal_and_the_bend() {
    // Unbound: the default bindings take CC66 and CC67 as actions.
    let r = rig_with(Vec::new(), usize::MAX);
    r.hub.receive(0, &[0xB2, 66, 127], 1);
    r.hub.receive(0, &[0xB2, 67, 127], 1);
    r.hub.receive(0, &[0xE2, 0x00, 0x60], 1);
    let before = r.got().len();
    r.hub.port_lost(0);
    let after: Vec<MidiMessage> = r.got().split_off(before);
    for cc in [66, 67] {
        assert!(
            after.contains(&MidiMessage::ControlChange {
                ch: 2,
                cc,
                value: 0
            }),
            "{after:?}"
        );
    }
    assert!(
        after.contains(&MidiMessage::PitchBend { ch: 2, value: 0 }),
        "{after:?}"
    );
    assert_eq!(after.len(), 3, "{after:?}");
}

#[test]
fn a_release_refused_by_a_full_queue_is_sent_later() {
    let got = Arc::new(Mutex::new(Vec::new()));
    let refuse = Arc::new(AtomicBool::new(false));
    let (g, f) = (Arc::clone(&got), Arc::clone(&refuse));
    let sink: Sink = Box::new(move |m, _| {
        if f.load(Ordering::Relaxed) {
            return false;
        }
        g.lock().unwrap_or_else(|e| e.into_inner()).push(m);
        true
    });
    let (tx, _events) = crossbeam_channel::bounded(4);
    let hub = InputHub::new(
        sink,
        tx,
        Arc::new(ArcSwap::from_pointee(Vec::new())),
        Arc::new(AtomicBool::new(false)),
        64,
        8,
        40,
    );
    hub.receive(0, &[0x90, 60, 100], 1);
    refuse.store(true, Ordering::Relaxed);
    hub.port_lost(0);
    refuse.store(false, Ordering::Relaxed);
    hub.retry_pending();
    let got = got.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(
        got.last(),
        Some(&MidiMessage::NoteOff {
            ch: 0,
            key: 60,
            vel: 0
        })
    );
}

#[test]
fn local_notes_reach_the_render_past_bindings() {
    let bound = vec![Binding {
        source: ControlSource::Note {
            channel: None,
            key: 60,
        },
        action: ControlAction::Fill,
    }];
    let r = rig_with(bound, usize::MAX);
    let on = MidiMessage::NoteOn {
        ch: 0,
        key: 60,
        vel: 90,
    };
    r.hub.play(on, 1);
    assert_eq!(r.got(), vec![on]);
    assert!(r.events.try_recv().is_err());
}

#[test]
fn releasing_local_notes_lets_go_of_what_they_hold() {
    let r = rig();
    for key in [60, 64] {
        r.hub.play(
            MidiMessage::NoteOn {
                ch: 0,
                key,
                vel: 90,
            },
            1,
        );
    }
    r.hub.play(
        MidiMessage::NoteOff {
            ch: 0,
            key: 64,
            vel: 0,
        },
        1,
    );
    // A MIDI port's held key is not the hub's own.
    r.hub.receive(0, &[0x90, 50, 100], 1);
    let before = r.got().len();
    r.hub.release_local();
    assert_eq!(
        r.got().split_off(before),
        vec![MidiMessage::NoteOff {
            ch: 0,
            key: 60,
            vel: 0
        }]
    );
    r.hub.release_local();
    assert_eq!(r.got().len(), before + 1);
}

#[test]
fn r47_local_echo_forwards_what_reaches_the_render() {
    let r = rig();
    let (tx, rx) = crossbeam_channel::bounded(16);
    r.hub.receive(0, &[0x90, 60, 100], 1);
    assert!(rx.try_recv().is_err());
    r.hub.set_echo(Some(tx));
    r.hub.receive(0, &[0x90, 62, 90], 2);
    // A bound pedal is an action, not music: not echoed.
    r.hub.receive(0, &[0xB3, 67, 127], 3);
    assert_eq!(
        rx.try_iter().collect::<Vec<_>>(),
        vec![MidiMessage::NoteOn {
            ch: 0,
            key: 62,
            vel: 90
        }]
    );
    r.hub.set_echo(None);
    let _ = rx.try_iter().count();
    r.hub.receive(0, &[0x80, 62, 0], 4);
    assert!(rx.try_recv().is_err());
}

#[test]
fn r47_echo_carries_the_hubs_own_releases_and_stops_cleanly() {
    let r = rig();
    let (tx, rx) = crossbeam_channel::bounded(256);
    r.hub.set_echo(Some(tx));
    r.hub.receive(0, &[0x90, 62, 90], 1);
    // The keyboard is unplugged with the key held.
    r.hub.port_lost(0);
    let got: Vec<MidiMessage> = rx.try_iter().collect();
    assert!(
        got.iter().any(|m| matches!(
            m,
            MidiMessage::NoteOff { key: 62, .. }
                | MidiMessage::NoteOn {
                    key: 62,
                    vel: 0,
                    ..
                }
        )),
        "{got:?}"
    );
    // Turning echo off lets go of what it started on the module.
    r.hub.set_echo(None);
    let got: Vec<MidiMessage> = rx.try_iter().collect();
    assert!(
        got.contains(&MidiMessage::ControlChange {
            ch: 0,
            cc: 123,
            value: 0
        }),
        "{got:?}"
    );
}

#[test]
fn r59_a_controller_bound_to_a_drawbar_sends_every_value() {
    let r = rig_with(
        vec![Binding {
            source: ControlSource::Cc {
                channel: None,
                controller: 12,
            },
            action: ControlAction::Drawbar(2),
        }],
        usize::MAX,
    );
    for v in [0, 50, 127] {
        r.hub.receive(0, &[0xB0, 12, v], 1);
    }
    assert!(r.got().is_empty());
    assert_eq!(
        r.events(),
        vec![
            ControlEvent::Value(ControlAction::Drawbar(2), 0),
            ControlEvent::Value(ControlAction::Drawbar(2), 50),
            ControlEvent::Value(ControlAction::Drawbar(2), 127),
        ]
    );
}
