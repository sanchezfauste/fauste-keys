//! Recording (Phase 6 design §6.1, R40–R43).

use fk_engine::recorder::{RecEvent, Recording, WavWriter, smf_bytes};
use fk_midi::{EventKind, MetaEvent, MidiMessage, parse_smf};

fn on(frame: u64, group: u8, ch: u8, key: u8) -> RecEvent {
    RecEvent {
        frame,
        group,
        msg: MidiMessage::NoteOn { ch, key, vel: 100 },
    }
}

#[test]
fn r41_the_wav_is_float_stereo_with_its_sizes() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("take.wav");
    let mut w = WavWriter::create(&path, 48_000).expect("created");
    w.write(&[0.5, -0.5, 0.25, -0.25, 1.0, -1.0])
        .expect("written");
    w.finish().expect("finished");
    let b = std::fs::read(&path).expect("read");
    assert_eq!(&b[0..4], b"RIFF");
    assert_eq!(
        u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize,
        b.len() - 8
    );
    assert_eq!(&b[8..16], b"WAVEfmt ");
    // IEEE float, two channels, 48 kHz, 32 bits.
    assert_eq!(u16::from_le_bytes([b[20], b[21]]), 3);
    assert_eq!(u16::from_le_bytes([b[22], b[23]]), 2);
    assert_eq!(u32::from_le_bytes([b[24], b[25], b[26], b[27]]), 48_000);
    assert_eq!(u16::from_le_bytes([b[34], b[35]]), 32);
    let data = b.windows(4).position(|w| w == b"data").expect("data chunk");
    let size = u32::from_le_bytes([b[data + 4], b[data + 5], b[data + 6], b[data + 7]]);
    assert_eq!(size, 24);
    let first = f32::from_le_bytes([b[data + 8], b[data + 9], b[data + 10], b[data + 11]]);
    assert_eq!(first, 0.5);
}

#[test]
fn r42_the_midi_file_has_a_track_per_group_at_exact_time() {
    // 120 BPM at 48 kHz: half a second is a quarter, 960 ticks.
    let events = [on(24_000, 0, 0, 60), on(48_000, 1, 9, 36)];
    let bytes = smf_bytes(&[(1, 9, 0, 33)], 12_000, 48_000, &events, 96_000);
    let smf = parse_smf(&bytes, usize::MAX).expect("parses");
    assert_eq!(smf.format, 1);
    // A tempo track and keyboard, accompaniment and song.
    assert_eq!(smf.tracks.len(), 4);
    let tempo = smf.tracks[0].events.iter().find_map(|e| match &e.kind {
        EventKind::Meta(MetaEvent::Tempo(us)) => Some(*us),
        _ => None,
    });
    assert_eq!(tempo, Some(500_000));
    let channel = |t: usize| -> Vec<(u64, MidiMessage)> {
        smf.tracks[t]
            .events
            .iter()
            .filter_map(|e| match e.kind {
                EventKind::Channel(m) => Some((e.tick, m)),
                _ => None,
            })
            .collect()
    };
    let port = |t: usize| {
        smf.tracks[t].events.iter().find_map(|e| match &e.kind {
            EventKind::Meta(MetaEvent::Other { kind: 0x21, data }) => data.first().copied(),
            _ => None,
        })
    };
    assert_eq!((port(1), port(2), port(3)), (Some(0), Some(1), Some(2)));
    // The keyboard note at 960, ended at the stop (96 000 frames = 3840).
    assert_eq!(
        channel(1),
        vec![
            (
                960,
                MidiMessage::NoteOn {
                    ch: 0,
                    key: 60,
                    vel: 100
                }
            ),
            (
                3840,
                MidiMessage::NoteOff {
                    ch: 0,
                    key: 60,
                    vel: 0
                }
            ),
        ]
    );
    // The accompaniment's setup comes first: bank 0, program 33.
    let acc = channel(2);
    assert_eq!(
        acc.first(),
        Some(&(
            0,
            MidiMessage::ControlChange {
                ch: 9,
                cc: 0,
                value: 0
            }
        ))
    );
    assert!(acc.contains(&(0, MidiMessage::ProgramChange { ch: 9, program: 33 })));
    assert!(acc.contains(&(
        1920,
        MidiMessage::NoteOn {
            ch: 9,
            key: 36,
            vel: 100
        }
    )));
}

#[test]
fn r43_a_recording_thread_finishes_both_files() {
    let dir = tempfile::tempdir().expect("dir");
    let wav = dir.path().join("t.wav");
    let mid = dir.path().join("t.mid");
    let (rec, mut tap) = Recording::start(
        wav.clone(),
        mid.clone(),
        48_000,
        Vec::new(),
        12_000,
        (4800, 64),
    )
    .expect("started");
    for _ in 0..100 {
        let _ = tap.audio.push(0.1);
    }
    let _ = tap.midi.push(on(0, 0, 0, 60));
    drop(tap);
    let summary = rec.stop().expect("finished");
    assert_eq!(summary.frames, 50);
    let b = std::fs::read(&wav).expect("wav");
    assert_eq!(b.len(), 44 + 400);
    let smf = parse_smf(&std::fs::read(&mid).expect("mid"), usize::MAX).expect("parses");
    assert_eq!(smf.tracks.len(), 4);
}

mod render_tap {
    use fk_engine::recorder::{RecEvent, RecordTap};
    use fk_engine::{Garbage, KEYBOARD, RenderCommand, SoundAdjust};
    use fk_midi::MidiMessage;

    use crate::support::{BLOCK, render, run, send, sine};

    fn tap(
        samples: usize,
        events: usize,
    ) -> (RecordTap, rtrb::Consumer<f32>, rtrb::Consumer<RecEvent>) {
        let (audio, a) = rtrb::RingBuffer::new(samples);
        let (midi, m) = rtrb::RingBuffer::new(events);
        (RecordTap { audio, midi }, a, m)
    }

    fn drain<T>(c: &mut rtrb::Consumer<T>) -> Vec<T> {
        std::iter::from_fn(|| c.pop().ok()).collect()
    }

    #[test]
    fn r41_the_tap_gets_the_mix_and_what_the_synth_received() {
        let (mut r, mut h) = render();
        send(
            &mut h,
            RenderCommand::SetInstrument {
                group: KEYBOARD as u8,
                channel: 0,
                instrument: Some(sine()),
                adjust: SoundAdjust::NEUTRAL,
            },
        );
        // Before the recording: not recorded.
        let _ = run(&mut r, BLOCK);
        let (t, mut audio, mut midi) = tap(1 << 16, 64);
        send(&mut h, RenderCommand::Record(Some(Box::new(t))));
        let on = MidiMessage::NoteOn {
            ch: 0,
            key: 60,
            vel: 100,
        };
        send(
            &mut h,
            RenderCommand::Channel {
                group: KEYBOARD as u8,
                msg: on,
            },
        );
        let heard = run(&mut r, 4 * BLOCK);
        assert_eq!(drain(&mut audio), heard);
        assert_eq!(
            drain(&mut midi),
            vec![RecEvent {
                frame: 0,
                group: 0,
                msg: on
            }]
        );
        // Stopping lets the tap go through the garbage queue.
        send(&mut h, RenderCommand::Record(None));
        let _ = run(&mut r, BLOCK);
        assert!(std::iter::from_fn(|| h.garbage.pop().ok()).any(|g| matches!(g, Garbage::Tap(_))));
        assert!(audio.is_abandoned());
        assert!(drain(&mut audio).len() <= 2 * BLOCK);
    }

    #[test]
    fn r41_a_full_queue_drops_the_pass_and_counts_it() {
        let (mut r, mut h) = render();
        // Room for one pass of stereo only.
        let (t, mut audio, _midi) = tap(2 * BLOCK, 4);
        send(&mut h, RenderCommand::Record(Some(Box::new(t))));
        let _ = run(&mut r, 3 * BLOCK);
        assert_eq!(drain(&mut audio).len(), 2 * BLOCK);
        assert_eq!(h.telemetry.record_dropped(), 2);
    }
}

mod conductor {
    use fk_engine::conductor::Command;
    use fk_midi::MidiMessage;
    use fk_model::config::Config;
    use fk_model::control::ControlAction;

    use crate::conductor::Rig;

    fn files(dir: &std::path::Path, ext: &str) -> Vec<std::path::PathBuf> {
        let mut v: Vec<_> = std::fs::read_dir(dir)
            .map(|d| {
                d.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().is_some_and(|x| x == ext))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    fn rig(dir: &std::path::Path) -> Rig {
        let mut cfg = Config::default();
        cfg.recording.folder = Some(dir.join("takes").to_string_lossy().into_owned());
        Rig::new(cfg)
    }

    #[test]
    fn r40_record_toggles_and_writes_a_wav_and_a_midi_file() {
        let dir = tempfile::tempdir().expect("dir");
        let mut rig = rig(dir.path());
        for _ in 0..3 {
            rig.tick(10);
        }
        // Nothing records by itself (rule 10).
        assert!(rig.snap().recording.is_none());
        assert!(!dir.path().join("takes").exists());
        rig.send(Command::Control(ControlAction::Record));
        rig.tick(10);
        assert!(rig.snap().recording.is_some());
        let played = rig.input.push(fk_engine::InputEvent {
            message: MidiMessage::NoteOn {
                ch: 0,
                key: 60,
                vel: 90,
            },
            arrival_us: 0,
        });
        assert!(played.is_ok());
        for _ in 0..10 {
            rig.tick(10);
        }
        rig.send(Command::Control(ControlAction::Record));
        rig.tick(10);
        assert!(rig.snap().recording.is_none());
        // The render let go of the tap: the writer finishes on its own.
        rig.tick(10);
        rig.c.poll_finishing(true);
        let takes = dir.path().join("takes");
        let wav = files(&takes, "wav");
        let mid = files(&takes, "mid");
        assert_eq!((wav.len(), mid.len()), (1, 1));
        assert_eq!(wav[0].file_stem(), mid[0].file_stem());
        assert!(std::fs::metadata(&wav[0]).expect("wav").len() > 44 + 8 * 128);
        let smf =
            fk_midi::parse_smf(&std::fs::read(&mid[0]).expect("mid"), usize::MAX).expect("parses");
        let keyboard: Vec<_> = smf.tracks[1]
            .events
            .iter()
            .filter_map(|e| match e.kind {
                fk_midi::EventKind::Channel(m) => Some(m),
                _ => None,
            })
            .collect();
        assert!(
            keyboard
                .iter()
                .any(|m| matches!(m, MidiMessage::NoteOn { key: 60, vel, .. } if *vel > 0))
        );
        // The held note was ended at the stop.
        assert!(
            keyboard
                .iter()
                .any(|m| matches!(m, MidiMessage::NoteOff { key: 60, .. }))
        );
    }

    #[test]
    fn r43_a_shutdown_finishes_the_recording() {
        let dir = tempfile::tempdir().expect("dir");
        let mut rig = rig(dir.path());
        rig.send(Command::Control(ControlAction::Record));
        rig.tick(10);
        rig.tick(10);
        rig.c.finish_recording();
        rig.tick(10);
        rig.c.poll_finishing(true);
        let takes = dir.path().join("takes");
        let wav = files(&takes, "wav");
        let b = std::fs::read(&wav[0]).expect("wav");
        let data = u32::from_le_bytes([b[40], b[41], b[42], b[43]]) as usize;
        assert_eq!(data, b.len() - 44);
        assert!(data > 0);
        assert_eq!(files(&takes, "mid").len(), 1);
    }

    #[test]
    fn a_folder_that_cannot_be_made_shows_a_message() {
        let dir = tempfile::tempdir().expect("dir");
        let blocker = dir.path().join("file");
        std::fs::write(&blocker, b"x").expect("file");
        let mut cfg = Config::default();
        cfg.recording.folder = Some(blocker.join("takes").to_string_lossy().into_owned());
        let mut rig = Rig::new(cfg);
        rig.send(Command::Control(ControlAction::Record));
        rig.tick(10);
        rig.tick(10);
        let snap = rig.snap();
        assert!(snap.recording.is_none());
        assert!(
            snap.messages
                .iter()
                .any(|n| matches!(n.error, fk_engine::loader::LoadError::RecordingFailed(_)))
        );
    }
}

/// A full disk mid-recording ends the writer on its own (so the conductor
/// can stop and tell), and the MIDI file is still written.
#[cfg(target_os = "linux")]
#[test]
fn r43_a_write_failure_ends_the_recording_and_keeps_the_midi() {
    let dir = tempfile::tempdir().expect("dir");
    let mid = dir.path().join("t.mid");
    let (rec, mut tap) = Recording::start(
        std::path::PathBuf::from("/dev/full"),
        mid.clone(),
        48_000,
        Vec::new(),
        12_000,
        (1 << 16, 64),
    )
    .expect("started");
    let _ = tap.midi.push(on(0, 0, 0, 60));
    let mut ended = false;
    for _ in 0..500 {
        while tap.audio.slots() > 0 {
            let _ = tap.audio.push(0.1);
        }
        if rec.is_finished() {
            ended = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ended, "the writer kept going after the disk filled");
    assert!(rec.stop().is_err());
    let smf = parse_smf(&std::fs::read(&mid).expect("mid"), usize::MAX).expect("parses");
    assert_eq!(smf.tracks.len(), 4);
    drop(tap);
}

/// The writer ends by itself once the render lets go of the tap: stopping
/// never makes the conductor wait for the disk.
#[test]
fn r43_the_writer_ends_when_the_tap_is_let_go() {
    let dir = tempfile::tempdir().expect("dir");
    let (rec, tap) = Recording::start(
        dir.path().join("t.wav"),
        dir.path().join("t.mid"),
        48_000,
        Vec::new(),
        12_000,
        (4800, 64),
    )
    .expect("started");
    drop(tap);
    let ended = (0..300).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        rec.is_finished()
    });
    assert!(ended);
    assert!(rec.stop().is_ok());
}
