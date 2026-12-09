use fk_model::soundmap::{MapEntry, SCHEMA_VERSION, SoundMap, Target};
use fk_store::{AppPaths, LoadSource, backup_path, load_sound_map, save_sound_map};

fn entry(msb: u8, program: u8) -> MapEntry {
    MapEntry {
        msb,
        lsb: None,
        program: Some(program),
        target: Some(Target::Gm { program }),
        transpose: -12,
        volume_offset_db: -2.5,
        velocity_zones: Vec::new(),
        key_range: None,
    }
}

#[test]
fn sound_map_lives_in_the_data_dir() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_home(Some(dir.path().to_path_buf())).unwrap();
    assert_eq!(paths.sound_map_file(), paths.data.join("soundmap.json"));
}

#[test]
fn missing_file_gives_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = load_sound_map(&dir.path().join("soundmap.json"), 3);
    assert_eq!(loaded.map, SoundMap::default_map());
    assert!(loaded.warnings.is_empty() && loaded.quarantined.is_none());
}

#[test]
fn saved_map_loads_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("soundmap.json");
    let map = SoundMap {
        schema_version: SCHEMA_VERSION,
        entries: vec![entry(16, 5), entry(17, 6)],
    };
    save_sound_map(&path, &map, 3).unwrap();
    let loaded = load_sound_map(&path, 3);
    assert_eq!(loaded.map, map);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
}

#[test]
fn bad_entries_are_dropped_with_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("soundmap.json");
    std::fs::write(
        &path,
        r#"{"schema_version": 1, "entries": [
            {"msb": 16, "program": 5, "target": {"Gm": {"program": 5}}, "transpose": -12, "volume_offset_db": -2.5},
            {"msb": "sixteen"},
            {"msb": 9, "velocity_zones": [{"lo": 90, "hi": 10, "action": "Drop"}]},
            {"msb": 17, "program": 6, "target": {"Gm": {"program": 6}}, "transpose": -12, "volume_offset_db": -2.5, "future": true}
        ]}"#,
    )
    .unwrap();
    let loaded = load_sound_map(&path, 3);
    assert_eq!(loaded.map.entries, vec![entry(16, 5), entry(17, 6)]);
    assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
    assert!(loaded.quarantined.is_none());
}

#[test]
fn corrupt_sound_map_is_quarantined() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("soundmap.json");
    std::fs::write(&path, "not json {").unwrap();
    let loaded = load_sound_map(&path, 3);
    assert_eq!(loaded.map, SoundMap::default_map());
    assert_eq!(loaded.warnings.len(), 1);
    let aside = loaded.quarantined.unwrap();
    assert!(!path.exists());
    assert_eq!(std::fs::read_to_string(&aside).unwrap(), "not json {");
    assert!(
        aside
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("soundmap.json.corrupt-")
    );
}

#[test]
fn newer_schema_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("soundmap.json");
    let text = r#"{"schema_version": 2, "entries": [{"msb": 16, "program": 5, "target": {"Gm": {"program": 5}}, "transpose": -12, "volume_offset_db": -2.5}, {"msb": 1, "target": {"Plugin": {"id": "x"}}}]}"#;
    std::fs::write(&path, text).unwrap();
    let loaded = load_sound_map(&path, 3);
    assert_eq!(
        loaded.map.entries,
        vec![entry(16, 5)],
        "what it understands"
    );
    assert!(
        loaded.warnings.iter().any(|w| w.contains("newer version")),
        "{:?}",
        loaded.warnings
    );
    assert!(save_sound_map(&path, &loaded.map, 3).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn a_damaged_sound_map_falls_back_to_its_newest_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("soundmap.json");
    let map = SoundMap {
        schema_version: SCHEMA_VERSION,
        entries: vec![entry(16, 5)],
    };
    std::fs::write(backup_path(&path, 1), serde_json::to_vec(&map).unwrap()).unwrap();
    std::fs::write(&path, "{").unwrap();
    let loaded = load_sound_map(&path, 3);
    assert_eq!(loaded.map, map);
    assert_eq!(loaded.source, LoadSource::Backup(1));
    assert!(loaded.quarantined.is_some_and(|q| q.exists()));
}
