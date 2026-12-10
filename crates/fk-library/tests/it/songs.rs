use std::sync::atomic::AtomicBool;

use fk_library::{FileKind, Index, Query, ScanLimits};
use fk_midi::testing::{SmfWriter, meta};

use crate::support::{plain, put};

/// A two-bar song with a title header and lyrics.
fn song_file() -> Vec<u8> {
    SmfWriter::new(0, 480)
        .track(&[
            (0, meta(0x01, b"@TMoonlight Waltz")),
            (0, vec![0x90, 60, 100]),
            (0, meta(0x05, b"Sing")),
            (3840, vec![0x80, 60, 0]),
        ])
        .build()
}

fn query(text: &str, kind: Option<FileKind>) -> Query {
    Query {
        text: text.to_owned(),
        kind,
        limit: 100,
        ..Query::default()
    }
}

#[allow(clippy::unwrap_used)]
fn indexed() -> (tempfile::TempDir, Index) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    put(&root, "Pop.sty", &plain());
    put(&root, "Ballad.mid", &song_file());
    put(&root, "Broken.KAR", b"MThd not really");
    let index = Index::open_in_memory();
    index.scan(
        &[root],
        ScanLimits::same(1 << 20),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    (dir, index)
}

#[test]
fn songs_and_styles_index_with_their_kind() {
    let (_dir, index) = indexed();
    assert_eq!(index.count(), 3);
    let all = index.search(&query("", None));
    let kind = |name: &str| all.iter().find(|h| h.name == name).map(|h| h.kind);
    assert_eq!(kind("Pop"), Some(FileKind::Style));
    assert_eq!(kind("Ballad"), Some(FileKind::Song));
    assert_eq!(kind("Broken"), Some(FileKind::Song));
    let ballad = all.iter().find(|h| h.name == "Ballad").unwrap();
    assert!(ballad.ok);
    assert_eq!(ballad.title.as_deref(), Some("Moonlight Waltz"));
    assert_eq!(ballad.bars, Some(2));
    assert!(ballad.lyrics);
    assert_eq!(ballad.tempo_bpm, Some(120.0));
    let broken = all.iter().find(|h| h.name == "Broken").unwrap();
    assert!(!broken.ok);
}

#[test]
fn kind_filter_and_title_search() {
    let (_dir, index) = indexed();
    let songs: Vec<String> = index
        .search(&query("", Some(FileKind::Song)))
        .into_iter()
        .map(|h| h.name)
        .collect();
    assert_eq!(songs, vec!["Ballad", "Broken"]);
    let styles = index.search(&query("", Some(FileKind::Style)));
    assert_eq!(styles.len(), 1);
    let by_title: Vec<String> = index
        .search(&query("moonlight", None))
        .into_iter()
        .map(|h| h.name)
        .collect();
    assert_eq!(by_title, vec!["Ballad"]);
}

#[test]
fn a_version_1_index_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.sqlite");
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(
        "CREATE TABLE styles (id INTEGER PRIMARY KEY, path TEXT); PRAGMA user_version = 1;",
    )
    .unwrap();
    drop(c);
    let index = Index::open(&db);
    assert_eq!(index.count(), 0);
    let root = dir.path().join("lib");
    put(&root, "Ballad.mid", &song_file());
    index.scan(
        &[root],
        ScanLimits::same(1 << 20),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(index.count(), 1);
}
