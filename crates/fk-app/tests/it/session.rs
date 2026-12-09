#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::time::{Duration, Instant};

use fk_app::session::{ServiceRequest, Session};
use fk_engine::audio::AudioStatus;
use fk_engine::conductor::Command;
use fk_model::control::ControlAction;
use fk_store::AppPaths;

use crate::support::{
    devices, fast_config, lock, pump, sf2_file, style_file, until, wait_for, world,
};

fn paths(dir: &tempfile::TempDir) -> AppPaths {
    AppPaths::from_home(Some(dir.path().to_path_buf())).unwrap()
}

#[test]
fn starts_with_no_device_and_no_port() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    let snap = &s.handle.snapshot;
    assert!(wait_for(snap, |x| matches!(
        x.audio.as_ref().map(|a| &a.status),
        Some(AudioStatus::Lost { .. })
    )));
    assert!(snap.load().ports.is_empty());
    {
        let mut world = lock(&w);
        world.audio_present = true;
        world.ports = vec!["Piano".into()];
    }
    assert!(wait_for(snap, |x| matches!(
        x.audio.as_ref().map(|a| &a.status),
        Some(AudioStatus::Running { .. })
    )));
    assert!(wait_for(snap, |x| x.ports == vec![("Piano".to_string(), true)]));
    s.shutdown();
}

#[test]
fn nothing_plays_after_start() {
    let dir = tempfile::tempdir().unwrap();
    let sf2 = dir.path().join("gm.sf2");
    std::fs::write(&sf2, sf2_file()).unwrap();
    fast_config(dir.path(), |c| {
        c.sound.sources = vec![sf2.to_string_lossy().into_owned()];
        c.arranger.sync_start = true;
    });
    let w = world();
    lock(&w).audio_present = true;
    let s = Session::start(paths(&dir), devices(&w));
    assert!(wait_for(&s.handle.snapshot, |x| x.sources.len() == 1));
    pump(&w, 400);
    assert_eq!(s.handle.telemetry.section(), u32::MAX);
    assert_eq!(s.handle.telemetry.voices(), 0);
    s.shutdown();
}

#[test]
fn a_corrupt_config_starts_with_defaults() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.json"), "{").unwrap();
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    let snap = s.handle.snapshot.load_full();
    assert_eq!(*snap.config, {
        let mut c = fk_model::config::Config::default();
        c.validate();
        c
    });
    let quarantined = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .any(|e| e.file_name().to_string_lossy().contains("corrupt"));
    assert!(quarantined);
    s.shutdown();
}

#[test]
fn a_learned_binding_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    assert!(s.handle.send(Command::Learn(Some(ControlAction::Fill))));
    assert!(until(|| s
        .handle
        .learning
        .load(std::sync::atomic::Ordering::Relaxed)));
    s.hub.receive(0, &[0xB0, 80, 127], 1);
    let file = dir.path().join("config.json");
    assert!(until(
        || std::fs::read_to_string(&file).is_ok_and(|t| t.contains("Fill") && t.contains("80"))
    ));
    s.shutdown();
}

#[test]
fn open_style_runs_the_dialog_off_the_ui_thread() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let style = dir.path().join("Waltz.sty");
    std::fs::write(&style, style_file()).unwrap();
    let w = world();
    lock(&w).style_to_open = Some(style);
    let s = Session::start(paths(&dir), devices(&w));
    assert!(s.request(ServiceRequest::OpenStyle));
    assert!(wait_for(&s.handle.snapshot, |x| x
        .style
        .as_ref()
        .is_some_and(|st| st.name == "Waltz")));
    s.shutdown();
}

#[cfg(unix)]
#[test]
fn quitting_saves_and_does_not_wait_for_loads() {
    let dir = tempfile::tempdir().unwrap();
    let slow = dir.path().join("slow.sf2");
    let made = std::process::Command::new("mkfifo").arg(&slow).status();
    assert!(made.is_ok_and(|s| s.success()));
    fast_config(dir.path(), |c| {
        c.sound.sources = vec![slow.to_string_lossy().into_owned()];
    });
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    assert!(wait_for(&s.handle.snapshot, |x| !x.loading.is_empty()));
    assert!(
        s.handle
            .send(Command::SetZones(fk_model::zones::ZoneSettings::new(60)))
    );
    let file = dir.path().join("config.json");
    let t0 = Instant::now();
    s.shutdown();
    assert!(t0.elapsed() < Duration::from_secs(5));
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("\"split_point\": 60"), "{saved}");
    // Let the blocked loader thread end.
    let _ = std::fs::OpenOptions::new().write(true).open(&slow);
}
