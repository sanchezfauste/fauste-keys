use std::sync::atomic::AtomicBool;

use fk_library::{Index, Query, ScanProgress};

use crate::support::{plain, put};

fn scan(index: &mut Index, roots: &[std::path::PathBuf]) -> fk_library::ScanReport {
    index.scan(roots, 1 << 20, &AtomicBool::new(false), &mut |_| {})
}

fn all(index: &Index) -> Vec<fk_library::StyleHit> {
    index.search(&Query {
        text: String::new(),
        folder: None,
        favourites: None,
        limit: 1000,
    })
}

#[test]
fn scans_style_extensions_case_insensitively() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    put(&root, "a.STY", &plain());
    put(&root, "sub/b.prs", &plain());
    put(&root, "c.txt", b"notes");
    put(&root, "d.zip", b"PK");
    let mut index = Index::open_in_memory();
    let r = scan(&mut index, &[root]);
    assert_eq!((r.added, index.count()), (2, 2));
}

#[test]
fn rescans_only_changed_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let a = put(&root, "a.sty", &plain());
    put(&root, "b.sty", &plain());
    let mut index = Index::open_in_memory();
    scan(&mut index, std::slice::from_ref(&root));
    let r = scan(&mut index, std::slice::from_ref(&root));
    assert_eq!((r.added, r.updated, r.removed), (0, 0, 0));
    std::fs::write(&a, crate::support::style_file(400_000, &[])).unwrap();
    let r = scan(&mut index, &[root]);
    assert_eq!(r.updated, 1);
    let hit = all(&index).into_iter().find(|h| h.name == "a").unwrap();
    assert_eq!(hit.tempo_bpm, Some(150.0));
}

#[test]
fn removed_files_leave_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let a = put(&root, "a.sty", &plain());
    put(&root, "b.sty", &plain());
    let mut index = Index::open_in_memory();
    scan(&mut index, std::slice::from_ref(&root));
    std::fs::remove_file(a).unwrap();
    let r = scan(&mut index, &[root]);
    assert_eq!((r.removed, index.count()), (1, 1));
}

#[test]
fn a_root_no_longer_listed_leaves_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("one"), dir.path().join("two"));
    put(&one, "a.sty", &plain());
    put(&two, "b.sty", &plain());
    let mut index = Index::open_in_memory();
    scan(&mut index, &[one.clone(), two]);
    assert_eq!(index.count(), 2);
    scan(&mut index, &[one]);
    assert_eq!(index.count(), 1);
}

#[test]
fn a_bad_file_is_indexed_as_failed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    put(&root, "bad.sty", b"garbage bytes, not a style");
    let mut index = Index::open_in_memory();
    let r = scan(&mut index, &[root]);
    assert_eq!(r.failed, 1);
    let hit = &all(&index)[0];
    assert!(!hit.ok);
    assert!(hit.error.is_some());
}

#[test]
fn a_vanished_folder_keeps_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("disk");
    put(&root, "a.sty", &plain());
    let mut index = Index::open_in_memory();
    scan(&mut index, std::slice::from_ref(&root));
    std::fs::remove_dir_all(&root).unwrap();
    scan(&mut index, &[root, dir.path().join("missing")]);
    assert_eq!(index.count(), 1, "an unreadable root keeps its rows");
}

#[test]
fn cancel_stops_early() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    put(&root, "a.sty", &plain());
    let mut index = Index::open_in_memory();
    scan(&mut index, std::slice::from_ref(&root));
    put(&root, "b.sty", &plain());
    let r = index.scan(&[root], 1 << 20, &AtomicBool::new(true), &mut |_| {});
    assert!(r.cancelled);
    assert_eq!((r.removed, index.count()), (0, 1));
}

#[test]
fn progress_reaches_the_total() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for i in 0..5 {
        put(&root, &format!("s{i}.sty"), &plain());
    }
    let mut seen: Vec<ScanProgress> = Vec::new();
    let mut index = Index::open_in_memory();
    index.scan(&[root], 1 << 20, &AtomicBool::new(false), &mut |p| {
        seen.push(p)
    });
    let last = seen.last().unwrap();
    assert_eq!((last.done, last.total), (5, 5));
}
