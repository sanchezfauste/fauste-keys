//! Style presets (Phase 5 design §5.2): the `OTSc` setups a style offers,
//! applied to the keyboard parts only when asked.

use fk_engine::conductor::Command;
use fk_model::config::Config;
use fk_model::control::{ControlAction, SoundChoice};

use crate::conductor::Rig;
use crate::support::{sf2_file, style_file};

/// The test style with one preset: Right 1 strings at volume 90, Left
/// bass; Right 2 and Right 3 off.
fn style_with_preset() -> Vec<u8> {
    let mut track = Vec::new();
    for e in [&[0xB0, 0, 0][..], &[0xC0, 48], &[0xB0, 7, 90], &[0xC3, 33]] {
        track.push(0);
        track.extend_from_slice(e);
    }
    track.extend([0, 0xFF, 0x2F, 0]);
    let mut otsc = b"MTrk".to_vec();
    otsc.extend((track.len() as u32).to_be_bytes());
    otsc.extend(track);
    let mut bytes = style_file();
    bytes.extend(b"OTSc");
    bytes.extend((otsc.len() as u32).to_be_bytes());
    bytes.extend(otsc);
    bytes
}

fn choice(program: u8) -> SoundChoice {
    SoundChoice {
        source: "gm.sf2".into(),
        bank: 0,
        program,
    }
}

fn rig() -> Rig {
    let mut rig = Rig::new(Config::default());
    let sf2 = rig.file(
        "gm.sf2",
        &sf2_file(&[(0, 0, "Piano"), (0, 48, "Strings"), (0, 33, "Bass")]),
    );
    rig.send(Command::AddSource(sf2));
    rig.tick(10);
    let style = rig.file("p.sty", &style_with_preset());
    rig.send(Command::OpenStyle(style));
    for _ in 0..3 {
        rig.tick(10);
    }
    rig
}

#[test]
fn a_style_offers_its_presets_without_applying_them() {
    let rig = rig();
    let snap = rig.snap();
    let style = snap.style.as_ref().expect("the style loaded");
    assert_eq!(style.presets, 1);
    assert_eq!(snap.keyboard[0].as_deref(), Some("Piano"));
}

#[test]
fn a_preset_sets_up_the_keyboard_parts() {
    let mut rig = rig();
    let zones = rig.snap().zones;
    rig.send(Command::Transport(
        fk_model::transport::Request::Accompaniment(false),
    ));
    rig.send(Command::Control(ControlAction::StylePreset(0)));
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.keyboard[0].as_deref(), Some("Strings"));
    assert_eq!(snap.config.sound.keyboard[0], Some(choice(48)));
    assert_eq!(snap.config.sound.keyboard[3], Some(choice(33)));
    assert_eq!(snap.part_volumes[0], 90);
    // Which parts are on is not in the preset's sounds: left as it was.
    assert_eq!(snap.zones, zones);
    assert!(snap.transport.accompaniment);
}

#[test]
fn a_preset_the_style_lacks_does_nothing() {
    let mut rig = rig();
    let before = rig.snap().config_revision;
    rig.send(Command::Control(ControlAction::StylePreset(3)));
    rig.tick(10);
    assert_eq!(rig.snap().config_revision, before);
}

#[test]
fn a_preset_whose_sound_is_missing_keeps_the_part_sound() {
    // No sound library: nothing resolves.
    let mut cfg = Config::default();
    cfg.sound.keyboard[0] = Some(choice(5));
    let mut rig = Rig::new(cfg);
    let style = rig.file("p.sty", &style_with_preset());
    rig.send(Command::OpenStyle(style));
    for _ in 0..3 {
        rig.tick(10);
    }
    rig.send(Command::Control(ControlAction::StylePreset(0)));
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.config.sound.keyboard[0], Some(choice(5)));
    assert_eq!(snap.part_volumes[0], 90);
}

#[test]
fn a_preset_is_not_taken_from_a_style_preview() {
    let mut rig = rig();
    let other = rig.file("q.sty", &style_with_preset());
    rig.send(Command::Preview(Some(other)));
    for _ in 0..3 {
        rig.tick(10);
    }
    let before = rig.snap().config_revision;
    rig.send(Command::Control(ControlAction::StylePreset(0)));
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.config_revision, before);
    assert_eq!(snap.keyboard[0].as_deref(), Some("Piano"));
}

#[test]
fn a_loaded_style_shows_its_time_signature() {
    let mut rig = Rig::new(Config::default());
    let mut waltz = (*crate::support::style(vec![crate::support::marked(
        fk_model::section::Section::Main(fk_model::section::Variation::A),
        60,
    )]))
    .clone();
    waltz.time_signature = (3, 4);
    let path = rig.file("w.sty", &fk_style::write_style(&waltz));
    rig.send(Command::OpenStyle(path));
    for _ in 0..3 {
        rig.tick(10);
    }
    let snap = rig.snap();
    let style = snap.style.as_ref().expect("the style loaded");
    assert_eq!(style.time_signature, (3, 4));
}
