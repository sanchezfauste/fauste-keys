use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use fk_library::{Index, Query};

use crate::support::{plain, put, style_file};

/// An index of `files` (relative path, bytes) under one root.
fn index_of(files: &[(&str, Vec<u8>)]) -> Option<(tempfile::TempDir, Index)> {
    let dir = tempfile::tempdir().ok()?;
    let root = dir.path().to_path_buf();
    for (rel, bytes) in files {
        put(&root, rel, bytes);
    }
    let index = Index::open_in_memory();
    index.scan(
        &[root],
        fk_library::ScanLimits::same(1 << 20),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    Some((dir, index))
}

fn q(text: &str) -> Query {
    Query {
        text: text.to_owned(),
        folder: None,
        favourites: None,
        kind: None,
        limit: 100,
    }
}

fn names(index: &Index, query: &Query) -> Vec<String> {
    index.search(query).into_iter().map(|h| h.name).collect()
}

#[test]
fn every_word_must_match_name_or_folder() {
    let (_d, index) = index_of(&[
        ("Jazz/Swing Fast.sty", plain()),
        ("Jazz/Ballad.sty", plain()),
        ("Pop/Swing Pop.sty", plain()),
    ])
    .unwrap();
    assert_eq!(names(&index, &q("jazz swing")), ["Swing Fast"]);
    assert_eq!(names(&index, &q("swing")), ["Swing Fast", "Swing Pop"]);
}

#[test]
fn song_titles_find_their_style() {
    let (_d, index) = index_of(&[
        (
            "x.sty",
            style_file(500_000, &[("Blue Night", "Jazz"), ("Other", "Pop")]),
        ),
        ("y.sty", plain()),
    ])
    .unwrap();
    let hits = index.search(&q("blue night"));
    assert_eq!(hits.len(), 1);
    let song = hits[0].song.as_ref().unwrap();
    assert_eq!(
        (song.title.as_str(), song.genre.as_str()),
        ("Blue Night", "Jazz")
    );
    assert_eq!(song.tempo_bpm.map(f32::round), Some(90.0));
    assert!(index.search(&q("x")).iter().all(|h| h.song.is_none()));
}

#[test]
fn order_prefix_then_contains_then_song() {
    let (_d, index) = index_of(&[
        ("Big Rock.sty", plain()),
        ("Rock Ballad.sty", plain()),
        ("Swing.sty", style_file(500_000, &[("Rock Around", "Pop")])),
        ("Rockabilly.sty", plain()),
    ])
    .unwrap();
    assert_eq!(
        names(&index, &q("rock")),
        ["Rock Ballad", "Rockabilly", "Big Rock", "Swing"]
    );
}

#[test]
fn accents_and_case_are_ignored() {
    let (_d, index) = index_of(&[("Café Bossa.sty", plain())]).unwrap();
    assert_eq!(names(&index, &q("CAFE")), ["Café Bossa"]);
}

#[test]
fn wildcards_match_literally() {
    let (_d, index) = index_of(&[
        ("100% Rock.sty", plain()),
        ("1000 Rock.sty", plain()),
        ("O'Clock.sty", plain()),
    ])
    .unwrap();
    assert_eq!(names(&index, &q("100%")), ["100% Rock", "1000 Rock"]);
    assert_eq!(names(&index, &q("o'clock")), ["O'Clock"]);
    assert!(names(&index, &q("_")).len() == 3);
    assert!(names(&index, &q("\"; DROP TABLE styles; --")).is_empty());
    assert_eq!(index.count(), 3);
}

#[test]
fn folder_and_favourites_filter() {
    let (d, index) = index_of(&[
        ("Jazz/A.sty", plain()),
        ("Jazz/Deep/B.sty", plain()),
        ("Pop/C.sty", plain()),
        ("D.sty", plain()),
    ])
    .unwrap();
    assert_eq!(index.folders(), ["", "Jazz", "Pop"]);
    let mut query = q("");
    query.folder = Some("Jazz".to_owned());
    assert_eq!(names(&index, &query), ["A", "B"]);
    let fav: PathBuf = d.path().join("Pop/C.sty");
    let mut query = q("");
    query.favourites = Some(vec![fav.to_string_lossy().into_owned()]);
    assert_eq!(names(&index, &query), ["C"]);
}

#[test]
fn limit_is_respected() {
    let files: Vec<(String, Vec<u8>)> =
        (0..30).map(|i| (format!("s{i:02}.sty"), plain())).collect();
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    let (_d, index) = index_of(&files).unwrap();
    let mut query = q("");
    query.limit = 10;
    assert_eq!(index.search(&query).len(), 10);
}

#[test]
fn empty_query_lists_by_name() {
    let (_d, index) =
        index_of(&[("b.sty", plain()), ("A.sty", plain()), ("c.sty", plain())]).unwrap();
    assert_eq!(names(&index, &q("  ")), ["A", "b", "c"]);
}

#[test]
fn name_matches_come_before_folder_matches() {
    let (_d, index) = index_of(&[
        ("Swing/Alpha.sty", plain()),
        ("Pop/Big Swing.sty", plain()),
        ("Pop/Swing Two.sty", plain()),
    ])
    .unwrap();
    assert_eq!(
        names(&index, &q("swing")),
        ["Swing Two", "Big Swing", "Alpha"]
    );
}

#[test]
fn missing_favourites_are_listed_as_failed() {
    let (d, index) = index_of(&[("A.sty", plain())]).unwrap();
    let here = d.path().join("A.sty").to_string_lossy().into_owned();
    let mut query = q("");
    query.favourites = Some(vec![here, "/gone/Lost Ballad.sty".to_owned()]);
    let hits = index.search(&query);
    let got: Vec<(&str, bool)> = hits.iter().map(|h| (h.name.as_str(), h.ok)).collect();
    assert_eq!(got, [("A", true), ("Lost Ballad", false)]);
    query.text = "ballad".to_owned();
    assert_eq!(index.search(&query).len(), 1);
    query.text = "zzz".to_owned();
    assert!(index.search(&query).is_empty());
}
