//! The panel comes back as it was left (R74).

use std::path::{Path, PathBuf};

use fk_engine::SongRequest;
use fk_engine::conductor::Command;
use fk_engine::snapshot::Front;
use fk_model::config::Config;
use fk_model::organ::OrganSettings;
use fk_model::panel::Panel;
use fk_model::registration::Bank;
use fk_model::section::Variation;
use fk_model::transport::Request;
use fk_model::zones::{KeyboardPart, ZoneSettings};

use crate::conductor::{Rig, running, two_mains_file};
use crate::support::{on, song_bytes, style_file};

fn restore(rig: &mut Rig, panel: Option<Panel>) {
    rig.send(Command::SetBanks(vec![Bank::new("One"), Bank::new("Two")]));
    rig.send(Command::SetMixes(fk_model::mixer::MixMemory::default()));
    rig.send(Command::RestorePanel(panel.map(Box::new)));
    rig.tick(10);
}

/// Long enough for the panel to have rested.
fn rest(rig: &mut Rig) {
    for _ in 0..25 {
        rig.tick(100);
    }
}

fn text(p: &Path) -> Option<String> {
    Some(p.to_string_lossy().into_owned())
}

/// Everything set away from its default by the player.
fn set_up(rig: &mut Rig, style: &Path) {
    rig.send(Command::OpenStyle(style.to_path_buf()));
    rig.tick(10);
    rig.tick(10);
    for r in [
        Request::SetTempo(14_000),
        Request::Variation(Variation::B),
        Request::SetTranspose(2),
        Request::SetMutes(0b101),
        Request::Accompaniment(false),
    ] {
        rig.send(Command::Transport(r));
    }
    let part = KeyboardPart::Right2;
    rig.send(Command::SetOctave { part, octave: 1 });
    rig.send(Command::SetPartVolume { part, value: 50 });
    rig.send(Command::SetOrgan {
        part,
        settings: Some(OrganSettings::default()),
    });
    let arp = fk_model::arpeggio::ArpSettings {
        on: true,
        ..Default::default()
    };
    rig.send(Command::SetArp {
        part,
        settings: arp,
    });
    let mut zones = ZoneSettings::new(rig.snap().zones.split_point);
    zones.accompaniment = false;
    zones.enabled.insert(part);
    rig.send(Command::SetZones(zones));
    rig.send(Command::SetGroupVolume {
        group: 1,
        gain: 0.5,
    });
    rig.send(Command::Control(fk_model::control::ControlAction::NextBank));
}

#[test]
fn r74_the_panel_returns_as_it_was_left_and_nothing_plays() {
    let mut rig = Rig::new(Config::default());
    restore(&mut rig, None);
    let style = rig.file("R.sty", &two_mains_file());
    set_up(&mut rig, &style);
    rest(&mut rig);
    let kept = Panel::clone(&rig.snap().panel);
    assert_eq!(kept.style, text(&style));

    let mut next = Rig::new(Config::default());
    restore(&mut next, Some(kept.clone()));
    rest(&mut next);
    let snap = next.snap();
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(style));
    assert_eq!(next.h.telemetry.tempo(), 14_000);
    assert_eq!(snap.transport.variation, Variation::B.index());
    assert_eq!(snap.transport.transpose, 2);
    assert_eq!(snap.transport.mutes, 0b101);
    assert!(!snap.transport.accompaniment);
    assert!(snap.transport.sync_start, "as configured");
    assert_eq!(snap.octaves[1], 1);
    assert_eq!(snap.part_volumes[1], 50);
    assert_eq!(snap.organs[1], Some(OrganSettings::default()));
    assert!(snap.arps[1].on);
    assert!(!snap.zones.accompaniment);
    assert!(snap.zones.enabled.contains(KeyboardPart::Right2));
    assert_eq!(snap.group_volumes, [1.0, 0.5, 1.0]);
    assert_eq!(snap.bank, 1);
    assert!(!running(&next));
    assert_eq!(next.h.telemetry.voices(), 0);
    // It is what is on disk already: nothing to save.
    assert_eq!(snap.panel_revision, 0);
    assert_eq!(*snap.panel, kept);
}

#[test]
fn r74_a_song_in_front_returns_cued() {
    let mut rig = Rig::new(Config::default());
    let song = rig.file(
        "S.mid",
        &song_bytes(&[(0, on(0, 60)), (480, vec![0x80, 60, 0])]),
    );
    restore(
        &mut rig,
        Some(Panel {
            song: text(&song),
            song_tempo_ratio: 120,
            song_mutes: 1 << 9,
            ..Panel::default()
        }),
    );
    rest(&mut rig);
    let snap = rig.snap();
    assert_eq!(snap.front, Front::Song);
    assert_eq!((snap.song_ratio, snap.song_mutes), (120, 1 << 9));
    assert_eq!(rig.h.telemetry.voices(), 0);
    // Behind the style it is not kept.
    rig.send(Command::ShowStyle);
    rig.send(Command::Song(SongRequest::SetTempoRatio(110)));
    rest(&mut rig);
    let snap = rig.snap();
    assert_eq!(
        (snap.panel.song.clone(), snap.panel.song_tempo_ratio),
        (None, 100)
    );
}

#[test]
fn r74_the_panel_is_published_once_it_rests() {
    let mut rig = Rig::new(Config::default());
    restore(&mut rig, None);
    rest(&mut rig);
    let before = rig.snap().panel_revision;
    for value in 0..20 {
        rig.send(Command::SetPartVolume {
            part: KeyboardPart::Right1,
            value,
        });
        rig.tick(100);
    }
    assert_eq!(rig.snap().panel_revision, before, "still moving");
    rest(&mut rig);
    let snap = rig.snap();
    assert_eq!(snap.panel_revision, before + 1);
    assert_eq!(snap.panel.parts[0].volume, 19);
}

#[test]
fn r74_closing_publishes_a_change_still_moving() {
    let mut rig = Rig::new(Config::default());
    restore(&mut rig, None);
    rest(&mut rig);
    rig.send(Command::SetPartVolume {
        part: KeyboardPart::Right1,
        value: 7,
    });
    rig.send(Command::Shutdown);
    rig.tick(10);
    assert_eq!(rig.snap().panel.parts[0].volume, 7);
}

#[test]
fn r74_closing_before_the_panel_is_back_keeps_the_saved_one() {
    let mut rig = Rig::new(Config::default());
    let style = rig.file("R.sty", &two_mains_file());
    let kept = Panel {
        style: text(&style),
        tempo: 14_000,
        ..Panel::default()
    };
    // Still loading, or loaded and not reported by the render yet.
    for loaded in [false, true] {
        rig.send(Command::RestorePanel(Some(Box::new(kept.clone()))));
        if loaded {
            rig.c.step(std::time::Instant::now());
            assert!(rig.snap().style.is_some() && rig.snap().loading.is_empty());
        }
        rig.send(Command::Shutdown);
        rig.c.step(std::time::Instant::now());
        let snap = rig.snap();
        assert_eq!(snap.panel_revision, 0);
        assert_eq!(*snap.panel, kept);
    }
}

#[test]
fn r74_an_audio_device_slow_to_open_does_not_cost_the_panel() {
    let mut rig = Rig::new(Config::default());
    let style = rig.file("R.sty", &two_mains_file());
    let kept = Panel {
        style: text(&style),
        tempo: 14_000,
        transpose: 3,
        bank: "Bank 1.json".into(),
        ..Panel::default()
    };
    rig.send(Command::RestorePanel(Some(Box::new(kept.clone()))));
    // The conductor goes on; the render has not played a block yet.
    let start = std::time::Instant::now();
    for ms in (0..5_000).step_by(100) {
        rig.c.step(start + std::time::Duration::from_millis(ms));
    }
    assert_eq!(rig.snap().panel_revision, 0);
    rig.send(Command::Shutdown);
    rig.c.step(start + std::time::Duration::from_millis(5_000));
    let snap = rig.snap();
    assert_eq!(snap.panel_revision, 0);
    assert_eq!(*snap.panel, kept);
}

#[test]
fn r74_a_style_that_is_gone_is_told_and_looked_for_again() {
    let mut rig = Rig::new(Config::default());
    let gone = PathBuf::from("/not/here/Gone.sty");
    restore(
        &mut rig,
        Some(Panel {
            style: text(&gone),
            tempo: 14_000,
            transpose: 3,
            bank: "Two.json".into(),
            ..Panel::default()
        }),
    );
    rest(&mut rig);
    let snap = rig.snap();
    assert!(snap.messages.iter().any(|m| m.file == "Gone.sty"));
    assert_eq!(rig.h.telemetry.tempo(), 14_000);
    assert_eq!(snap.transport.transpose, 3);
    assert_eq!(snap.bank, 1);
    assert_eq!(snap.panel.style, text(&gone));
    // Another style takes its place.
    let r = rig.file("R.sty", &style_file());
    rig.send(Command::OpenStyle(r.clone()));
    rest(&mut rig);
    assert_eq!(rig.snap().panel.style, text(&r));
}

/// The style of the drive that is not connected, restored and told.
fn rig_with_a_gone_style() -> (Rig, Option<String>) {
    let mut rig = Rig::new(Config::default());
    let gone = text(Path::new("/not/here/Gone.sty"));
    restore(
        &mut rig,
        Some(Panel {
            style: gone.clone(),
            ..Panel::default()
        }),
    );
    rest(&mut rig);
    (rig, gone)
}

#[test]
fn r74_a_gone_style_is_kept_until_another_one_is_loaded() {
    // A registration with no style.
    let (mut rig, gone) = rig_with_a_gone_style();
    rig.send(Command::StoreRegistration {
        slot: 0,
        name: "No style".into(),
        chord_loop: false,
    });
    rig.send(Command::Control(
        fk_model::control::ControlAction::Registration(0),
    ));
    rest(&mut rig);
    assert_eq!(rig.snap().panel.style, gone);
    // A file that cannot be read.
    let bad = rig.file("Bad.sty", b"not a style at all");
    rig.send(Command::OpenStyle(bad));
    rest(&mut rig);
    assert_eq!(rig.snap().panel.style, gone);
    // A preview, though its style stays loaded.
    let a = rig.file("A.sty", &style_file());
    rig.send(Command::Preview(Some(a)));
    rest(&mut rig);
    rig.send(Command::Preview(None));
    rest(&mut rig);
    assert_eq!(rig.snap().panel.style, gone);
}

#[test]
fn r74_a_new_style_closed_in_the_editor_is_not_kept() {
    let (mut rig, gone) = rig_with_a_gone_style();
    rig.send(Command::EditorNew {
        tempo: 12_000,
        meter: (4, 4),
        sections: vec![(fk_model::section::Section::Main(Variation::A), 1)],
    });
    rest(&mut rig);
    assert!(rig.snap().editor.is_some());
    rig.send(Command::EditorClose);
    rest(&mut rig);
    assert!(rig.snap().editor.is_none());
    assert_eq!(rig.snap().panel.style, gone);
}

#[test]
fn r74_restoring_does_not_save_the_configuration() {
    let mut rig = Rig::new(Config::default());
    rig.tick(10);
    let before = rig.snap().config_revision;
    let mut kept = Panel::default();
    kept.parts[1].on = true;
    restore(&mut rig, Some(kept));
    rest(&mut rig);
    assert!(rig.snap().zones.enabled.contains(KeyboardPart::Right2));
    assert_eq!(rig.snap().config_revision, before);
}

#[test]
fn r74_a_preview_and_the_style_editor_are_not_kept() {
    let mut rig = Rig::new(Config::default());
    let r = rig.file("R.sty", &two_mains_file());
    let a = rig.file("A.sty", &style_file());
    restore(&mut rig, None);
    rig.send(Command::OpenStyle(r.clone()));
    rest(&mut rig);
    let before = rig.snap().panel_revision;
    rig.send(Command::Preview(Some(a)));
    rest(&mut rig);
    assert!(rig.snap().preview.is_some());
    assert_eq!(rig.snap().panel_revision, before);
    rig.send(Command::Preview(None));
    rest(&mut rig);
    rig.send(Command::EditorCopy);
    rest(&mut rig);
    assert!(rig.snap().editor.is_some());
    rig.send(Command::Shutdown);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.panel.style, text(&r));
    assert_eq!(snap.panel_revision, before);
}

#[test]
fn r74_switched_off_nothing_returns_or_is_saved() {
    let mut cfg = Config::default();
    cfg.panel.restore_at_start = false;
    let mut rig = Rig::new(cfg);
    let r = rig.file("R.sty", &two_mains_file());
    restore(
        &mut rig,
        Some(Panel {
            style: text(&r),
            transpose: 3,
            ..Panel::default()
        }),
    );
    rest(&mut rig);
    let snap = rig.snap();
    assert!(snap.style.is_none());
    assert_eq!(snap.transport.transpose, 0);
    rig.send(Command::Transport(Request::SetTranspose(-1)));
    rest(&mut rig);
    rig.send(Command::Shutdown);
    rig.tick(10);
    assert_eq!(rig.snap().panel_revision, 0);
}
