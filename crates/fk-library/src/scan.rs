//! The incremental scan: every style file under the roots, parsed again
//! only when its size or modified time changed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, params};

use crate::fold::fold;
use crate::index::Index;

/// The extensions style files come with (compared case-insensitively).
pub const STYLE_EXTENSIONS: [&str; 6] = ["sty", "prs", "sst", "bcs", "pst", "pcs"];

/// Files written per transaction.
const BATCH: usize = 500;
/// Files between progress reports.
const REPORT_EVERY: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
    pub failed: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub failed: usize,
    pub cancelled: bool,
}

/// A style file found on disk.
struct Found {
    path: PathBuf,
    root: String,
    folder: String,
    size: i64,
    mtime: i64,
}

impl Index {
    /// Brings the index up to date with the style files under `roots`
    /// (files above `max_bytes` are indexed as failed). Rows under roots
    /// no longer listed go; rows under a root that cannot be read stay.
    /// `cancel` stops between files and removes nothing.
    pub fn scan(
        &self,
        roots: &[PathBuf],
        max_bytes: usize,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(ScanProgress),
    ) -> ScanReport {
        let mut report = ScanReport::default();
        let Some(conn) = self.conn.as_ref() else {
            return report;
        };
        let mut found = Vec::new();
        let mut unreadable: HashSet<String> = HashSet::new();
        for root in roots {
            let key = root.to_string_lossy().into_owned();
            if !root.is_dir() {
                tracing::warn!("library folder {} cannot be read", root.display());
                unreadable.insert(key);
                continue;
            }
            walk(root, root, &key, &mut found);
        }
        let known = known_rows(conn);
        let mut p = ScanProgress {
            done: 0,
            total: found.len(),
            failed: 0,
        };
        let mut seen: HashSet<String> = HashSet::with_capacity(found.len());
        for batch in found.chunks(BATCH) {
            // Unchecked: a search may run on this connection between
            // steps (from `progress`), seeing the rows written so far.
            let Ok(tx) = conn.unchecked_transaction() else {
                break;
            };
            for f in batch {
                if cancel.load(Ordering::Relaxed) {
                    report.cancelled = true;
                    break;
                }
                let key = f.path.to_string_lossy().into_owned();
                match known.get(&key) {
                    Some(&(size, mtime)) if size == f.size && mtime == f.mtime => {}
                    old => {
                        let ok = index_file(&tx, f, &key, max_bytes);
                        if !ok {
                            report.failed += 1;
                            p.failed += 1;
                        }
                        if old.is_some() {
                            report.updated += 1;
                        } else {
                            report.added += 1;
                        }
                    }
                }
                seen.insert(key);
                p.done += 1;
                if p.done.is_multiple_of(REPORT_EVERY) {
                    progress(p);
                }
            }
            if let Err(e) = tx.commit() {
                tracing::warn!("library index: {e}");
            }
            if report.cancelled {
                progress(p);
                return report;
            }
        }
        report.removed = remove_unseen(conn, &seen, &unreadable);
        progress(p);
        report
    }
}

/// Collects the style files under `dir` (symbolic links not followed).
fn walk(root: &Path, dir: &Path, root_key: &str, out: &mut Vec<Found>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            tracing::warn!("library folder {}: {e}", dir.display());
            return;
        }
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            walk(root, &path, root_key, out);
            continue;
        }
        if !kind.is_file() || !is_style(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
        let folder = path
            .strip_prefix(root)
            .ok()
            .and_then(|rel| {
                let mut parts = rel.components();
                let first = parts.next()?;
                parts
                    .next()
                    .map(|_| first.as_os_str().to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        out.push(Found {
            path,
            root: root_key.to_owned(),
            folder,
            size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
            mtime,
        });
    }
}

fn is_style(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| STYLE_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Path → (size, mtime) of every row.
fn known_rows(conn: &Connection) -> HashMap<String, (i64, i64)> {
    let mut out = HashMap::new();
    let Ok(mut st) = conn.prepare("SELECT path, size, mtime FROM styles") else {
        return out;
    };
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            (r.get::<_, i64>(1)?, r.get::<_, i64>(2)?),
        ))
    });
    if let Ok(rows) = rows {
        out.extend(rows.flatten());
    }
    out
}

/// Parses `f` and writes its row and songs; whether it parsed.
fn index_file(conn: &Connection, f: &Found, key: &str, max_bytes: usize) -> bool {
    let name = f
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = match std::fs::read(&f.path) {
        Ok(b) if b.len() <= max_bytes => Ok(b),
        Ok(_) => Err(format!("larger than {max_bytes} bytes")),
        Err(e) => Err(e.to_string()),
    };
    let parsed = bytes.and_then(|b| {
        fk_style::parse_style(&b, max_bytes)
            .map(|s| (s, fk_style::parse_mdb(&b)))
            .map_err(|e| e.to_string())
    });
    let (ok, error, tempo, meter, songs) = match parsed {
        Ok((style, songs)) => (
            true,
            None,
            Some(f64::from(style.tempo) / 100.0),
            Some(style.time_signature),
            songs,
        ),
        Err(e) => (false, Some(e), None, None, Vec::new()),
    };
    let written = conn.execute(
        "INSERT INTO styles (path, root, folder, name, size, mtime, ok, error, tempo, beats, unit,
           name_f, folder_f)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(path) DO UPDATE SET root = ?2, folder = ?3, name = ?4, size = ?5,
           mtime = ?6, ok = ?7, error = ?8, tempo = ?9, beats = ?10, unit = ?11,
           name_f = ?12, folder_f = ?13",
        params![
            key,
            f.root,
            f.folder,
            name,
            f.size,
            f.mtime,
            ok,
            error,
            tempo,
            meter.map(|m| m.0),
            meter.map(|m| m.1),
            fold(&name),
            fold(&f.folder),
        ],
    );
    if let Err(e) = written {
        tracing::warn!("library index, {}: {e}", f.path.display());
        return ok;
    }
    let id: Option<i64> = conn
        .query_row("SELECT id FROM styles WHERE path = ?1", [key], |r| r.get(0))
        .ok();
    if let Some(id) = id {
        let _ = conn.execute("DELETE FROM songs WHERE style_id = ?1", [id]);
        for s in &songs {
            let text = fold(&format!(
                "{} {} {} {}",
                s.title, s.genre, s.keywords[0], s.keywords[1]
            ));
            let _ = conn.execute(
                "INSERT INTO songs (style_id, title, genre, tempo, text_f) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, s.title, s.genre, s.tempo_bpm.map(f64::from), text],
            );
        }
    }
    ok
}

/// Deletes the rows not seen, except those under unreadable roots; how
/// many went.
fn remove_unseen(conn: &Connection, seen: &HashSet<String>, keep_roots: &HashSet<String>) -> usize {
    let mut gone = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT id, path, root FROM styles") {
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        });
        if let Ok(rows) = rows {
            for (id, path, root) in rows.flatten() {
                if !seen.contains(&path) && !keep_roots.contains(&root) {
                    gone.push(id);
                }
            }
        }
    }
    let Ok(tx) = conn.unchecked_transaction() else {
        return 0;
    };
    let mut n = 0;
    for id in &gone {
        n += tx
            .execute("DELETE FROM styles WHERE id = ?1", [id])
            .unwrap_or(0);
    }
    if let Err(e) = tx.commit() {
        tracing::warn!("library index: {e}");
        return 0;
    }
    n
}
