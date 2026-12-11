//! Pad files through the conductor (Phase 5 design §5.4).

use fk_engine::KEYBOARD;
use fk_engine::conductor::Command;
use fk_model::config::Config;
use fk_model::control::ControlAction;

use crate::conductor::Rig;
use crate::support::sf2_file;

/// A one-bar phrase on channel 1 with program 48.
fn phrase_file() -> Vec<u8> {
    use fk_midi::testing::SmfWriter;
    let events: Vec<(u32, Vec<u8>)> = vec![
        (0, vec![0xC0, 48]),
        (0, vec![0x90, 60, 100]),
        (240, vec![0x80, 60, 0]),
    ];
    SmfWriter::new(0, 480).track(&events).build()
}

fn rig_with_pad() -> Rig {
    let mut rig = Rig::new(Config::default());
    let sf2 = rig.file("gm.sf2", &sf2_file(&[(0, 0, "Piano"), (0, 48, "Strings")]));
    rig.send(Command::AddSource(sf2));
    rig.tick(10);
    let pad = rig.file("riff.mid", &phrase_file());
    let mut cfg = (*rig.snap().config).clone();
    cfg.pads.files[0] = Some(pad.to_string_lossy().into_owned());
    rig.send(Command::SetConfig(Box::new(cfg)));
    for _ in 0..3 {
        rig.tick(10);
    }
    rig
}

#[test]
fn a_pad_file_loads_with_its_sound_and_shows_ready() {
    let rig = rig_with_pad();
    let snap = rig.snap();
    assert!(snap.pads[0]);
    assert!(!snap.pads[1]);
    let strings = rig.r.instrument(KEYBOARD, 4).map(|i| i.name.clone());
    assert_eq!(strings.as_deref(), Some("Strings"));
}

#[test]
fn pad_actions_reach_the_render() {
    let mut rig = rig_with_pad();
    rig.send(Command::Control(ControlAction::Pad(0)));
    rig.tick(10);
    assert_eq!(rig.h.telemetry.pads() & 1, 1);
    rig.send(Command::Control(ControlAction::PadsStop));
    rig.tick(10);
    assert_eq!(rig.h.telemetry.pads(), 0);
}

#[test]
fn a_pad_without_a_file_is_not_ready() {
    let mut rig = rig_with_pad();
    let mut cfg = (*rig.snap().config).clone();
    cfg.pads.files[0] = None;
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.tick(10);
    assert!(!rig.snap().pads[0]);
}
