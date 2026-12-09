use std::io::Write;

use fk_app::logging::RotatingFile;

#[test]
fn logs_rotate_at_the_size_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fauste-keys.log");
    let mut f = RotatingFile::open(&path, 1000, 3).unwrap();
    let line = [b'x'; 99];
    for _ in 0..100 {
        f.write_all(&line).unwrap();
        f.write_all(b"\n").unwrap();
    }
    f.flush().unwrap();
    drop(f);
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec!["fauste-keys.log", "fauste-keys.log.1", "fauste-keys.log.2"]
    );
    for n in &names {
        let len = std::fs::metadata(dir.path().join(n)).unwrap().len();
        assert!(len <= 1000, "{n}: {len}");
    }
}

#[test]
fn a_restart_appends_to_the_current_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fauste-keys.log");
    for _ in 0..2 {
        let mut f = RotatingFile::open(&path, 1000, 3).unwrap();
        f.write_all(b"started\n").unwrap();
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, "started\nstarted\n");
}
