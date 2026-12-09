use fk_store::{load_favourites, save_favourites};

#[test]
fn round_trip_and_damaged_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("favourites.json");
    let (list, warnings) = load_favourites(&path, 3);
    assert!(list.is_empty() && warnings.is_empty());
    let saved = vec!["/s/a.sty".to_owned(), "/s/Café.sty".to_owned()];
    save_favourites(&path, &saved, 3).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"schema_version\": 1"), "{text}");
    assert_eq!(load_favourites(&path, 3).0, saved);

    let damaged = dir.path().join("damaged.json");
    std::fs::write(&damaged, "[1, 2]").unwrap();
    let (list, warnings) = load_favourites(&damaged, 0);
    assert!(list.is_empty());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(!damaged.exists(), "set aside");
}

#[test]
fn a_missing_file_uses_the_newest_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("favourites.json");
    save_favourites(&path, &["/one".to_owned()], 3).unwrap();
    save_favourites(&path, &["/two".to_owned()], 3).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(load_favourites(&path, 3).0, ["/one"]);
}

#[test]
fn bad_entries_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("favourites.json");
    std::fs::write(
        &path,
        r#"{"schema_version": 1, "paths": ["/a", 7, "/b", "/a"]}"#,
    )
    .unwrap();
    let (list, warnings) = load_favourites(&path, 0);
    assert_eq!(list, ["/a", "/b"]);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}
