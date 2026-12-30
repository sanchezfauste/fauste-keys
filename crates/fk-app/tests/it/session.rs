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
    // One visible notice; the conductor has published by then.
    assert!(wait_for(&s.handle.snapshot, |x| x.messages.iter().any(
        |n| n.file == "config.json" && n.error == fk_engine::loader::LoadError::Damaged
    )));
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

#[test]
fn open_song_runs_the_dialog_off_the_ui_thread() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let song = dir.path().join("Ballad.mid");
    let bytes = fk_midi::testing::SmfWriter::new(0, 480)
        .track(&[(0, vec![0x90, 60, 100]), (480, vec![0x80, 60, 0])])
        .build();
    std::fs::write(&song, bytes).unwrap();
    let w = world();
    lock(&w).song_to_open = Some(song);
    let s = Session::start(paths(&dir), devices(&w));
    assert!(s.request(ServiceRequest::OpenSong));
    assert!(wait_for(&s.handle.snapshot, |x| x
        .song
        .as_ref()
        .is_some_and(|song| song.name == "Ballad")));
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
    // Let a loader thread blocked on the pipe end. If the loader quit
    // before taking the job nobody reads the pipe, and this open would
    // wait for ever: it runs on a thread of its own.
    std::thread::spawn(move || {
        let _ = std::fs::OpenOptions::new().write(true).open(&slow);
    });
}

#[test]
fn the_binary_wiring_starts_on_the_null_paths() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |c| c.audio.buffer_frames = 512);
    let paths = paths(&dir);
    let loaded = fk_store::load_config(&paths.config_file(), 3);
    let w = world();
    let mut seen = None;
    let s = fk_app::start_app(paths, loaded, |cfg| {
        seen = Some(cfg.audio.buffer_frames);
        devices(&w)
    });
    // The devices are made from the loaded configuration.
    assert_eq!(seen, Some(512));
    assert_eq!(s.handle.snapshot.load().config.audio.buffer_frames, 512);
    let controller = s.controller();
    use fk_app::ui::controller::Controller;
    assert!(controller.request(ServiceRequest::AddSources));
    let t0 = Instant::now();
    s.shutdown();
    assert!(t0.elapsed() < Duration::from_secs(5));
}

#[test]
fn an_open_dialog_does_not_hold_up_quitting() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let w = world();
    let (release, hold) = crossbeam_channel::unbounded::<()>();
    lock(&w).hold = Some(hold);
    let s = Session::start(paths(&dir), devices(&w));
    assert!(s.request(ServiceRequest::OpenStyle));
    assert!(until(|| lock(&w).dialogs_opened == 1));
    // Asked again while it is open: not a second dialog.
    assert!(s.request(ServiceRequest::OpenStyle));
    assert!(
        s.handle
            .send(Command::SetZones(fk_model::zones::ZoneSettings::new(62)))
    );
    let t0 = Instant::now();
    s.shutdown();
    assert!(
        t0.elapsed() < Duration::from_secs(5),
        "quitting waited for the dialog"
    );
    let saved = std::fs::read_to_string(dir.path().join("config.json")).unwrap();
    assert!(saved.contains("\"split_point\": 62"), "{saved}");
    drop(release);
    std::thread::yield_now();
    assert_eq!(lock(&w).dialogs_opened, 1);
}

#[test]
fn a_corrupt_sound_map_is_kept_and_shown() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    std::fs::write(dir.path().join("soundmap.json"), "{ nope").unwrap();
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    assert!(wait_for(&s.handle.snapshot, |x| x.messages.iter().any(
        |n| n.file == "soundmap.json" && n.error == fk_engine::loader::LoadError::Damaged
    )));
    s.shutdown();
}

#[test]
fn a_map_edit_is_saved_and_reloaded() {
    use fk_model::soundmap::{MapEntry, Target};
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let entry = MapEntry {
        msb: 0,
        lsb: Some(0),
        program: Some(33),
        target: Some(Target::Gm { program: 0 }),
        ..MapEntry::default()
    };
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    assert!(s.handle.send(Command::SetMapEntry(entry.clone())));
    assert!(wait_for(&s.handle.snapshot, |x| x.sound_map_revision > 0));
    s.shutdown();
    let saved = std::fs::read_to_string(dir.path().join("soundmap.json")).unwrap();
    assert!(saved.contains("\"program\": 33"), "{saved}");
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    assert!(wait_for(&s.handle.snapshot, |x| x
        .sound_map
        .entries
        .contains(&entry)));
    s.shutdown();
}

#[test]
fn the_device_list_is_served_off_the_ui_thread() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    assert!(s.request(ServiceRequest::ListAudioDevices));
    assert!(wait_for(&s.handle.snapshot, |x| *x.audio_devices
        == *crate::support::fake_hosts()));
    s.shutdown();
}

#[test]
fn a_library_folder_is_added_and_scanned() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let styles = dir.path().join("styles");
    std::fs::create_dir_all(&styles).unwrap();
    for n in ["a", "b"] {
        std::fs::write(styles.join(format!("{n}.sty")), style_file()).unwrap();
    }
    let w = world();
    lock(&w).folder_to_pick = Some(styles.clone());
    let s = Session::start(paths(&dir), devices(&w));
    assert!(s.request(ServiceRequest::AddLibraryFolder));
    let want = styles.to_string_lossy().into_owned();
    assert!(wait_for(&s.handle.snapshot, |x| x
        .config
        .library
        .folders
        .contains(&want)));
    let view = std::sync::Arc::clone(&s.library.view);
    assert!(until(|| view.load().count == 2));
    s.shutdown();
}

#[test]
fn favourites_toggle_and_are_saved() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let w = world();
    let s = Session::start(paths(&dir), devices(&w));
    let file = s.paths.favourites_file();
    let fav = std::sync::Arc::clone(&s.favourites);
    assert!(s.request(ServiceRequest::ToggleFavourite("/s/a.sty".into())));
    assert!(until(|| fav.load().len() == 1));
    assert!(until(
        || fk_store::load_favourites(&file, 0).0 == ["/s/a.sty"]
    ));
    assert!(s.request(ServiceRequest::ToggleFavourite("/s/a.sty".into())));
    assert!(until(|| fav.load().is_empty()));
    assert!(until(|| fk_store::load_favourites(&file, 0).0.is_empty()));
    s.shutdown();
}

#[test]
fn saved_favourites_load_at_start() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let p = paths(&dir);
    fk_store::save_favourites(&p.favourites_file(), &["/x.sty".to_owned()], 0).unwrap();
    let w = world();
    let s = Session::start(p, devices(&w));
    assert_eq!(**s.favourites.load(), ["/x.sty"]);
    s.shutdown();
}

#[test]
fn banks_are_loaded_and_saved() {
    use fk_engine::conductor::Command;
    use fk_model::registration::Bank;
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let p = paths(&dir);
    fk_store::save_bank(&p.registrations_dir(), &Bank::new("Gig"), 0).unwrap();
    fk_store::save_bank(&p.registrations_dir(), &Bank::new("Other"), 0).unwrap();
    let w = world();
    let s = Session::start(p, devices(&w));
    let snap = || s.handle.snapshot.load_full();
    assert!(until(
        || snap().banks.first().map(|b| b.name.as_str()) == Some("Gig")
    ));
    assert!(s.handle.send(Command::StoreRegistration {
        slot: 2,
        name: "Ballad".to_owned(),
        chord_loop: false,
    }));
    let dir_path = s.paths.registrations_dir();
    assert!(until(|| {
        let (banks, _) = fk_store::load_banks(&dir_path, 0);
        banks
            .first()
            .and_then(|b| b.slots.get(2).cloned().flatten())
            .is_some_and(|r| r.name == "Ballad")
    }));
    s.shutdown();
    // Only the bank that changed was written again.
    assert!(dir_path.join("Gig.json.bak1").exists());
    assert!(!dir_path.join("Other.json.bak1").exists());
}

#[test]
fn setlists_are_loaded_and_saved() {
    use fk_engine::conductor::Command;
    use fk_model::setlist::{Setlist, SetlistEntry};
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let p = paths(&dir);
    fk_store::save_setlist(&p.setlists_dir(), &Setlist::new("Friday"), 0).unwrap();
    fk_store::save_setlist(&p.setlists_dir(), &Setlist::new("Other"), 0).unwrap();
    let w = world();
    let s = Session::start(p, devices(&w));
    let snap = || s.handle.snapshot.load_full();
    assert!(until(|| snap().setlists.len() == 2));
    assert!(s.handle.send(Command::AddSetlistEntry {
        file: "Friday.json".to_owned(),
        entry: SetlistEntry {
            bank: "Gig".to_owned(),
            slot: 1,
            note: "Opener".to_owned(),
            ..SetlistEntry::default()
        },
    }));
    let dir_path = s.paths.setlists_dir();
    assert!(until(|| {
        let (lists, _) = fk_store::load_setlists(&dir_path, 0);
        lists
            .first()
            .is_some_and(|l| l.entries.first().is_some_and(|e| e.note == "Opener"))
    }));
    s.shutdown();
    assert!(dir_path.join("Friday.json.bak1").exists());
    assert!(!dir_path.join("Other.json.bak1").exists());
}

#[test]
fn midi_output_lists_ports_echoes_the_keyboard_and_is_silenced_on_quit() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |c| {
        c.midi_out.port = Some("Module".into());
        c.midi.local_echo = true;
    });
    let w = world();
    lock(&w).out_ports = vec!["Module".into()];
    let s = Session::start(paths(&dir), devices(&w));
    assert!(wait_for(&s.handle.snapshot, |x| x.out_ports
        == vec!["Module".to_owned()]));
    let on = fk_midi::MidiMessage::NoteOn {
        ch: 0,
        key: 60,
        vel: 100,
    };
    assert!(until(|| {
        s.hub.play(on, 0);
        lock(&w).out_sent.contains(&vec![0x90, 60, 100])
    }));
    s.shutdown();
    assert!(lock(&w).out_sent.contains(&vec![0xB0, 123, 0]));
}

#[test]
fn r65_save_as_asks_where_and_writes_the_edited_style() {
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let target = dir.path().join("Mine.sty");
    let w = world();
    lock(&w).style_to_save = Some(target.clone());
    let s = Session::start(paths(&dir), devices(&w));
    assert!(s.handle.send(fk_engine::conductor::Command::EditorNew {
        tempo: 12_000,
        meter: (4, 4),
        sections: vec![(
            fk_model::section::Section::Main(fk_model::section::Variation::A),
            2
        )],
    }));
    assert!(wait_for(&s.handle.snapshot, |x| x.editor.is_some()));
    assert!(s.request(ServiceRequest::EditorSaveAs("Mine".into())));
    assert!(wait_for(&s.handle.snapshot, |x| x
        .editor
        .as_ref()
        .is_some_and(|e| e.path.as_deref() == Some(target.as_path()))));
    let bytes = std::fs::read(&target).unwrap();
    assert!(bytes.starts_with(b"MThd"));
    assert!(bytes.windows(4).any(|w| w == b"CASM"));
    s.shutdown();
}

#[test]
fn the_mix_memory_is_loaded_and_saved() {
    use fk_model::mixer::{MixEntry, MixMemory, MixTarget};
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |c| c.tuning.mix_save_delay_ms = 100);
    let p = paths(&dir);
    let old = MixMemory::from_entries(
        vec![MixEntry {
            path: "/old.sty".into(),
            volumes: vec![Some(5)],
        }],
        10,
    );
    fk_store::save_mixes(&p.mixes_file(), &old, 0).unwrap();
    let style = dir.path().join("A.sty");
    std::fs::write(&style, style_file()).unwrap();
    let w = world();
    let s = Session::start(p, devices(&w));
    let snap = || s.handle.snapshot.load_full();
    assert!(until(|| snap().mixes.entries().len() == 1));
    assert!(s.handle.send(Command::OpenStyle(style.clone())));
    assert!(until(|| snap().style.is_some()));
    assert!(s.handle.send(Command::SetMixVolume {
        target: MixTarget::Style(2),
        value: Some(40),
    }));
    let file = s.paths.mixes_file();
    let path = style.to_string_lossy().into_owned();
    assert!(until(|| {
        let (m, _) = fk_store::load_mixes(&file, 0, 10);
        m.entries().iter().any(|e| e.path == path)
    }));
    s.shutdown();
    let (m, _) = fk_store::load_mixes(&file, 0, 10);
    assert_eq!(m.entries().len(), 2);
}

#[test]
fn quitting_saves_a_mix_still_moving() {
    use fk_model::mixer::MixTarget;
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |c| c.tuning.mix_save_delay_ms = 10_000);
    let p = paths(&dir);
    let style = dir.path().join("A.sty");
    std::fs::write(&style, style_file()).unwrap();
    let w = world();
    let s = Session::start(p, devices(&w));
    let snap = || s.handle.snapshot.load_full();
    assert!(s.handle.send(Command::OpenStyle(style.clone())));
    assert!(until(|| snap().style.is_some()));
    assert!(s.handle.send(Command::SetMixVolume {
        target: MixTarget::Style(2),
        value: Some(40),
    }));
    assert!(until(|| snap().style_overrides[2] == Some(40)));
    let file = s.paths.mixes_file();
    s.shutdown();
    let (m, _) = fk_store::load_mixes(&file, 0, 10);
    assert_eq!(m.entries().len(), 1);
}

#[test]
fn quitting_without_a_change_leaves_the_mix_memory_alone() {
    use fk_model::mixer::{MixEntry, MixMemory};
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let p = paths(&dir);
    let file = p.mixes_file();
    let old = MixMemory::from_entries(
        vec![MixEntry {
            path: "/old.sty".into(),
            volumes: vec![Some(5)],
        }],
        10,
    );
    fk_store::save_mixes(&file, &old, 3).unwrap();
    let listing = || {
        let mut names: Vec<_> = std::fs::read_dir(file.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name()))
            .filter(|n| n.to_string_lossy().starts_with("mixes"))
            .collect();
        names.sort();
        names
    };
    let before = listing();
    let w = world();
    let s = Session::start(p, devices(&w));
    s.shutdown();
    assert_eq!(listing(), before, "no new save, no new backup");
}

#[test]
fn r74_the_next_session_has_the_panel_of_the_last_one() {
    use fk_model::zones::KeyboardPart;
    let dir = tempfile::tempdir().unwrap();
    fast_config(dir.path(), |_| {});
    let style = dir.path().join("A.sty");
    std::fs::write(&style, style_file()).unwrap();
    let w = world();
    lock(&w).audio_present = true;
    let s = Session::start(paths(&dir), devices(&w));
    pump(&w, 400);
    assert!(s.handle.send(Command::OpenStyle(style.clone())));
    assert!(s.handle.send(Command::SetPartVolume {
        part: KeyboardPart::Right1,
        value: 33,
    }));
    let file = s.paths.panel_file();
    let path = style.to_string_lossy().into_owned();
    // Saved while the app runs, so a crash loses nothing.
    assert!(until(|| {
        pump(&w, 50);
        fk_store::load_panel(&file, 0)
            .0
            .is_some_and(|p| p.style.as_ref() == Some(&path) && p.parts[0].volume == 33)
    }));
    // And what is still moving, on quitting.
    assert!(s.handle.send(Command::SetPartVolume {
        part: KeyboardPart::Right1,
        value: 34,
    }));
    s.shutdown();

    let w = world();
    lock(&w).audio_present = true;
    let s = Session::start(paths(&dir), devices(&w));
    assert!(wait_for(&s.handle.snapshot, |x| {
        x.style.as_ref().is_some_and(|st| st.path == style) && x.part_volumes[0] == 34
    }));
    pump(&w, 400);
    assert_eq!(s.handle.telemetry.section(), u32::MAX);
    assert_eq!(s.handle.telemetry.voices(), 0);
    s.shutdown();
}
