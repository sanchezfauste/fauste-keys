use std::sync::atomic::AtomicBool;

use fk_library::{Index, Query, ScanProgress};

use crate::support::{plain, put};

fn scan(index: &Index, roots: &[std::path::PathBuf]) -> fk_library::ScanReport {
    index.scan(
        roots,
        fk_library::ScanLimits::same(1 << 20),
        &AtomicBool::new(false),
        &mut |_| {},
    )
}

fn all(index: &Index) -> Vec<fk_library::StyleHit> {
    index.search(&Query {
        text: String::new(),
        folder: None,
        favourites: None,
        kind: None,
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
    let index = Index::open_in_memory();
    let r = scan(&index, &[root]);
    assert_eq!((r.added, index.count()), (2, 2));
}

#[test]
fn rescans_only_changed_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let a = put(&root, "a.sty", &plain());
    put(&root, "b.sty", &plain());
    let index = Index::open_in_memory();
    scan(&index, std::slice::from_ref(&root));
    let r = scan(&index, std::slice::from_ref(&root));
    assert_eq!((r.added, r.updated, r.removed), (0, 0, 0));
    std::fs::write(&a, crate::support::style_file(400_000, &[])).unwrap();
    // Same size: the scan sees the change by its time. Set it later
    // explicitly, as some file systems keep a coarse clock and a rewrite
    // within the same tick keeps the old time.
    let later =
        std::fs::metadata(&a).unwrap().modified().unwrap() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&a)
        .unwrap()
        .set_modified(later)
        .unwrap();
    let r = scan(&index, &[root]);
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
    let index = Index::open_in_memory();
    scan(&index, std::slice::from_ref(&root));
    std::fs::remove_file(a).unwrap();
    let r = scan(&index, &[root]);
    assert_eq!((r.removed, index.count()), (1, 1));
}

#[test]
fn a_root_no_longer_listed_leaves_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("one"), dir.path().join("two"));
    put(&one, "a.sty", &plain());
    put(&two, "b.sty", &plain());
    let index = Index::open_in_memory();
    scan(&index, &[one.clone(), two]);
    assert_eq!(index.count(), 2);
    scan(&index, &[one]);
    assert_eq!(index.count(), 1);
}

#[test]
fn a_bad_file_is_indexed_as_failed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    put(&root, "bad.sty", b"garbage bytes, not a style");
    let index = Index::open_in_memory();
    let r = scan(&index, &[root]);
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
    let index = Index::open_in_memory();
    scan(&index, std::slice::from_ref(&root));
    std::fs::remove_dir_all(&root).unwrap();
    scan(&index, &[root, dir.path().join("missing")]);
    assert_eq!(index.count(), 1, "an unreadable root keeps its rows");
}

#[test]
fn cancel_stops_early() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    put(&root, "a.sty", &plain());
    let index = Index::open_in_memory();
    scan(&index, std::slice::from_ref(&root));
    put(&root, "b.sty", &plain());
    let r = index.scan(
        &[root],
        fk_library::ScanLimits::same(1 << 20),
        &AtomicBool::new(true),
        &mut |_| {},
    );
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
    let index = Index::open_in_memory();
    index.scan(
        &[root],
        fk_library::ScanLimits::same(1 << 20),
        &AtomicBool::new(false),
        &mut |p| seen.push(p),
    );
    let last = seen.last().unwrap();
    assert_eq!((last.done, last.total), (5, 5));
}

#[cfg(unix)]
fn chmod(p: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    // A failure shows up as the test's assertion failing.
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode));
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_is_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let a = put(&root, "a.sty", &plain());
    chmod(&a, 0o000);
    let index = Index::open_in_memory();
    scan(&index, std::slice::from_ref(&root));
    // Readable again (a disk plugged back in): same size and time.
    chmod(&a, 0o644);
    scan(&index, &[root]);
    let hits = all(&index);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].ok, "{:?}", hits[0].error);
}

#[cfg(unix)]
#[test]
fn an_unreadable_subfolder_keeps_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    put(&root, "Jazz/a.sty", &plain());
    put(&root, "b.sty", &plain());
    let index = Index::open_in_memory();
    scan(&index, std::slice::from_ref(&root));
    chmod(&root.join("Jazz"), 0o000);
    let r = scan(&index, std::slice::from_ref(&root));
    chmod(&root.join("Jazz"), 0o755);
    assert_eq!((r.removed, index.count()), (0, 2));
}

#[test]
fn progress_and_cancel_reach_the_walk() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for i in 0..250 {
        put(&root, &format!("s{i}.sty"), &plain());
    }
    let index = Index::open_in_memory();
    let cancel = AtomicBool::new(false);
    let mut walking = 0;
    let r = index.scan(
        &[root],
        fk_library::ScanLimits::same(1 << 20),
        &cancel,
        &mut |p| {
            if p.done == 0 && p.total > 0 {
                walking += 1;
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
    );
    assert!(walking > 0, "no progress while walking");
    assert!(r.cancelled);
    assert_eq!(index.count(), 0);
}
