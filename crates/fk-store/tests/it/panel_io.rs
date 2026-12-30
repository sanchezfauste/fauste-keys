#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use fk_model::panel::Panel;
use fk_store::{load_panel, save_panel};
use serde_json::{Value, json};

fn panel() -> Panel {
    let mut p = Panel {
        style: Some("/s/a.sty".into()),
        tempo: 9_000,
        transpose: -3,
        bank: "Gig.json".into(),
        group_volumes: [0.5, 1.0, 0.25],
        ..Panel::default()
    };
    p.parts[1].on = true;
    p.parts[1].volume = 44;
    p.parts[3].organ = Some(fk_model::organ::OrganSettings::default());
    p
}

/// Loads `value` as the file, with the warnings.
fn load(value: &Value) -> (Panel, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    std::fs::write(&path, value.to_string()).unwrap();
    let (p, w) = load_panel(&path, 0);
    (p.unwrap(), w)
}

#[test]
fn a_panel_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    save_panel(&path, &panel(), 2).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"schema_version\": 1"), "{text}");
    let (back, warnings) = load_panel(&path, 2);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back, Some(panel()));
}

#[test]
fn no_file_is_no_panel() {
    let dir = tempfile::tempdir().unwrap();
    let (p, warnings) = load_panel(&dir.path().join("panel.json"), 2);
    assert!(p.is_none() && warnings.is_empty());
}

#[test]
fn a_damaged_file_is_set_aside_and_its_backup_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    save_panel(&path, &panel(), 2).unwrap();
    save_panel(&path, &Panel::default(), 2).unwrap();
    std::fs::write(&path, "{").unwrap();
    let (p, warnings) = load_panel(&path, 2);
    assert_eq!(p, Some(panel()));
    assert!(!warnings.is_empty());
    assert!(!path.exists(), "set aside");
}

#[test]
fn a_bad_field_takes_its_default_and_the_others_stay() {
    let (p, warnings) = load(&json!({
        "style": "/s/a.sty",
        "tempo": "fast",
        "unknown": 1,
        "parts": [{ "volume": 30 }, { "volume": -1, "octave": 1 }, 7],
        "group_volumes": [0.5],
    }));
    assert_eq!(p.style.as_deref(), Some("/s/a.sty"));
    assert_eq!(p.tempo, Panel::default().tempo);
    assert_eq!((p.parts[0].volume, p.parts[0].on), (30, true));
    assert_eq!((p.parts[1].volume, p.parts[1].octave), (100, 1));
    assert_eq!(p.group_volumes, [0.5, 1.0, 1.0]);
    assert_eq!(warnings.len(), 4, "{warnings:?}");
}

#[test]
fn values_are_brought_into_range() {
    let (p, _) = load(&json!({
        "tempo": 4_000_000_000u32,
        "transpose": 100,
        "song_tempo_ratio": 1,
        "group_volumes": [9.0, -1.0, 0.5],
        "parts": [{ "volume": 200, "octave": -9 }],
    }));
    assert_eq!(p.tempo, fk_model::transport::TEMPO_MAX);
    assert_eq!((p.transpose, p.song_tempo_ratio), (12, 25));
    assert_eq!(p.group_volumes, [1.0, 0.0, 0.5]);
    assert_eq!((p.parts[0].volume, p.parts[0].octave), (127, -2));
}
