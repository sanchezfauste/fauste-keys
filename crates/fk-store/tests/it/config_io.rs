use fk_model::config::Config;
use fk_store::{AppPaths, LoadSource, backup_path, load_config, save_config};

#[test]
fn missing_file_gives_defaults_silently() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = load_config(&dir.path().join("config.json"), 3);
    assert_eq!(loaded.config, Config::default());
    assert_eq!(loaded.source, LoadSource::Defaults);
    assert!(loaded.warnings.is_empty());
}

#[test]
fn save_then_load_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let mut c = Config::default();
    c.arranger.split_point = 60;
    save_config(&path, &c, 3).unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.config, c);
    assert_eq!(loaded.source, LoadSource::Primary);
}

#[test]
fn stale_tmp_never_replaces_good_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let mut c = Config::default();
    c.audio.buffer_frames = 256;
    save_config(&path, &c, 3).unwrap();
    std::fs::write(dir.path().join("config.json.tmp"), b"{garbage").unwrap();
    assert_eq!(load_config(&path, 3).config.audio.buffer_frames, 256);
}

#[test]
fn corrupt_file_falls_back_to_backup_and_is_quarantined() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let mut c = Config::default();
    c.arranger.split_point = 50;
    save_config(&path, &c, 3).unwrap();
    c.arranger.split_point = 51;
    save_config(&path, &c, 3).unwrap();
    std::fs::write(&path, b"{not json").unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.source, LoadSource::Backup(1));
    assert_eq!(loaded.config.arranger.split_point, 50);
    assert!(!loaded.warnings.is_empty());
    let quarantined = std::fs::read_dir(dir.path()).unwrap().flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .starts_with("config.json.corrupt-")
    });
    assert!(quarantined);
    assert!(backup_path(&path, 1).exists());
}

#[test]
fn newer_schema_is_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let text = r#"{"schema_version": 99, "arranger": {"split_point": 40}}"#;
    std::fs::write(&path, text).unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.source, LoadSource::Defaults);
    assert_eq!(loaded.config, Config::default());
    assert!(loaded.warnings.iter().any(|w| w.contains("newer version")));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn one_bad_field_keeps_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(
        &path,
        r#"{"audio":{"buffer_frames":"big","sample_rate":44100}}"#,
    )
    .unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.source, LoadSource::Primary);
    assert_eq!(loaded.config.audio.buffer_frames, 128);
    assert_eq!(loaded.config.audio.sample_rate, 44100);
    assert_eq!(loaded.warnings.len(), 1);
    assert!(
        loaded.warnings[0].contains("audio/buffer_frames"),
        "{:?}",
        loaded.warnings
    );
}

#[test]
fn unknown_fields_are_ignored_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, r#"{"future":{"x":1},"ui":{"scale":2.0}}"#).unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.config.ui.scale, 2.0);
    assert!(loaded.warnings.iter().any(|w| w.contains("future")));
}

#[test]
fn validate_warnings_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, r#"{"audio":{"buffer_frames":8}}"#).unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.config.audio.buffer_frames, 16);
    assert!(
        loaded
            .warnings
            .iter()
            .any(|w| w.contains("audio.buffer_frames"))
    );
}

#[test]
fn fauste_keys_home_overrides_data_dir() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::from_home(Some(dir.path().to_path_buf())).unwrap();
    assert_eq!(paths.data, dir.path());
    assert_eq!(paths.config_file(), dir.path().join("config.json"));
    assert_eq!(paths.logs, dir.path().join("logs"));
}

#[test]
fn negative_and_fractional_numbers_fit_their_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(
        &path,
        r#"{"midi":{"input_transpose":-5},"arranger":{"split_point":60.4,"tap_taps":300}}"#,
    )
    .unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.config.midi.input_transpose, -5);
    assert_eq!(loaded.config.arranger.split_point, 60);
    assert_eq!(loaded.config.arranger.tap_taps, 8);
}

#[test]
fn a_config_that_is_not_an_object_is_quarantined() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let mut good = Config::default();
    good.ui.scale = 1.5;
    std::fs::write(backup_path(&path, 1), serde_json::to_vec(&good).unwrap()).unwrap();
    std::fs::write(&path, "[1,2]").unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.source, LoadSource::Backup(1));
    assert!((loaded.config.ui.scale - 1.5).abs() < 1e-6);
    assert!(loaded.quarantined.is_some());
}

#[test]
fn library_section_loads_leniently() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(
        &path,
        r#"{"schema_version": 1, "library": {"max_results": "x", "folders": ["/a"]}}"#,
    )
    .unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.config.library.folders, vec!["/a".to_owned()]);
    assert_eq!(loaded.config.library.max_results, 500);
    assert_eq!(loaded.warnings.len(), 1, "{:?}", loaded.warnings);
}

#[test]
fn old_configs_get_the_new_default_shortcuts() {
    use fk_model::control::ControlAction as A;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(
        &path,
        r#"{"schema_version": 1, "controls": {"shortcuts": [
            {"key": "Space", "action": "StartStop"},
            {"key": "1", "action": "Panic"}
        ]}}"#,
    )
    .unwrap();
    let loaded = fk_store::load_config(&path, 0);
    let s = &loaded.config.controls.shortcuts;
    let key = |a: A| s.iter().find(|x| x.action == a).map(|x| x.key.as_str());
    assert_eq!(key(A::StageMode), Some("F11"));
    assert_eq!(key(A::SetlistNext), Some("Period"));
    assert_eq!(key(A::OpenLibrary), Some("L"));
    // A key the user already uses is left alone.
    assert_eq!(key(A::Panic), Some("1"));
    assert_eq!(key(A::Registration(0)), None);
    // Old actions the user unbound stay unbound.
    assert_eq!(key(A::Fill), None);
    assert_eq!(loaded.config.schema_version, 4);
    // A current file is not changed.
    let mut c = loaded.config.clone();
    c.controls.shortcuts.retain(|x| x.action != A::StageMode);
    fk_store::save_config(&path, &c, 0).unwrap();
    let again = fk_store::load_config(&path, 0).config;
    assert!(
        !again
            .controls
            .shortcuts
            .iter()
            .any(|x| x.action == A::StageMode)
    );
}

#[test]
fn old_style_folders_load_as_folders() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(
        &path,
        r#"{"schema_version": 2, "library": {"style_folders": ["/a"]}}"#,
    )
    .unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.config.library.folders, vec!["/a".to_owned()]);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    save_config(&path, &loaded.config, 3).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"folders\"") && !text.contains("style_folders"));
    assert!(text.contains("\"schema_version\": 4"));
}

#[test]
fn schema_2_gains_the_song_keys() {
    use fk_model::control::ControlAction as A;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(
        &path,
        r#"{"schema_version": 2, "controls": {"shortcuts": [
            {"key": "M", "action": "Panic"}
        ]}}"#,
    )
    .unwrap();
    let s = load_config(&path, 0).config.controls.shortcuts;
    let key = |a: A| s.iter().find(|x| x.action == a).map(|x| x.key.as_str());
    assert_eq!(key(A::SongStop), Some("Home"));
    assert_eq!(key(A::SongBarBack), Some("J"));
    assert_eq!(key(A::SongBarForward), Some("K"));
    assert_eq!(key(A::OpenSongs), None, "M is taken");
    assert_eq!(key(A::Panic), Some("M"));
    assert_eq!(key(A::Fill), None, "older keys are not added again");
}

#[test]
fn schema_3_gains_the_rotary_key() {
    use fk_model::control::ControlAction as A;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, r#"{"schema_version": 3}"#).unwrap();
    let s = load_config(&path, 0).config.controls.shortcuts;
    assert!(s.iter().any(|x| x.action == A::RotarySpeed && x.key == "R"));
}

#[test]
fn old_full_keyboard_window_loads_as_chord_window() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(
        &path,
        r#"{"schema_version": 4, "arranger": {"full_keyboard_window_ms": 120}}"#,
    )
    .unwrap();
    let loaded = load_config(&path, 3);
    assert_eq!(loaded.config.arranger.chord_window_ms, 120);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
}
