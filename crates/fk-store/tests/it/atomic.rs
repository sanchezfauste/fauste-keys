use fk_store::{backup_path, write_atomic};

#[test]
fn write_atomic_replaces_and_keeps_backups() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    for n in 1..=3 {
        write_atomic(&path, format!("write {n}").as_bytes(), 2).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "write 3");
    assert_eq!(
        std::fs::read_to_string(backup_path(&path, 1)).unwrap(),
        "write 2"
    );
    assert_eq!(
        std::fs::read_to_string(backup_path(&path, 2)).unwrap(),
        "write 1"
    );
    assert!(!backup_path(&path, 3).exists());
}

#[test]
fn zero_backups_keeps_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.json");
    write_atomic(&path, b"1", 0).unwrap();
    write_atomic(&path, b"2", 0).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"2");
    assert!(!backup_path(&path, 1).exists());
}
