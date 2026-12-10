use std::time::Duration;

use fk_engine::loader::{Job, LoadError, Loaded, Loader, load_source_file, load_style_file};
use fk_model::config::SampleStorage;
use fk_model::section::{Section, Variation};
use fk_synth::LoadOptions;

use crate::support::{sf2_file, style_file};

fn opts(max_sample_bytes: u64) -> LoadOptions {
    LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 20,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    }
}

#[test]
fn style_over_the_size_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sty");
    let bytes = style_file();
    std::fs::write(&path, &bytes).unwrap();
    let style = load_style_file(&path, 1 << 20).unwrap();
    assert!(style.available.contains(Section::Main(Variation::A)));
    let err = load_style_file(&path, bytes.len() as u64 - 1).unwrap_err();
    assert_eq!(
        err,
        LoadError::TooLarge {
            limit: bytes.len() as u64 - 1
        }
    );
    assert!(load_style_file(&dir.path().join("missing.sty"), 1 << 20).is_err());
}

#[test]
fn sf2_source_loads_with_the_memory_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gm.sf2");
    std::fs::write(&path, sf2_file(&[(0, 0, "Piano"), (0, 48, "Strings")])).unwrap();
    let bank = load_source_file(&path, &opts(1 << 30)).unwrap();
    assert_eq!(bank.presets.len(), 2);
    // No memory left: the presets have no sound to play.
    let starved = load_source_file(&path, &opts(0));
    assert!(starved.map_or(true, |b| b.presets.is_empty()));
    let other = dir.path().join("notes.txt");
    std::fs::write(&other, b"hello").unwrap();
    assert!(load_source_file(&other, &opts(1 << 30)).is_err());
}

#[test]
fn a_failed_source_is_reported_and_the_next_job_runs() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("broken.sf2");
    std::fs::write(&bad, b"RIFF\x04\x00\x00\x00sfbk").unwrap();
    let good = dir.path().join("gm.sf2");
    std::fs::write(&good, sf2_file(&[(0, 0, "Piano")])).unwrap();
    let loader = Loader::spawn(1);
    loader.submit(Job::Source {
        path: bad.clone(),
        options: opts(1 << 30),
    });
    loader.submit(Job::Source {
        path: good.clone(),
        options: opts(1 << 30),
    });
    let first = loader.next(Duration::from_secs(10));
    let second = loader.next(Duration::from_secs(10));
    match first {
        Some(Loaded::Source { path, result }) => {
            assert_eq!(path, bad);
            assert!(result.is_err());
        }
        other => panic!("{other:?}"),
    }
    match second {
        Some(Loaded::Source { path, result }) => {
            assert_eq!(path, good);
            assert!(result.is_ok());
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_inline_loader_runs_on_poll() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("a.sty");
    std::fs::write(&good, style_file()).unwrap();
    let loader = Loader::inline();
    loader.submit(Job::Style {
        path: good,
        max_bytes: 1 << 20,
    });
    let done = loader.poll();
    assert_eq!(done.len(), 1);
    assert!(loader.poll().is_empty());
}

/// A named pipe: a source job reading it blocks until a writer opens it
/// and closes it, which stands in for a library that takes long to load.
#[cfg(unix)]
fn fifo(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    let made = std::process::Command::new("mkfifo").arg(&p).status();
    assert!(made.is_ok_and(|s| s.success()), "mkfifo failed");
    p
}

/// Opens the pipe for writing and closes it: the reader sees the end.
#[cfg(unix)]
fn release(p: &std::path::Path) {
    let _ = std::fs::OpenOptions::new().write(true).open(p);
}

#[cfg(unix)]
#[test]
fn a_style_does_not_wait_behind_a_slow_source() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let slow = fifo(dir.path(), "slow.sf2");
    let style = dir.path().join("a.sty");
    std::fs::write(&style, style_file()).unwrap_or_else(|e| panic!("{e}"));
    let loader = Loader::spawn(1);
    loader.submit(Job::Source {
        path: slow.clone(),
        options: opts(1 << 20),
    });
    loader.submit(Job::Style {
        path: style,
        max_bytes: 1 << 20,
    });
    let first = loader.next(Duration::from_secs(5));
    release(&slow);
    assert!(
        matches!(first, Some(Loaded::Style { result: Ok(_), .. })),
        "{first:?}"
    );
}

#[cfg(unix)]
#[test]
fn dropping_the_loader_skips_the_jobs_still_queued() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let first = fifo(dir.path(), "first.sf2");
    let second = fifo(dir.path(), "second.sf2");
    let loader = Loader::spawn(1);
    for p in [&first, &second] {
        loader.submit(Job::Source {
            path: p.clone(),
            options: opts(1 << 20),
        });
    }
    // The writer opens once the loader is reading the first pipe.
    let writer = std::fs::OpenOptions::new().write(true).open(&first);
    let (cancelled, is_cancelled) = crossbeam_channel::bounded(1);
    let (dropped, is_dropped) = crossbeam_channel::bounded(1);
    std::thread::spawn(move || {
        loader.cancel();
        let _ = cancelled.send(());
        drop(loader);
        let _ = dropped.send(());
    });
    assert!(is_cancelled.recv_timeout(Duration::from_secs(5)).is_ok());
    drop(writer);
    let done = is_dropped.recv_timeout(Duration::from_secs(5));
    if done.is_err() {
        // The loader is reading the second pipe: let it end.
        release(&second);
    }
    assert!(done.is_ok(), "the loader ran the queued job before ending");
}

#[test]
fn load_errors_are_typed() {
    let dir = tempfile::tempdir().unwrap();
    let txt = dir.path().join("notes.txt");
    std::fs::write(&txt, b"hello").unwrap();
    assert!(matches!(
        load_source_file(&txt, &opts(1 << 20)),
        Err(LoadError::NotASoundFile)
    ));
    let sty = dir.path().join("a.sty");
    std::fs::write(&sty, style_file()).unwrap();
    assert!(matches!(
        load_style_file(&sty, 16),
        Err(LoadError::TooLarge { limit: 16 })
    ));
    let gone = dir.path().join("gone.sf2");
    assert!(matches!(
        load_source_file(&gone, &opts(1 << 20)),
        Err(LoadError::NotFound)
    ));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = dir.path().join("locked.sf2");
        std::fs::write(&locked, b"RIFF").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads anything; the check only means something for users.
        if std::fs::read(&locked).is_err() {
            assert!(matches!(
                load_source_file(&locked, &opts(1 << 20)),
                Err(LoadError::PermissionDenied)
            ));
        }
    }
    let bad = dir.path().join("bad.sf2");
    std::fs::write(&bad, b"RIFF\x04\x00\x00\x00sfbk").unwrap();
    assert!(matches!(
        load_source_file(&bad, &opts(1 << 20)),
        Err(LoadError::Invalid(_))
    ));
}

#[cfg(unix)]
#[test]
fn dropping_the_loader_does_not_wait_for_the_job_in_progress() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let slow = fifo(dir.path(), "slow.sf2");
    let loader = Loader::spawn(1);
    loader.submit(Job::Source {
        path: slow.clone(),
        options: opts(1 << 20),
    });
    // The writer opens once the loader is reading the pipe.
    let writer = std::fs::OpenOptions::new().write(true).open(&slow);
    let (dropped, is_dropped) = crossbeam_channel::bounded(1);
    std::thread::spawn(move || {
        drop(loader);
        let _ = dropped.send(());
    });
    let done = is_dropped.recv_timeout(Duration::from_secs(5));
    drop(writer);
    assert!(done.is_ok(), "dropping the loader waited for the job");
}
