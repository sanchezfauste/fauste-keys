use std::sync::atomic::AtomicBool;

use fk_library::Index;

use crate::support::{plain, put};

#[test]
fn a_damaged_database_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.sqlite");
    std::fs::write(&db, b"not a database at all, really not").unwrap();
    let index = Index::open(&db);
    assert_eq!(index.count(), 0);
    let root = dir.path().join("styles");
    put(&root, "a.sty", &plain());
    index.scan(
        &[root],
        fk_library::ScanLimits::same(1 << 20),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(index.count(), 1);
    drop(index);
    assert_eq!(
        Index::open(&db).count(),
        1,
        "the rebuilt file keeps its rows"
    );
}

#[test]
fn a_newer_schema_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.sqlite");
    let root = dir.path().join("styles");
    put(&root, "a.sty", &plain());
    let index = Index::open(&db);
    index.scan(
        &[root],
        fk_library::ScanLimits::same(1 << 20),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    drop(index);
    let c = rusqlite::Connection::open(&db).unwrap();
    c.pragma_update(None, "user_version", 9).unwrap();
    drop(c);
    assert_eq!(Index::open(&db).count(), 0);
}
