use std::path::PathBuf;
use std::time::{Duration, Instant};

use fk_library::{LibraryRequest, LibraryView, Query, spawn_library};

use crate::support::{plain, put};

/// Polls `view` until `done` holds, at most 10 s; every view seen goes to
/// `seen`.
fn wait(
    view: &arc_swap::ArcSwap<LibraryView>,
    seen: &mut Vec<std::sync::Arc<LibraryView>>,
    done: impl Fn(&LibraryView) -> bool,
) -> bool {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        let v = view.load_full();
        let ok = done(&v);
        seen.push(v);
        if ok {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn query(text: &str) -> Query {
    Query {
        text: text.to_owned(),
        folder: None,
        favourites: None,
        kind: None,
        limit: 100,
    }
}

#[test]
fn rescan_publishes_progress_and_count() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("styles");
    for n in ["a", "b", "c"] {
        put(&root, &format!("{n}.sty"), &plain());
    }
    let (h, join) = spawn_library(dir.path().join("library.sqlite")).unwrap();
    h.requests
        .send(LibraryRequest::Rescan {
            roots: vec![root],
            limits: fk_library::ScanLimits::same(1 << 20),
        })
        .unwrap();
    let mut seen = Vec::new();
    assert!(wait(&h.view, &mut seen, |v| v.count == 3
        && v.scanning.is_none()
        && v.last_scan.is_some()));
    assert_eq!(h.view.load().folders, [""]);
    h.requests.send(LibraryRequest::Shutdown).unwrap();
    join.join().unwrap();
}

#[test]
fn only_the_newest_search_is_answered() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("styles");
    put(&root, "Swing.sty", &plain());
    let (h, join) = spawn_library(dir.path().join("library.sqlite")).unwrap();
    h.requests
        .send(LibraryRequest::Rescan {
            roots: vec![root],
            limits: fk_library::ScanLimits::same(1 << 20),
        })
        .unwrap();
    for seq in 1..=3 {
        h.requests
            .send(LibraryRequest::Search {
                seq,
                query: query("swing"),
            })
            .unwrap();
    }
    let mut seen = Vec::new();
    assert!(wait(&h.view, &mut seen, |v| v.results_seq == 3));
    let seqs: Vec<u64> = seen.iter().map(|v| v.results_seq).collect();
    assert!(seqs.windows(2).all(|w| w[0] <= w[1]), "{seqs:?}");
    h.requests.send(LibraryRequest::Shutdown).unwrap();
    join.join().unwrap();
}

#[test]
fn a_rescan_cancels_the_running_one() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big");
    for i in 0..2000 {
        put(&big, &format!("s{i}.sty"), &plain());
    }
    let small: PathBuf = dir.path().join("small");
    for n in ["x", "y", "z"] {
        put(&small, &format!("{n}.sty"), &plain());
    }
    let (h, join) = spawn_library(dir.path().join("library.sqlite")).unwrap();
    let rescan = |root: PathBuf| LibraryRequest::Rescan {
        roots: vec![root],
        limits: fk_library::ScanLimits::same(1 << 20),
    };
    h.requests.send(rescan(big)).unwrap();
    let mut seen = Vec::new();
    // The second request arrives while the first scan runs.
    assert!(wait(&h.view, &mut seen, |v| v
        .scanning
        .is_some_and(|p| p.done > 0)));
    h.requests.send(rescan(small)).unwrap();
    assert!(wait(&h.view, &mut seen, |v| v.scanning.is_none()
        && v.last_scan.is_some_and(|r| !r.cancelled)
        && v.count == 3));
    let last = h.view.load().last_scan.unwrap();
    assert!(
        last.added == 3 && last.removed > 0 && last.removed < 2000,
        "{last:?}"
    );
    h.requests.send(LibraryRequest::Shutdown).unwrap();
    join.join().unwrap();
}

#[test]
fn shutdown_ends_the_thread() {
    let dir = tempfile::tempdir().unwrap();
    let (h, join) = spawn_library(dir.path().join("library.sqlite")).unwrap();
    h.requests.send(LibraryRequest::Shutdown).unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    while !join.is_finished() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(join.is_finished());
    join.join().unwrap();
}
