//! MIDI output routing in the render (Phase 6 design §6.2, R44–R46).

use fk_engine::{KEYBOARD, RenderCommand, RenderHandle, SoundAdjust};
use fk_midi::MidiMessage;
use fk_model::config::MidiOutRoute::{self, Off, Out, OutOnly};

use crate::support::{BLOCK, peak, render, run, send, sine};

const ON: MidiMessage = MidiMessage::NoteOn {
    ch: 0,
    key: 60,
    vel: 100,
};

fn out(h: &mut RenderHandle) -> Vec<MidiMessage> {
    h.midi_out
        .as_mut()
        .map(|c| std::iter::from_fn(|| c.pop().ok()).collect())
        .unwrap_or_default()
}

fn setup(routes: [MidiOutRoute; 3]) -> (fk_engine::Render, RenderHandle) {
    let (r, mut h) = render();
    send(
        &mut h,
        RenderCommand::SetInstrument {
            group: KEYBOARD as u8,
            channel: 0,
            instrument: Some(sine()),
            adjust: SoundAdjust::NEUTRAL,
        },
    );
    send(&mut h, RenderCommand::SetMidiOut(routes));
    (r, h)
}

#[test]
fn r44_an_unrouted_group_does_not_go_out() {
    let (mut r, mut h) = setup([Off, Out, Out]);
    send(
        &mut h,
        RenderCommand::Channel {
            group: KEYBOARD as u8,
            msg: ON,
        },
    );
    assert!(peak(&run(&mut r, 4 * BLOCK)) > 0.0);
    assert!(out(&mut h).is_empty());
}

#[test]
fn r44_a_routed_group_goes_out_and_still_sounds() {
    let (mut r, mut h) = setup([Out, Off, Off]);
    send(
        &mut h,
        RenderCommand::Channel {
            group: KEYBOARD as u8,
            msg: ON,
        },
    );
    assert!(peak(&run(&mut r, 4 * BLOCK)) > 0.0);
    assert_eq!(out(&mut h), vec![ON]);
}

#[test]
fn r44_out_only_is_silent_inside() {
    let (mut r, mut h) = setup([OutOnly, Off, Off]);
    send(
        &mut h,
        RenderCommand::Channel {
            group: KEYBOARD as u8,
            msg: ON,
        },
    );
    assert_eq!(peak(&run(&mut r, 4 * BLOCK)), 0.0);
    assert_eq!(out(&mut h), vec![ON]);
}

#[test]
fn r46_a_group_switched_off_is_silenced_outside() {
    let (mut r, mut h) = setup([Off, Out, Off]);
    let _ = run(&mut r, BLOCK);
    send(&mut h, RenderCommand::SetMidiOut([Off, Off, Off]));
    let _ = run(&mut r, BLOCK);
    let got = out(&mut h);
    for ch in 0..16u8 {
        assert!(got.contains(&MidiMessage::ControlChange {
            ch,
            cc: 123,
            value: 0
        }));
        assert!(got.contains(&MidiMessage::ControlChange {
            ch,
            cc: 64,
            value: 0
        }));
    }
}

#[test]
fn r44_the_conductor_routes_the_groups_from_the_configuration() {
    use fk_engine::conductor::Command;
    let mut cfg = fk_model::config::Config::default();
    cfg.midi_out.groups = [Off, OutOnly, Off];
    let mut rig = crate::conductor::Rig::new(cfg.clone());
    rig.tick(10);
    let _ = rig.r.event_log();
    cfg.midi_out.groups = [Out, Off, Off];
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    rig.tick(10);
    let played = rig.input.push(fk_engine::InputEvent {
        message: ON,
        arrival_us: 0,
    });
    assert!(played.is_ok());
    rig.tick(10);
    let c = rig.midi_out.as_mut().expect("queue");
    let sent: Vec<MidiMessage> = std::iter::from_fn(|| c.pop().ok()).collect();
    // The accompaniment stopped going out: silenced there.
    assert!(sent.contains(&MidiMessage::ControlChange {
        ch: 9,
        cc: 123,
        value: 0
    }));
    // The keyboard goes out now.
    assert!(
        sent.iter()
            .any(|m| matches!(m, MidiMessage::NoteOn { key: 60, vel, .. } if *vel > 0)),
        "{sent:?}"
    );
}

#[test]
fn r44_switching_to_out_only_lets_go_of_the_notes_inside() {
    let (mut r, mut h) = setup([Off, Off, Off]);
    // No reverb or chorus tail to wait for.
    for cc in [91, 93] {
        let msg = MidiMessage::ControlChange {
            ch: 0,
            cc,
            value: 0,
        };
        send(
            &mut h,
            RenderCommand::Channel {
                group: KEYBOARD as u8,
                msg,
            },
        );
    }
    send(
        &mut h,
        RenderCommand::Channel {
            group: KEYBOARD as u8,
            msg: ON,
        },
    );
    assert!(peak(&run(&mut r, 4 * BLOCK)) > 0.0);
    send(&mut h, RenderCommand::SetMidiOut([OutOnly, Off, Off]));
    // The sine's short release, then silence inside.
    let _ = run(&mut r, 48 * BLOCK);
    assert_eq!(peak(&run(&mut r, 4 * BLOCK)), 0.0);
}
