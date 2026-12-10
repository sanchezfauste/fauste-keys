use std::sync::{Arc, Weak};

use assert_no_alloc::assert_no_alloc;
use fk_backends::{AudioCallback, Offline};
use fk_engine::{
    ACCOMPANIMENT, Garbage, KEYBOARD, Render, RenderCommand, RenderEvent, SoundAdjust,
};
use fk_midi::MidiMessage;

use crate::support::{BLOCK, SR, peak, render, run, send, settings, sine};

fn set(group: usize, channel: u8, inst: &Arc<fk_synth::Instrument>) -> RenderCommand {
    RenderCommand::SetInstrument {
        group: group as u8,
        channel,
        instrument: Some(Arc::clone(inst)),
        adjust: SoundAdjust::NEUTRAL,
    }
}

fn note_on(key: u8) -> RenderCommand {
    RenderCommand::Channel {
        group: KEYBOARD as u8,
        msg: MidiMessage::NoteOn {
            ch: 0,
            key,
            vel: 100,
        },
    }
}

#[test]
fn new_render_is_silent_and_stopped() {
    let (mut r, h) = render();
    let out = run(&mut r, SR as usize);
    assert_eq!(peak(&out), 0.0);
    assert_eq!(h.telemetry.section(), u32::MAX);
    assert_eq!(h.telemetry.voices(), 0);
    assert!(h.telemetry.blocks() > 0);
}

#[test]
fn instrument_and_note_make_sound() {
    let (mut r, mut h) = render();
    send(&mut h, set(KEYBOARD, 0, &sine()));
    send(&mut h, note_on(60));
    let out = run(&mut r, 4800);
    assert!(peak(&out) > 0.1, "{}", peak(&out));
    assert_eq!(h.telemetry.voices(), 1);
}

#[test]
fn replaced_instrument_reaches_the_garbage_queue() {
    let (mut r, mut h) = render();
    let a = sine();
    let b = sine();
    send(&mut h, set(KEYBOARD, 0, &a));
    run(&mut r, BLOCK);
    send(&mut h, set(KEYBOARD, 0, &b));
    run(&mut r, BLOCK);
    match h.garbage.pop() {
        Ok(Garbage::Instrument(old)) => assert!(Arc::ptr_eq(&old, &a)),
        _ => panic!("no instrument in the garbage queue"),
    }
    assert_eq!(Arc::strong_count(&a), 1);
}

#[test]
fn full_garbage_keeps_instruments_alive() {
    let mut s = settings();
    s.queue_capacity = 16;
    let (mut r, mut h) = Render::new(&s);
    let mut weak: Vec<Weak<fk_synth::Instrument>> = Vec::new();
    let mut blocks = 0;
    while weak.len() < 40 && blocks < 10_000 {
        if h.commands.slots() >= 3 {
            let inst = sine();
            weak.push(Arc::downgrade(&inst));
            let key = 60 + (weak.len() % 12) as u8;
            send(&mut h, set(KEYBOARD, 0, &inst));
            send(&mut h, note_on(key));
            send(
                &mut h,
                RenderCommand::Channel {
                    group: KEYBOARD as u8,
                    msg: MidiMessage::NoteOff { ch: 0, key, vel: 0 },
                },
            );
        }
        run(&mut r, BLOCK);
        blocks += 1;
    }
    // Nothing was drained: every instrument is alive somewhere (the
    // garbage queue, the synth's retire list or the command queue).
    assert!(weak.iter().all(|w| w.upgrade().is_some()));
    assert!(h.telemetry.garbage_waiting() > 0);
    for _ in 0..2000 {
        while h.garbage.pop().is_ok() {}
        run(&mut r, BLOCK);
    }
    while h.garbage.pop().is_ok() {}
    let alive = weak.iter().filter(|w| w.upgrade().is_some()).count();
    // The instrument still on channel 0 stays.
    assert_eq!(alive, 1);
    assert_eq!(h.telemetry.retire_overflows(), 0);
}

#[test]
fn full_queues_count_and_drop() {
    let mut s = settings();
    s.queue_capacity = 16;
    s.max_commands_per_block = 4;
    let (mut r, mut h) = Render::new(&s);
    let cc = |value: u8| RenderCommand::Channel {
        group: KEYBOARD as u8,
        msg: MidiMessage::ControlChange {
            ch: 0,
            cc: 7,
            value,
        },
    };
    let refused = (0..20).filter(|v| h.commands.push(cc(*v)).is_err()).count();
    assert_eq!(refused, 4);
    run(&mut r, BLOCK);
    assert_eq!(r.event_log().len(), 4);
    run(&mut r, 3 * BLOCK);
    let values: Vec<u8> = r
        .event_log()
        .iter()
        .filter_map(|e| match e.msg {
            MidiMessage::ControlChange { value, .. } => Some(value),
            _ => None,
        })
        .collect();
    assert_eq!(values, (0..16).collect::<Vec<u8>>());
}

#[test]
fn large_and_multichannel_buffers() {
    let (mut r, mut h) = render();
    send(&mut h, set(KEYBOARD, 0, &sine()));
    send(&mut h, note_on(60));
    let out = Offline {
        rate: SR,
        block: 1000,
        channels: 4,
    }
    .run(&mut r, 4800);
    let channel = |c: usize| -> Vec<f32> { out.iter().skip(c).step_by(4).copied().collect() };
    assert!(peak(&channel(0)) > 0.1);
    assert_eq!(peak(&channel(2)), 0.0);
    assert_eq!(peak(&channel(3)), 0.0);
    let left = channel(0);
    let step = left
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max);
    assert!(step < 0.1, "discontinuity {step}");
}

#[test]
fn process_does_not_allocate() {
    let (mut r, mut h) = render();
    let (a, b) = (sine(), sine());
    let mut buf = vec![0.0f32; BLOCK * 2];
    for ch in 0..4 {
        send(&mut h, set(KEYBOARD, ch, &a));
    }
    r.process(&mut buf, BLOCK, 2);
    assert_no_alloc(|| {
        for i in 0..(2 * SR as usize / BLOCK) {
            let key = 48 + (i % 24) as u8;
            let _ = h.input.push(fk_engine::InputEvent {
                message: MidiMessage::NoteOn {
                    ch: 0,
                    key,
                    vel: 90,
                },
                arrival_us: 0,
            });
            if i % 7 == 0 {
                let _ = h.input.push(fk_engine::InputEvent {
                    message: MidiMessage::NoteOff { ch: 0, key, vel: 0 },
                    arrival_us: 0,
                });
            }
            if i % 50 == 0 {
                let next = if i % 100 == 0 { &a } else { &b };
                let _ = h.commands.push(set(KEYBOARD, (i % 4) as u8, next));
            }
            r.process(&mut buf, BLOCK, 2);
            while h.garbage.pop().is_ok() {}
            while h.events.pop().is_ok() {}
        }
    });
}

#[test]
fn program_changes_are_reported() {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::Channel {
            group: ACCOMPANIMENT as u8,
            msg: MidiMessage::ProgramChange { ch: 9, program: 5 },
        },
    );
    run(&mut r, BLOCK);
    let mut found = false;
    while let Ok(e) = h.events.pop() {
        if let RenderEvent::ProgramChange {
            group,
            channel,
            program,
            ..
        } = e
        {
            assert_eq!((group, channel, program), (ACCOMPANIMENT as u8, 9, 5));
            found = true;
        }
    }
    assert!(found);
}

#[test]
fn out_of_range_instrument_leaves_through_the_garbage_queue() {
    let (mut r, mut h) = render();
    let inst = sine();
    let weak = Arc::downgrade(&inst);
    send(
        &mut h,
        RenderCommand::SetInstrument {
            group: 7,
            channel: 0,
            instrument: Some(inst),
            adjust: SoundAdjust::NEUTRAL,
        },
    );
    assert_no_alloc(|| {
        let mut buf = [0.0f32; BLOCK * 2];
        r.process(&mut buf, BLOCK, 2);
    });
    // Not freed on the audio thread: it waits in the garbage queue.
    assert!(weak.upgrade().is_some());
    assert!(matches!(h.garbage.pop(), Ok(Garbage::Instrument(_))));
}

#[test]
fn trickling_garbage_never_overflows_the_retire_list() {
    let mut s = settings();
    s.queue_capacity = 16;
    s.synth.max_voices = 2;
    let (mut r, mut h) = Render::new(&s);
    // The conductor frees one slot per block and fills it with a new sound
    // that plays a short note.
    for i in 0..400 {
        let _ = h.garbage.pop();
        if h.commands.slots() >= 3 {
            let key = 60 + (i % 12) as u8;
            send(&mut h, set(KEYBOARD, 0, &sine()));
            send(&mut h, note_on(key));
            send(
                &mut h,
                RenderCommand::Channel {
                    group: KEYBOARD as u8,
                    msg: MidiMessage::NoteOff { ch: 0, key, vel: 0 },
                },
            );
        }
        run(&mut r, BLOCK);
    }
    assert_eq!(h.telemetry.retire_overflows(), 0);
}

#[test]
fn panic_is_not_held_behind_a_waiting_sound_change() {
    let mut s = settings();
    s.queue_capacity = 16;
    let (mut r, mut h) = Render::new(&s);
    send(
        &mut h,
        RenderCommand::LoadStyle(crate::support::style(vec![crate::support::marked(
            fk_model::section::Section::Main(fk_model::section::Variation::A),
            40,
        )])),
    );
    send(
        &mut h,
        RenderCommand::Transport(fk_model::transport::Request::StartStop),
    );
    run(&mut r, BLOCK);
    // Fill the garbage queue and never drain it.
    let mut queued = 0;
    while queued < 40 {
        if h.commands.slots() > 2 {
            send(&mut h, set(KEYBOARD, 0, &sine()));
            queued += 1;
        }
        run(&mut r, BLOCK);
        if h.telemetry.garbage_waiting() == 16 && h.commands.slots() > 2 {
            break;
        }
    }
    assert_eq!(h.telemetry.garbage_waiting(), 16);
    send(&mut h, set(KEYBOARD, 0, &sine()));
    send(
        &mut h,
        RenderCommand::Transport(fk_model::transport::Request::Panic),
    );
    run(&mut r, BLOCK);
    assert_eq!(r.position(), None, "Panic waited behind the sound change");
}

fn set_adjusted(inst: &Arc<fk_synth::Instrument>, adjust: SoundAdjust) -> RenderCommand {
    RenderCommand::SetInstrument {
        group: KEYBOARD as u8,
        channel: 0,
        instrument: Some(Arc::clone(inst)),
        adjust,
    }
}

fn key(on: bool, key: u8, vel: u8) -> RenderCommand {
    RenderCommand::Channel {
        group: KEYBOARD as u8,
        msg: if on {
            MidiMessage::NoteOn { ch: 0, key, vel }
        } else {
            MidiMessage::NoteOff { ch: 0, key, vel }
        },
    }
}

#[test]
fn adjust_transposes_and_maps_velocity() {
    use fk_model::soundmap::{VelocityZone, ZoneAction};
    let (mut r, mut h) = render();
    let zones = [VelocityZone {
        lo: 101,
        hi: 127,
        action: ZoneAction::Drop,
    }];
    send(
        &mut h,
        set_adjusted(&sine(), SoundAdjust::from_resolved(12, 0.0, &zones)),
    );
    send(&mut h, key(true, 60, 90));
    send(&mut h, key(true, 62, 110));
    send(&mut h, key(false, 60, 0));
    send(&mut h, key(false, 62, 0));
    run(&mut r, BLOCK);
    let sent: Vec<MidiMessage> = r.event_log().iter().map(|e| e.msg).collect();
    assert_eq!(
        sent,
        vec![
            MidiMessage::NoteOn {
                ch: 0,
                key: 72,
                vel: 90
            },
            MidiMessage::NoteOff {
                ch: 0,
                key: 72,
                vel: 0
            },
        ],
        "a dropped note-on leaves its note-off unsent too"
    );
}

#[test]
fn adjust_drops_keys_out_of_range() {
    use fk_model::soundmap::KeyRange;
    let (mut r, mut h) = render();
    let adjust =
        SoundAdjust::from_resolved(0, 0.0, &[]).with_key_range(Some(KeyRange { lo: 0, hi: 95 }));
    send(&mut h, set_adjusted(&sine(), adjust));
    send(&mut h, key(true, 95, 90));
    send(&mut h, key(true, 100, 90));
    send(&mut h, key(false, 95, 0));
    send(&mut h, key(false, 100, 0));
    run(&mut r, BLOCK);
    let keys: Vec<u8> = r
        .event_log()
        .iter()
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => Some(key),
            _ => None,
        })
        .collect();
    assert_eq!(keys, vec![95, 95], "a key out of range plays nothing");
    assert!((0..128u8).all(|k| SoundAdjust::NEUTRAL.plays_key(k)));
}

#[test]
fn adjust_change_with_held_keys_leaves_no_stuck_note() {
    let (mut r, mut h) = render();
    let inst = sine();
    send(
        &mut h,
        set_adjusted(&inst, SoundAdjust::from_resolved(5, 0.0, &[])),
    );
    send(&mut h, key(true, 60, 100));
    run(&mut r, BLOCK);
    send(
        &mut h,
        set_adjusted(&inst, SoundAdjust::from_resolved(-7, -6.0, &[])),
    );
    send(&mut h, key(false, 60, 0));
    // Long enough for the release to finish.
    for _ in 0..200 {
        run(&mut r, BLOCK);
        let _ = h.garbage.pop();
    }
    let offs: Vec<u8> = r
        .event_log()
        .iter()
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOff { key, .. } => Some(key),
            _ => None,
        })
        .collect();
    assert_eq!(offs, vec![65], "the note-off ends the key that sounded");
    assert_eq!(h.telemetry.voices(), 0);
}

#[test]
fn neutral_adjust_and_gain() {
    let n = SoundAdjust::NEUTRAL;
    assert_eq!(n.transpose, 0);
    assert_eq!(n.gain, 1.0);
    assert!((0..128u8).all(|v| n.velocity[usize::from(v)] == v));
    let a = SoundAdjust::from_resolved(0, -6.0, &[]);
    assert!((a.gain - 0.501).abs() < 1e-3);
}

#[test]
fn a_new_telemetry_shows_nothing_playing() {
    let t = fk_engine::Telemetry::default();
    assert_eq!(t.section(), u32::MAX);
    assert_eq!(t.pending(), u32::MAX);
    assert_eq!(t.bar(), 0);
    assert_eq!(t.chord(), 0);
}

#[test]
fn a_streamed_sample_plays_through_the_reader_thread() {
    let dir = std::env::temp_dir().join(format!("fk-engine-stream-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = fk_synth::testing::WavWriter::new(SR, 1)
        .samples(&vec![0.5; 200_000])
        .build();
    std::fs::write(dir.join("big.wav"), wav).unwrap();
    std::fs::write(
        dir.join("i.sfz"),
        "<region> sample=big.wav pitch_keycenter=60 ampeg_release=0",
    )
    .unwrap();
    let mut cfg = fk_model::config::Config::default();
    cfg.sound.stream_threshold_bytes = 64 << 10;
    cfg.sound.stream_preload_frames = 4096;
    let opts = fk_synth::LoadOptions::from_config(&cfg);
    let bank =
        fk_synth::sfz::load_sfz(&dir.join("i.sfz"), &fk_synth::sfz::DiskFiles, &opts).unwrap();
    let inst = Arc::new(bank.presets[0].instrument.clone());
    assert!(inst.samples[0].stream.is_some());

    let (mut r, mut h) = render();
    assert!(h.stream.is_some(), "the default settings stream");
    send(&mut h, set(KEYBOARD, 0, &inst));
    send(&mut h, note_on(60));
    run(&mut r, BLOCK);
    // Wait on the reader, not on a clock.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while h.telemetry.stream_frames() < 8192 && std::time::Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert!(h.telemetry.stream_frames() >= 8192, "the reader read ahead");
    let out = run(&mut r, 8000);
    // Stereo frames: the preload ends near frame 4096.
    let past: Vec<f32> = out.chunks(2).skip(5000).map(|f| f[0]).collect();
    assert!(peak(&past) > 0.1, "frames past the preload sound");
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn render_set_insert_distorts_right_1() {
    use fk_model::insert::{InsertKind, InsertSettings};
    use fk_model::zones::KeyboardPart;
    let plain = {
        let (mut r, mut h) = render();
        send(&mut h, set(KEYBOARD, 0, &sine()));
        send(&mut h, note_on(60));
        run(&mut r, 4800)
    };
    let (mut r, mut h) = render();
    send(&mut h, set(KEYBOARD, 0, &sine()));
    send(
        &mut h,
        RenderCommand::SetInsert {
            part: KeyboardPart::Right1,
            settings: InsertSettings::for_kind(InsertKind::Distortion),
        },
    );
    send(&mut h, note_on(60));
    let out = run(&mut r, 4800);
    assert!(peak(&out) > 0.1);
    assert_ne!(out, plain);
    // Back to none: the part plays as before.
    let (mut r, mut h) = render();
    send(&mut h, set(KEYBOARD, 0, &sine()));
    send(
        &mut h,
        RenderCommand::SetInsert {
            part: KeyboardPart::Right1,
            settings: InsertSettings::default(),
        },
    );
    send(&mut h, RenderCommand::SetRotaryFast(true));
    send(&mut h, note_on(60));
    assert_eq!(run(&mut r, 4800), plain);
}
