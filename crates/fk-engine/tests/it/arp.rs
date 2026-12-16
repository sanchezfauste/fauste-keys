//! The keyboard parts' arpeggiators and the organ in the render (Phase 7
//! design §7.3, R59, R60).

use fk_engine::{InputEvent, KEYBOARD, Render, RenderCommand, RenderHandle};
use fk_midi::MidiMessage;
use fk_model::arpeggio::{ArpPattern, ArpRate, ArpSettings};
use fk_model::config::HarmonyConfig;
use fk_model::harmony::HarmonyType;
use fk_model::organ::OrganSettings;
use fk_model::transport::Request;
use fk_model::zones::KeyboardPart;

use crate::support::{BLOCK, render, run, send};

/// One sixteenth at 120 BPM and 48 kHz.
const STEP: u64 = 6000;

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
            vel: 90,
        },
    );
}

fn up(h: &mut RenderHandle, key: u8) {
    input(h, MidiMessage::NoteOff { ch: 0, key, vel: 0 });
}

fn arp(on: bool) -> ArpSettings {
    ArpSettings {
        on,
        pattern: ArpPattern::Up,
        rate: ArpRate::Sixteenth,
        octaves: 1,
        gate: 50,
        swing: 0,
        latch: false,
        velocity: None,
    }
}

fn set_arp(h: &mut RenderHandle, part: KeyboardPart, settings: ArpSettings) {
    send(h, RenderCommand::SetArp { part, settings });
}

/// The keyboard group's (frame, message) since the last call.
fn played(r: &mut Render) -> Vec<(u64, MidiMessage)> {
    let out = r
        .event_log()
        .iter()
        .filter(|e| usize::from(e.group) == KEYBOARD)
        .map(|e| (e.frame, e.msg))
        .collect();
    r.clear_event_log();
    out
}

fn ons(ev: &[(u64, MidiMessage)]) -> Vec<(u64, u8, u8)> {
    ev.iter()
        .filter_map(|(f, m)| match m {
            MidiMessage::NoteOn { ch, key, vel } if *vel > 0 => Some((*f, *ch, *key)),
            _ => None,
        })
        .collect()
}

#[test]
fn r60_a_part_with_its_arpeggiator_on_plays_the_held_keys_in_steps() {
    let (mut r, mut h) = render();
    set_arp(&mut h, KeyboardPart::Right1, arp(true));
    run(&mut r, BLOCK);
    played(&mut r);
    down(&mut h, 64);
    down(&mut h, 60);
    run(&mut r, 4 * STEP as usize);
    let ev = played(&mut r);
    let on = ons(&ev);
    let keys: Vec<u8> = on.iter().map(|o| o.2).collect();
    assert_eq!(keys, vec![60, 64, 60, 64], "{ev:?}");
    assert!(on.iter().all(|o| o.1 == 0));
    // A step apart, each within a pass of its time.
    let start = on[0].0;
    for (i, o) in on.iter().enumerate() {
        let want = start + i as u64 * STEP;
        assert!(o.0.abs_diff(want) <= BLOCK as u64, "{i}: {} vs {want}", o.0);
    }
    // The gate ends each note half a step on.
    let off = ev
        .iter()
        .find(|(_, m)| matches!(m, MidiMessage::NoteOff { key: 60, .. }))
        .map(|e| e.0)
        .unwrap();
    assert!(off.abs_diff(start + STEP / 2) <= BLOCK as u64, "{off}");
}

#[test]
fn r60_letting_go_ends_the_pattern_and_switching_off_ends_its_note() {
    let (mut r, mut h) = render();
    let mut s = arp(true);
    s.gate = 100;
    set_arp(&mut h, KeyboardPart::Right1, s);
    down(&mut h, 60);
    run(&mut r, STEP as usize / 2);
    up(&mut h, 60);
    run(&mut r, 3 * STEP as usize);
    let ev = played(&mut r);
    assert_eq!(ons(&ev).len(), 1, "{ev:?}");
    assert!(
        ev.last()
            .is_some_and(|e| matches!(e.1, MidiMessage::NoteOff { key: 60, .. }))
    );
    // Latched: switching the arpeggiator off ends its sounding note.
    s.latch = true;
    set_arp(&mut h, KeyboardPart::Right1, s);
    down(&mut h, 62);
    run(&mut r, STEP as usize / 2);
    up(&mut h, 62);
    run(&mut r, 2 * STEP as usize);
    assert!(ons(&played(&mut r)).len() >= 2);
    set_arp(&mut h, KeyboardPart::Right1, arp(false));
    run(&mut r, 2 * STEP as usize);
    let ev = played(&mut r);
    assert!(ons(&ev).is_empty(), "{ev:?}");
    assert!(r.voices_held().all(|(g, _, k)| g != KEYBOARD || k != 62));
    // Off: keys play as before.
    down(&mut h, 67);
    run(&mut r, BLOCK);
    assert_eq!(
        ons(&played(&mut r)).iter().map(|o| o.2).collect::<Vec<_>>(),
        vec![67]
    );
}

#[test]
fn r60_a_key_held_when_the_arpeggiator_comes_on_still_ends_on_release() {
    let (mut r, mut h) = render();
    down(&mut h, 60);
    run(&mut r, BLOCK);
    set_arp(&mut h, KeyboardPart::Right1, arp(true));
    run(&mut r, BLOCK);
    played(&mut r);
    up(&mut h, 60);
    run(&mut r, BLOCK);
    let ev = played(&mut r);
    assert!(
        ev.iter()
            .any(|(_, m)| matches!(m, MidiMessage::NoteOff { ch: 0, key: 60, .. })),
        "{ev:?}"
    );
}

#[test]
fn r60_parts_arpeggiate_apart_and_right1_harmony_waits() {
    let (mut r, mut h) = render();
    let zones = {
        let mut enabled = fk_model::zones::PartsMask::default();
        enabled.insert(KeyboardPart::Right1);
        enabled.insert(KeyboardPart::Right2);
        enabled.insert(KeyboardPart::Left);
        fk_model::zones::ZoneSettings {
            split_point: 54,
            accompaniment: true,
            enabled,
        }
    };
    send(&mut h, RenderCommand::SetZones(zones));
    let a = fk_model::config::ArrangerConfig {
        chord_mode: fk_model::config::ChordMode::Fingered,
        harmony: HarmonyConfig {
            enabled: true,
            kind: HarmonyType::Duet,
            ..HarmonyConfig::default()
        },
        ..fk_model::config::ArrangerConfig::default()
    };
    send(&mut h, RenderCommand::SetArranger(a));
    let mut slow = arp(true);
    slow.rate = ArpRate::Eighth;
    set_arp(&mut h, KeyboardPart::Right2, slow);
    set_arp(&mut h, KeyboardPart::Right1, arp(true));
    // A C chord on the left, a key on the right.
    for k in [48, 52, 55] {
        down(&mut h, k - 12);
    }
    run(&mut r, BLOCK);
    played(&mut r);
    down(&mut h, 72);
    run(&mut r, 4 * STEP as usize);
    let on = ons(&played(&mut r));
    let right1 = on.iter().filter(|o| o.1 == 0).count();
    let right2 = on.iter().filter(|o| o.1 == 1).count();
    assert_eq!((right1, right2), (4, 2), "{on:?}");
    // No harmony note under the arpeggiated melody.
    assert!(on.iter().filter(|o| o.1 == 0).all(|o| o.2 == 72), "{on:?}");
}

#[test]
fn r60_panic_stops_a_latched_arpeggiator() {
    let (mut r, mut h) = render();
    let mut s = arp(true);
    s.latch = true;
    set_arp(&mut h, KeyboardPart::Right1, s);
    down(&mut h, 60);
    run(&mut r, BLOCK);
    up(&mut h, 60);
    send(&mut h, RenderCommand::Transport(Request::Panic));
    run(&mut r, BLOCK);
    played(&mut r);
    run(&mut r, 3 * STEP as usize);
    assert!(ons(&played(&mut r)).is_empty());
}

#[test]
fn r59_a_part_set_to_the_organ_sounds_without_a_sampler_sound() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::SetOrgan {
            part: KeyboardPart::Right1,
            settings: Some(OrganSettings::default()),
        },
    );
    down(&mut h, 60);
    let out = run(&mut r, 9600);
    let peak = out.iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.01, "{peak}");
    assert_eq!(r.voices_held().count(), 0);
    up(&mut h, 60);
    run(&mut r, 9600);
    let out = run(&mut r, 4800);
    let tail = out.iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!(tail < peak / 10.0, "{peak} → {tail}");
}

#[test]
fn r60_a_note_shorter_than_a_pass_ends_a_pass_later_not_where_it_starts() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::Transport(Request::SetTempo(fk_model::transport::TEMPO_MAX)),
    );
    let mut s = arp(true);
    s.rate = ArpRate::ThirtySecondTriplet;
    s.gate = 10;
    set_arp(&mut h, KeyboardPart::Right1, s);
    down(&mut h, 60);
    run(&mut r, BLOCK);
    let ev = played(&mut r);
    // The note starts in this pass and is still down at its end.
    assert_eq!(ons(&ev).len(), 1, "{ev:?}");
    assert!(
        !ev.iter()
            .any(|(_, m)| matches!(m, MidiMessage::NoteOff { .. })),
        "{ev:?}"
    );
    run(&mut r, BLOCK);
    let ev = played(&mut r);
    assert!(
        ev.first()
            .is_some_and(|e| matches!(e.1, MidiMessage::NoteOff { key: 60, .. })),
        "{ev:?}"
    );
}

fn zones_with(parts: &[KeyboardPart]) -> RenderCommand {
    let mut enabled = fk_model::zones::PartsMask::default();
    for p in parts {
        enabled.insert(*p);
    }
    RenderCommand::SetZones(fk_model::zones::ZoneSettings {
        split_point: 54,
        accompaniment: true,
        enabled,
    })
}

#[test]
fn r60_switching_a_part_off_stops_its_latched_arpeggio() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        zones_with(&[KeyboardPart::Right1, KeyboardPart::Right2]),
    );
    let mut s = arp(true);
    s.latch = true;
    s.gate = 100;
    set_arp(&mut h, KeyboardPart::Right2, s);
    down(&mut h, 60);
    run(&mut r, BLOCK);
    up(&mut h, 60);
    run(&mut r, 2 * STEP as usize);
    assert!(ons(&played(&mut r)).iter().any(|o| o.1 == 1));
    send(&mut h, zones_with(&[KeyboardPart::Right1]));
    run(&mut r, BLOCK);
    let ev = played(&mut r);
    assert!(
        ev.iter()
            .any(|(_, m)| matches!(m, MidiMessage::NoteOff { ch: 1, key: 60, .. })),
        "{ev:?}"
    );
    run(&mut r, 3 * STEP as usize);
    assert!(ons(&played(&mut r)).is_empty());
}

#[test]
fn r59_the_organ_plays_past_the_previous_sounds_map_adjustments() {
    let (mut r, mut h) = render();
    let mut adjust = fk_engine::SoundAdjust::NEUTRAL;
    adjust.transpose = -12;
    adjust.keys = (0, 50);
    send(
        &mut h,
        RenderCommand::SetInstrument {
            group: KEYBOARD as u8,
            channel: 0,
            instrument: None,
            adjust,
        },
    );
    send(
        &mut h,
        RenderCommand::SetOrgan {
            part: KeyboardPart::Right1,
            settings: Some(OrganSettings::default()),
        },
    );
    down(&mut h, 60);
    run(&mut r, BLOCK);
    let keys: Vec<(u8, u8)> = ons(&played(&mut r)).iter().map(|o| (o.1, o.2)).collect();
    assert_eq!(keys, vec![(0, 60)]);
}

#[test]
fn r60_a_key_played_right_after_the_arpeggiator_goes_off_is_not_cut() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::Transport(Request::SetTempo(fk_model::transport::TEMPO_MAX)),
    );
    let mut s = arp(true);
    s.rate = ArpRate::ThirtySecondTriplet;
    s.gate = 10;
    set_arp(&mut h, KeyboardPart::Right1, s);
    down(&mut h, 60);
    run(&mut r, BLOCK);
    // Its note-off waits for the next pass; the arpeggiator goes off and a
    // key is played in that pass.
    up(&mut h, 60);
    set_arp(&mut h, KeyboardPart::Right1, arp(false));
    down(&mut h, 60);
    run(&mut r, BLOCK);
    run(&mut r, BLOCK);
    let ev = played(&mut r);
    let last_on = ev
        .iter()
        .rposition(|(_, m)| matches!(m, MidiMessage::NoteOn { key: 60, vel, .. } if *vel > 0));
    let last_off = ev
        .iter()
        .rposition(|(_, m)| matches!(m, MidiMessage::NoteOff { key: 60, .. }));
    assert!(last_on > last_off, "{ev:?}");
}
