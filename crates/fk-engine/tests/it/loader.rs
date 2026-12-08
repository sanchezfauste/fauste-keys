use std::time::Duration;

use fk_engine::loader::{Job, Loaded, Loader, load_source_file, load_style_file};
use fk_model::config::{Config, SampleStorage};
use fk_model::section::{Section, Variation};
use fk_synth::LoadOptions;

use crate::support::{sf2_file, style_file};

fn opts(max_sample_bytes: u64) -> LoadOptions {
    LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 20,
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
    assert!(err.contains("limit"), "{err}");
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
    let good = dir.path().join("a.sty");
    std::fs::write(&good, style_file()).unwrap();
    let cfg = Config::default();
    let loader = Loader::spawn(1);
    loader.submit(Job::Source {
        path: bad.clone(),
        options: opts(1 << 30),
    });
    loader.submit(Job::Style {
        path: good.clone(),
        max_bytes: cfg.limits.max_style_file_bytes,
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
        Some(Loaded::Style { path, result }) => {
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
