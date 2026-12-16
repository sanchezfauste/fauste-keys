use fk_model::mixer::{MixEntry, MixMemory};
use fk_store::{AppPaths, load_mixes, save_mixes};

fn entry(path: &str, volumes: Vec<Option<u8>>) -> MixEntry {
    MixEntry {
        path: path.into(),
        volumes,
    }
}

#[test]
fn mixes_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixes.json");
    let m = MixMemory::from_entries(
        vec![
            entry(
                "/s/b.sty",
                vec![None, Some(90), None, None, None, None, None, None],
            ),
            entry("/m/a.mid", vec![Some(0); 16]),
        ],
        10,
    );
    save_mixes(&path, &m, 3).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"schema_version\": 1"), "{text}");
    let (back, warnings) = load_mixes(&path, 3, 10);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back, m);
}

#[test]
fn a_missing_file_is_an_empty_memory() {
    let dir = tempfile::tempdir().unwrap();
    let (m, warnings) = load_mixes(&dir.path().join("mixes.json"), 3, 10);
    assert!(m.entries().is_empty() && warnings.is_empty());
}

#[test]
fn the_limit_applies_on_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixes.json");
    let m = MixMemory::from_entries(
        vec![entry("/a", vec![Some(1)]), entry("/b", vec![Some(2)])],
        10,
    );
    save_mixes(&path, &m, 0).unwrap();
    let (back, _) = load_mixes(&path, 0, 1);
    assert_eq!(back.entries().len(), 1);
    assert_eq!(back.entries()[0].path, "/b");
}

#[test]
fn bad_entries_are_dropped_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixes.json");
    let seventeen = vec![serde_json::Value::Null; 17];
    let text = serde_json::json!({
        "schema_version": 1,
        "files": [
            {"path": 7, "volumes": [1]},
            {"path": "/no-volumes", "volumes": 3},
            {"path": "/bad-volume", "volumes": ["x"]},
            {"path": "/empty", "volumes": []},
            {"path": "/too-many", "volumes": seventeen},
            {"path": "/loud", "volumes": [300, null]},
            {"path": "/good", "volumes": [null, 64]},
        ]
    });
    std::fs::write(&path, text.to_string()).unwrap();
    let (m, warnings) = load_mixes(&path, 0, 10);
    let paths: Vec<_> = m.entries().iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["/loud", "/good"]);
    assert_eq!(m.entries()[0].volumes, vec![Some(127), None]);
    assert_eq!(warnings.len(), 6, "{warnings:?}");
}

#[test]
fn a_damaged_file_falls_back_to_its_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixes.json");
    let one = MixMemory::from_entries(vec![entry("/one", vec![Some(1)])], 10);
    let two = MixMemory::from_entries(vec![entry("/two", vec![Some(2)])], 10);
    save_mixes(&path, &one, 3).unwrap();
    save_mixes(&path, &two, 3).unwrap();
    std::fs::write(&path, "{ not json").unwrap();
    let (m, warnings) = load_mixes(&path, 3, 10);
    assert_eq!(m, one);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(!path.exists(), "set aside");
}

#[test]
fn the_file_lives_in_the_data_dir() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_home(Some(dir.path().to_path_buf())).unwrap();
    assert_eq!(paths.mixes_file(), dir.path().join("mixes.json"));
}
