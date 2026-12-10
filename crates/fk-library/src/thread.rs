//! The library thread: owns the index, scans when asked, and answers
//! searches, publishing what it knows in one `LibraryView` the UI reads
//! without waiting.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use arc_swap::ArcSwap;
use crossbeam_channel::{Receiver, Sender};

use crate::index::Index;
use crate::scan::{ScanLimits, ScanProgress, ScanReport};
use crate::search::{Query, StyleHit};

/// What the library thread is asked to do.
#[derive(Clone, Debug)]
pub enum LibraryRequest {
    /// Scan these folders again (a newer request cancels a running scan).
    Rescan {
        roots: Vec<PathBuf>,
        limits: ScanLimits,
    },
    /// Answer `query`; only the newest search is answered.
    Search {
        seq: u64,
        query: Query,
    },
    Shutdown,
}

/// What the library knows, as last published.
#[derive(Clone, Debug, Default)]
pub struct LibraryView {
    /// Set while a scan runs.
    pub scanning: Option<ScanProgress>,
    pub count: usize,
    pub failed: usize,
    pub folders: Vec<String>,
    pub results: Arc<[StyleHit]>,
    /// The `seq` of the search `results` answer (0 = none yet).
    pub results_seq: u64,
    pub last_scan: Option<ScanReport>,
}

/// The way to the library thread.
#[derive(Clone)]
pub struct LibraryHandle {
    pub requests: Sender<LibraryRequest>,
    pub view: Arc<ArcSwap<LibraryView>>,
}

/// Starts the library thread on the index in `db`.
pub fn spawn_library(db: PathBuf) -> io::Result<(LibraryHandle, JoinHandle<()>)> {
    let (tx, rx) = crossbeam_channel::unbounded();
    let view = Arc::new(ArcSwap::from_pointee(LibraryView::default()));
    let shared = Arc::clone(&view);
    let join = std::thread::Builder::new()
        .name("fk-library".to_owned())
        .spawn(move || run(&db, &rx, &shared))?;
    Ok((LibraryHandle { requests: tx, view }, join))
}

/// The requests waiting, merged: the last of each kind, `Shutdown` wins.
#[derive(Default)]
struct Pending {
    rescan: Option<(Vec<PathBuf>, ScanLimits)>,
    search: Option<(u64, Query)>,
    shutdown: bool,
}

impl Pending {
    fn take(&mut self, r: LibraryRequest) {
        match r {
            LibraryRequest::Rescan { roots, limits } => self.rescan = Some((roots, limits)),
            LibraryRequest::Search { seq, query } => self.search = Some((seq, query)),
            LibraryRequest::Shutdown => self.shutdown = true,
        }
    }

    fn drain(&mut self, rx: &Receiver<LibraryRequest>) {
        while let Ok(r) = rx.try_recv() {
            self.take(r);
        }
    }
}

fn run(db: &std::path::Path, rx: &Receiver<LibraryRequest>, view: &ArcSwap<LibraryView>) {
    let index = Index::open(db);
    publish(view, |v| totals(v, &index));
    let mut pending = Pending::default();
    loop {
        if pending.rescan.is_none() && pending.search.is_none() && !pending.shutdown {
            match rx.recv() {
                Ok(r) => pending.take(r),
                Err(_) => return,
            }
        }
        pending.drain(rx);
        if pending.shutdown {
            return;
        }
        if let Some((seq, query)) = pending.search.take() {
            answer(view, &index, seq, &query);
        }
        if let Some((roots, limits)) = pending.rescan.take() {
            scan(view, &index, rx, &mut pending, &roots, limits);
        }
    }
}

/// One scan. Between steps it answers the newest search and stops when a
/// newer rescan or shutdown arrives (left in `pending`).
fn scan(
    view: &ArcSwap<LibraryView>,
    index: &Index,
    rx: &Receiver<LibraryRequest>,
    pending: &mut Pending,
    roots: &[PathBuf],
    limits: ScanLimits,
) {
    let cancel = AtomicBool::new(false);
    publish(view, |v| v.scanning = Some(ScanProgress::default()));
    let report = index.scan(roots, limits, &cancel, &mut |p| {
        pending.drain(rx);
        if pending.rescan.is_some() || pending.shutdown {
            cancel.store(true, Ordering::Relaxed);
        }
        if let Some((seq, query)) = pending.search.take() {
            answer(view, index, seq, &query);
        }
        publish(view, |v| {
            v.scanning = Some(p);
            v.count = index.count();
        });
    });
    publish(view, |v| {
        v.scanning = None;
        totals(v, index);
        if !report.cancelled {
            v.last_scan = Some(report);
        }
    });
}

fn answer(view: &ArcSwap<LibraryView>, index: &Index, seq: u64, query: &Query) {
    let results: Arc<[StyleHit]> = index.search(query).into();
    publish(view, |v| {
        if seq >= v.results_seq {
            v.results = Arc::clone(&results);
            v.results_seq = seq;
        }
    });
}

fn totals(v: &mut LibraryView, index: &Index) {
    v.count = index.count();
    v.failed = index.failed();
    v.folders = index.folders();
}

/// Publishes a changed copy of the view (only this thread writes it).
fn publish(view: &ArcSwap<LibraryView>, change: impl FnOnce(&mut LibraryView)) {
    let mut next = LibraryView::clone(&view.load());
    change(&mut next);
    view.store(Arc::new(next));
}
