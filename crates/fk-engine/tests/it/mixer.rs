//! The part mixer (R69, R70): fader overrides on the style and song
//! groups, remembered per file.

use fk_engine::conductor::Command;
use fk_model::config::Config;
use fk_model::control::{ControlAction, ControlEvent};
use fk_model::mixer::MixTarget;
use fk_model::transport::Request;

use crate::conductor::Rig;
use crate::support::{BAR_FRAMES, run, song_bytes};

/// Part 1 (Rhythm 2, channel 10): it plays without a chord.
const PART: u8 = 1;

/// A style whose setup sets part 1's volume to `setup`, and whose Main B
/// sets it to `main_b` as it starts.
fn style(setup: u8, main_b: u8) -> Vec<u8> {
    use fk_midi::testing::{SmfWriter, meta};
    let bar = 480 * 4;
    let events: Vec<(u32, Vec<u8>)> = vec![
        (0, meta(0x51, &[0x07, 0xA1, 0x20])),
        (0, meta(0x58, &[4, 2, 24, 8])),
        (0, meta(0x06, b"SFF1")),
        (0, meta(0x06, b"SInt")),
        (0, vec![0xB9, 7, setup]),
        (bar, meta(0x06, b"Main A")),
        (0, vec![0x99, 36, 100]),
        (240, vec![0x89, 36, 0]),
        (bar - 240, meta(0x06, b"Main B")),
        (0, vec![0xB9, 7, main_b]),
        (0, vec![0x99, 38, 100]),
        (240, vec![0x89, 38, 0]),
        (bar - 240, meta(0x01, b"")),
    ];
    SmfWriter::new(0, 480).track(&events).build()
}

fn steps(rig: &mut Rig, n: usize) {
    for _ in 0..n {
        rig.tick(10);
    }
}

fn set(rig: &Rig, target: MixTarget, value: Option<u8>) {
    rig.send(Command::SetMixVolume { target, value });
}

#[test]
fn an_override_reaches_the_synth_and_the_fader() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    assert_eq!(rig.h.telemetry.style_volume(PART), 90);
    set(&rig, MixTarget::Style(PART), Some(40));
    steps(&mut rig, 2);
    assert_eq!(rig.h.telemetry.style_volume(PART), 40);
    assert_eq!(rig.snap().style_overrides[usize::from(PART)], Some(40));
    assert_eq!(rig.h.telemetry.style_volume(0), 100, "untouched");
}

#[test]
fn an_override_holds_across_sections() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    set(&rig, MixTarget::Style(PART), Some(40));
    rig.send(Command::Transport(Request::StartStop));
    rig.send(Command::Transport(Request::Variation(
        fk_model::section::Variation::B,
    )));
    steps(&mut rig, 2);
    run(&mut rig.r, 2 * BAR_FRAMES as usize);
    steps(&mut rig, 2);
    assert_eq!(rig.h.telemetry.style_volume(PART), 40);
    // Cleared, the file's last volume comes back.
    set(&rig, MixTarget::Style(PART), None);
    steps(&mut rig, 2);
    assert_eq!(rig.h.telemetry.style_volume(PART), 110);
}

#[test]
fn a_style_brings_back_its_mix() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    let b = rig.file("B.sty", &style(80, 110));
    rig.send(Command::OpenStyle(a.clone()));
    steps(&mut rig, 3);
    set(&rig, MixTarget::Style(PART), Some(40));
    steps(&mut rig, 1);
    rig.send(Command::OpenStyle(b));
    steps(&mut rig, 3);
    assert_eq!(rig.h.telemetry.style_volume(PART), 80);
    assert_eq!(rig.snap().style_overrides, [None; 8]);
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    assert_eq!(rig.h.telemetry.style_volume(PART), 40);
    assert_eq!(rig.snap().style_overrides[usize::from(PART)], Some(40));
}

#[test]
fn ending_a_preview_restores_the_overrides() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    let b = rig.file("B.sty", &style(80, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    set(&rig, MixTarget::Style(PART), Some(40));
    steps(&mut rig, 1);
    rig.send(Command::Preview(Some(b)));
    steps(&mut rig, 3);
    assert_eq!(rig.h.telemetry.style_volume(PART), 80);
    rig.send(Command::Preview(None));
    steps(&mut rig, 3);
    assert_eq!(rig.h.telemetry.style_volume(PART), 40);
}

#[test]
fn a_song_channel_override() {
    let mut rig = loaded(Config::default());
    let bytes = song_bytes(&[
        (0, vec![0xB3, 7, 70]),
        (0, vec![0x93, 60, 100]),
        (480, vec![0x83, 60, 0]),
    ]);
    let s = rig.file("s.mid", &bytes);
    rig.send(Command::OpenSong(s.clone()));
    steps(&mut rig, 3);
    rig.send(Command::Song(fk_engine::SongRequest::PlayPause));
    steps(&mut rig, 3);
    assert_eq!(rig.h.telemetry.song_volume(3), 70);
    set(&rig, MixTarget::Song(3), Some(20));
    steps(&mut rig, 2);
    assert_eq!(rig.h.telemetry.song_volume(3), 20);
    assert_eq!(rig.snap().song_overrides[3], Some(20));
    rest(&mut rig);
    let snap = rig.snap();
    let e = snap
        .mixes
        .entries()
        .iter()
        .find(|e| e.path == s.to_string_lossy());
    assert_eq!(e.map(|e| e.volumes.len()), Some(16));
}

#[test]
fn reset_forgets_the_file() {
    let mut rig = loaded(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a.clone()));
    steps(&mut rig, 3);
    set(&rig, MixTarget::Style(PART), Some(40));
    set(&rig, MixTarget::Style(3), Some(10));
    rest(&mut rig);
    assert_eq!(rig.snap().mixes.entries().len(), 1);
    rig.send(Command::ResetMix { song: false });
    rest(&mut rig);
    assert!(rig.snap().mixes.entries().is_empty());
    assert_eq!(rig.snap().style_overrides, [None; 8]);
    assert_eq!(rig.h.telemetry.style_volume(PART), 90);
}

#[test]
fn a_controller_gesture_saves_once() {
    let mut rig = loaded(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    let before = rig.snap().mixes_revision;
    for v in 0..20u8 {
        assert!(
            rig.h
                .control
                .send(ControlEvent::Value(ControlAction::StyleVolume(PART), v * 5))
                .is_ok()
        );
        rig.tick(10);
    }
    assert_eq!(rig.snap().mixes_revision, before, "not while it moves");
    assert_eq!(rig.h.telemetry.style_volume(PART), 95);
    for _ in 0..12 {
        rig.tick(100);
    }
    assert_eq!(rig.snap().mixes_revision, before + 1);
}

#[test]
fn the_render_applies_overrides_without_allocating() {
    use crate::support::{BLOCK, render, send, style_with_setup};
    use fk_backends::AudioCallback;
    use fk_engine::RenderCommand;
    use fk_midi::MidiMessage;
    use fk_style::{StyleEvent, StyleEventKind};
    let (mut r, mut h) = render();
    let cc = |value| StyleEvent {
        tick: 0,
        kind: StyleEventKind::Channel(MidiMessage::ControlChange {
            ch: 9,
            cc: 7,
            value,
        }),
    };
    let mut events = crate::support::note(9, 36, 0, 240).to_vec();
    events.push(cc(110));
    let style = style_with_setup(
        vec![cc(90)],
        vec![(
            fk_model::section::Section::Main(fk_model::section::Variation::A),
            crate::support::BAR,
            events,
        )],
    );
    send(&mut h, RenderCommand::LoadStyle(style));
    send(&mut h, RenderCommand::Transport(Request::StartStop));
    let mut buf = vec![0.0f32; BLOCK * 2];
    r.process(&mut buf, BLOCK, 2);
    send(
        &mut h,
        RenderCommand::SetMixVolume {
            group: fk_engine::ACCOMPANIMENT as u8,
            channel: 9,
            value: Some(40),
        },
    );
    for _ in 0..1600 {
        assert_no_alloc::assert_no_alloc(|| r.process(&mut buf, BLOCK, 2));
    }
    assert_eq!(h.telemetry.style_volume(PART), 40);
}

#[test]
fn the_style_editor_plays_the_files_volumes_and_remembers_nothing() {
    let mut rig = loaded(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a.clone()));
    steps(&mut rig, 3);
    set(&rig, MixTarget::Style(PART), Some(40));
    steps(&mut rig, 2);
    rig.send(Command::EditorCopy);
    steps(&mut rig, 3);
    assert_eq!(rig.snap().style_overrides, [None; 8]);
    assert_eq!(rig.h.telemetry.style_volume(PART), 90);
    set(&rig, MixTarget::Style(PART), Some(20));
    rest(&mut rig);
    let paths: Vec<String> = rig
        .snap()
        .mixes
        .entries()
        .iter()
        .map(|e| e.path.clone())
        .collect();
    assert_eq!(
        paths,
        [a.to_string_lossy().into_owned()],
        "nothing under the editor's style"
    );
    rig.send(Command::EditorClose);
    steps(&mut rig, 3);
    assert_eq!(rig.snap().style_overrides[usize::from(PART)], Some(40));
    assert_eq!(rig.h.telemetry.style_volume(PART), 40);
}

/// Lets the faders rest past the save delay.
fn rest(rig: &mut Rig) {
    for _ in 0..12 {
        rig.tick(100);
    }
}

fn loaded(cfg: Config) -> Rig {
    let rig = Rig::new(cfg);
    rig.send(Command::SetMixes(fk_model::mixer::MixMemory::default()));
    rig
}

#[test]
fn the_memory_is_published_when_the_faders_rest() {
    let mut rig = loaded(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    set(&rig, MixTarget::Style(PART), Some(40));
    steps(&mut rig, 2);
    assert!(rig.snap().mixes.entries().is_empty(), "not on every move");
    rest(&mut rig);
    assert_eq!(rig.snap().mixes.entries().len(), 1);
}

#[test]
fn the_memory_is_not_saved_before_it_is_loaded() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    let before = rig.snap().mixes_revision;
    set(&rig, MixTarget::Style(PART), Some(40));
    rest(&mut rig);
    assert_eq!(
        rig.snap().mixes_revision,
        before,
        "the file on disk is kept"
    );
    assert_eq!(
        rig.h.telemetry.style_volume(PART),
        40,
        "the fader still works"
    );
}

#[test]
fn a_shutdown_publishes_a_fader_still_moving() {
    let mut rig = loaded(Config::default());
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    let before = rig.snap().mixes_revision;
    set(&rig, MixTarget::Style(PART), Some(40));
    rig.tick(10);
    rig.send(Command::Shutdown);
    rig.tick(10);
    assert_eq!(rig.snap().mixes_revision, before + 1);
    assert_eq!(rig.snap().mixes.entries().len(), 1);
}

#[test]
fn a_shutdown_with_a_full_queue_still_publishes_the_fader() {
    let mut cfg = Config::default();
    cfg.tuning.conductor_queue_capacity = 16;
    let mut rig = loaded(cfg);
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    set(&rig, MixTarget::Style(PART), Some(40));
    rig.tick(10);
    let Rig { c, h, r, .. } = rig;
    // The queue refuses the Shutdown command: only the flag arrives.
    while h.send(Command::SetPorts(Vec::new())) {}
    h.shutdown();
    let Ok(thread) = c.spawn(std::time::Duration::from_millis(10)) else {
        panic!("no thread");
    };
    assert!(thread.join().is_ok());
    assert_eq!(h.snapshot.load().mixes.entries().len(), 1);
    drop(r);
}

#[test]
fn lowering_the_remembered_files_trims_the_memory() {
    use fk_model::mixer::{MixEntry, MixMemory};
    let mut rig = Rig::new(Config::default());
    let entries = (0..3)
        .map(|i| MixEntry {
            path: format!("/{i}.sty"),
            volumes: vec![Some(10)],
        })
        .collect();
    rig.send(Command::SetMixes(MixMemory::from_entries(entries, 10)));
    rig.tick(10);
    let before = rig.snap().mixes_revision;
    let mut cfg = Config::default();
    cfg.mixer.remembered_files = 1;
    rig.send(Command::SetConfig(Box::new(cfg)));
    rest(&mut rig);
    assert_eq!(rig.snap().mixes_revision, before + 1);
    let paths: Vec<String> = rig
        .snap()
        .mixes
        .entries()
        .iter()
        .map(|e| e.path.clone())
        .collect();
    assert_eq!(paths, ["/2.sty"]);
}

#[test]
fn the_midi_output_gets_the_faders_volume() {
    use fk_midi::MidiMessage;
    use fk_model::config::MidiOutRoute::{Off, OutOnly};
    let mut cfg = Config::default();
    cfg.midi_out.groups = [Off, OutOnly, Off];
    let mut rig = loaded(cfg);
    let a = rig.file("A.sty", &style(90, 110));
    rig.send(Command::OpenStyle(a));
    steps(&mut rig, 3);
    // What went out as the style loaded, before the fader moved.
    if let Some(c) = rig.midi_out.as_mut() {
        while c.pop().is_ok() {}
    }
    set(&rig, MixTarget::Style(PART), Some(40));
    steps(&mut rig, 2);
    rig.send(Command::Transport(Request::StartStop));
    for _ in 0..4 {
        rig.tick(10);
        run(&mut rig.r, BAR_FRAMES as usize / 2);
    }
    let c = rig.midi_out.as_mut().expect("queue");
    let sent: Vec<MidiMessage> = std::iter::from_fn(|| c.pop().ok()).collect();
    let volumes: Vec<u8> = sent
        .iter()
        .filter_map(|m| match m {
            MidiMessage::ControlChange {
                ch: 9,
                cc: 7,
                value,
            } => Some(*value),
            _ => None,
        })
        .collect();
    assert!(volumes.contains(&40), "the fader goes out: {volumes:?}");
    assert!(
        !volumes.contains(&90),
        "the file's volume does not: {volumes:?}"
    );
}
