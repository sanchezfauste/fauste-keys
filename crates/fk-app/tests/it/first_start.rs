#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use fk_app::first_start::{find_system_soundfont, prefill_sources};
use fk_store::{LoadSource, LoadedConfig};

fn touch(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, b"RIFF").unwrap();
    p
}

#[test]
fn a_general_midi_soundfont_is_preferred() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    touch(a.path(), "readme.txt");
    touch(a.path(), "Piano.sf2");
    let gm = touch(b.path(), "default-GM.sf2");
    let found = find_system_soundfont(&[a.path().to_path_buf(), b.path().to_path_buf()]);
    assert_eq!(found, Some(gm));
}

#[test]
fn any_soundfont_otherwise_and_none_when_there_is_none() {
    let a = tempfile::tempdir().unwrap();
    touch(a.path(), "notes.txt");
    assert_eq!(find_system_soundfont(&[a.path().to_path_buf()]), None);
    let sf = touch(a.path(), "b.SF3");
    touch(a.path(), "c.sf2");
    // Sorted by name, the first one.
    assert_eq!(find_system_soundfont(&[a.path().to_path_buf()]), Some(sf));
    assert_eq!(find_system_soundfont(&[a.path().join("missing")]), None);
}

#[test]
fn only_a_first_start_is_prefilled() {
    let dir = tempfile::tempdir().unwrap();
    let sf = touch(dir.path(), "gm.sf2");
    let dirs = [dir.path().to_path_buf()];
    let fresh = || LoadedConfig {
        config: fk_model::config::Config::default(),
        source: LoadSource::Defaults,
        warnings: Vec::new(),
        quarantined: None,
    };
    let mut first = fresh();
    prefill_sources(&mut first, &dirs);
    assert_eq!(
        first.config.sound.sources,
        vec![sf.to_string_lossy().into_owned()]
    );
    // A saved configuration, even one with no source, is the user's.
    let mut saved = fresh();
    saved.source = LoadSource::Primary;
    prefill_sources(&mut saved, &dirs);
    assert!(saved.config.sound.sources.is_empty());
    // Defaults after a damaged file are not a first start either.
    let mut damaged = fresh();
    damaged.quarantined = Some(dir.path().join("config.json.corrupt-1"));
    prefill_sources(&mut damaged, &dirs);
    assert!(damaged.config.sound.sources.is_empty());
}
