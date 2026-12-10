//! The incremental scan: every style file and MIDI song under the roots,
//! parsed again only when its size or modified time changed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, params};

use crate::fold::fold;
use crate::index::Index;

/// The extensions style files come with (compared case-insensitively).
pub const STYLE_EXTENSIONS: [&str; 6] = ["sty", "prs", "sst", "bcs", "pst", "pcs"];

/// The extensions MIDI songs come with (compared case-insensitively).
pub const SONG_EXTENSIONS: [&str; 3] = ["mid", "midi", "kar"];

/// What a library file is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FileKind {
    #[default]
    Style,
    Song,
}

impl FileKind {
    pub(crate) fn code(self) -> i64 {
        match self {
            Self::Style => 0,
            Self::Song => 1,
        }
    }

    pub(crate) fn from_code(code: i64) -> Self {
        if code == 1 { Self::Song } else { Self::Style }
    }

    /// The kind a file's extension gives, if it is one the library keeps.
    pub fn of(path: &Path) -> Option<FileKind> {
        let ext = path.extension().and_then(|e| e.to_str())?;
        if STYLE_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(ext)) {
            Some(Self::Style)
        } else if SONG_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(ext)) {
            Some(Self::Song)
        } else {
            None
        }
    }
}

/// The largest file of each kind the scan reads; larger ones are indexed
/// as failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanLimits {
    pub style_bytes: usize,
    pub song_bytes: usize,
}

impl ScanLimits {
    /// The configuration's limits: style files and MIDI files.
    pub fn from_config(c: &fk_model::config::Config) -> ScanLimits {
        let bytes = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
        ScanLimits {
            style_bytes: bytes(c.limits.max_style_file_bytes),
            song_bytes: bytes(c.limits.max_smf_bytes),
        }
    }

    /// The same limit for both kinds.
    pub fn same(bytes: usize) -> ScanLimits {
        ScanLimits {
            style_bytes: bytes,
            song_bytes: bytes,
        }
    }
}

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

/// A library file found on disk.
struct Found {
    path: PathBuf,
    kind: FileKind,
    root: String,
    folder: String,
    size: i64,
    mtime: i64,
}

impl Index {
    /// Brings the index up to date with the style files and songs under
    /// `roots` (files above their `limits` are indexed as failed). Rows under roots
    /// no longer listed go; rows under a root that cannot be read stay.
    /// A file that cannot be read (as opposed to parsed) keeps its row
    /// and is tried again next time; a root with a folder that cannot be
    /// read keeps all its rows. `progress` is called while the folders
    /// are walked too (`done` 0) and `cancel` stops there or between
    /// files, removing nothing.
    pub fn scan(
        &self,
        roots: &[PathBuf],
        limits: ScanLimits,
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
            let mut w = Walk {
                root,
                root_key: &key,
                out: &mut found,
                visited: 0,
                broken: None,
                stop: false,
                tick: &mut |total| {
                    progress(ScanProgress {
                        done: 0,
                        total,
                        failed: 0,
                    });
                    cancel.load(Ordering::Relaxed)
                },
            };
            w.dir(root);
            let (broken, stop) = (w.broken.take(), w.stop);
            if let Some(e) = broken {
                tracing::warn!(
                    "library folder {}: {e}; its styles are kept until it can be read",
                    root.display()
                );
                unreadable.insert(key);
            }
            if stop {
                report.cancelled = true;
                return report;
            }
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
                    old => match index_file(&tx, f, &key, limits) {
                        // Not read: the row stays as it was, and the file
                        // is tried again next time.
                        Indexed::Unread => {}
                        indexed => {
                            if indexed == Indexed::Failed {
                                report.failed += 1;
                                p.failed += 1;
                            }
                            if old.is_some() {
                                report.updated += 1;
                            } else {
                                report.added += 1;
                            }
                        }
                    },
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
        // A disk unplugged during the scan keeps its styles.
        for root in roots {
            if !root.is_dir() {
                unreadable.insert(root.to_string_lossy().into_owned());
            }
        }
        report.removed = remove_unseen(conn, &seen, &unreadable);
        progress(p);
        report
    }
}

/// A walk of one root: the style files found, the first folder that could
/// not be read, and whether `tick` (called every `REPORT_EVERY` entries
/// with the files found so far) asked to stop.
struct Walk<'a> {
    root: &'a Path,
    root_key: &'a str,
    out: &'a mut Vec<Found>,
    visited: usize,
    broken: Option<String>,
    stop: bool,
    tick: &'a mut dyn FnMut(usize) -> bool,
}

impl Walk<'_> {
    /// Collects the style files under `dir` (symbolic links not followed).
    fn dir(&mut self, dir: &Path) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => {
                if self.broken.is_none() {
                    self.broken = Some(format!("{}: {e}", dir.display()));
                }
                return;
            }
        };
        for entry in entries {
            if self.stop {
                return;
            }
            self.visited += 1;
            if self.visited.is_multiple_of(REPORT_EVERY) && (self.tick)(self.out.len()) {
                self.stop = true;
                return;
            }
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    if self.broken.is_none() {
                        self.broken = Some(format!("{}: {e}", dir.display()));
                    }
                    continue;
                }
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                self.dir(&path);
                continue;
            }
            let Some(file_kind) = FileKind::of(&path).filter(|_| kind.is_file()) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
            let folder = path
                .strip_prefix(self.root)
                .ok()
                .and_then(|rel| {
                    let mut parts = rel.components();
                    let first = parts.next()?;
                    parts
                        .next()
                        .map(|_| first.as_os_str().to_string_lossy().into_owned())
                })
                .unwrap_or_default();
            self.out.push(Found {
                path,
                kind: file_kind,
                root: self.root_key.to_owned(),
                folder,
                size: i64::try_from(meta.len()).unwrap_or(i64::MAX),
                mtime,
            });
        }
    }
}

/// Path → (size, mtime) of every row.
fn known_rows(conn: &Connection) -> HashMap<String, (i64, i64)> {
    let mut out = HashMap::new();
    let Ok(mut st) = conn.prepare("SELECT path, size, mtime FROM files") else {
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

/// What indexing one file did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Indexed {
    Parsed,
    /// Written as failed (not a style, too large).
    Failed,
    /// Could not be read: nothing written.
    Unread,
}

/// Parses `f` and writes its row (and a style's songs).
fn index_file(conn: &Connection, f: &Found, key: &str, limits: ScanLimits) -> Indexed {
    if f.kind == FileKind::Song {
        return index_song(conn, f, key, limits.song_bytes);
    }
    let max_bytes = limits.style_bytes;
    let name = f
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = match std::fs::read(&f.path) {
        Ok(b) if b.len() <= max_bytes => Ok(b),
        Ok(_) => Err(format!("larger than {max_bytes} bytes")),
        Err(e) => {
            tracing::debug!("library: {} not read: {e}", f.path.display());
            return Indexed::Unread;
        }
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
        "INSERT INTO files (path, root, folder, name, size, mtime, ok, error, tempo, beats, unit,
           name_f, folder_f, kind)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 0)
         ON CONFLICT(path) DO UPDATE SET root = ?2, folder = ?3, name = ?4, size = ?5,
           mtime = ?6, ok = ?7, error = ?8, tempo = ?9, beats = ?10, unit = ?11,
           name_f = ?12, folder_f = ?13, kind = 0",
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
        return if ok { Indexed::Parsed } else { Indexed::Failed };
    }
    let id: Option<i64> = conn
        .query_row("SELECT id FROM files WHERE path = ?1", [key], |r| r.get(0))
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
    if ok { Indexed::Parsed } else { Indexed::Failed }
}

/// What a song file says about itself.
struct SongFacts {
    title: Option<String>,
    bars: u32,
    tempo: f64,
    meter: (u8, u8),
    lyrics: bool,
}

fn song_facts(bytes: &[u8], max_bytes: usize) -> Result<SongFacts, String> {
    let smf = fk_midi::parse_smf(bytes, max_bytes).map_err(|e| e.to_string())?;
    let song = fk_midi::Song::from_smf(&smf);
    let lyrics = fk_midi::Lyrics::from_smf(&smf);
    let us = song
        .tempos
        .first()
        .map_or(500_000, |t| t.us_per_quarter)
        .max(1);
    Ok(SongFacts {
        title: lyrics.title.clone(),
        bars: song.bars(),
        tempo: (60_000_000.0 / f64::from(us) * 100.0).round() / 100.0,
        meter: song.meters.first().map_or((4, 4), |m| (m.num, m.den)),
        lyrics: !lyrics.is_empty(),
    })
}

/// Parses the song `f` and writes its row.
fn index_song(conn: &Connection, f: &Found, key: &str, max_bytes: usize) -> Indexed {
    let name = f
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let facts = match std::fs::read(&f.path) {
        Ok(b) if b.len() <= max_bytes => song_facts(&b, max_bytes),
        Ok(_) => Err(format!("larger than {max_bytes} bytes")),
        Err(e) => {
            tracing::debug!("library: {} not read: {e}", f.path.display());
            return Indexed::Unread;
        }
    };
    let ok = facts.is_ok();
    let (error, facts) = match facts {
        Ok(facts) => (None, Some(facts)),
        Err(e) => (Some(e), None),
    };
    let title = facts.as_ref().and_then(|s| s.title.clone());
    let written = conn.execute(
        "INSERT INTO files (path, root, folder, name, size, mtime, ok, error, tempo, beats, unit,
           name_f, folder_f, kind, title, bars, lyrics, title_f)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 1, ?14, ?15, ?16, ?17)
         ON CONFLICT(path) DO UPDATE SET root = ?2, folder = ?3, name = ?4, size = ?5,
           mtime = ?6, ok = ?7, error = ?8, tempo = ?9, beats = ?10, unit = ?11,
           name_f = ?12, folder_f = ?13, kind = 1, title = ?14, bars = ?15, lyrics = ?16,
           title_f = ?17",
        params![
            key,
            f.root,
            f.folder,
            name,
            f.size,
            f.mtime,
            ok,
            error,
            facts.as_ref().map(|s| s.tempo),
            facts.as_ref().map(|s| s.meter.0),
            facts.as_ref().map(|s| s.meter.1),
            fold(&name),
            fold(&f.folder),
            title,
            facts.as_ref().map(|s| s.bars),
            facts.as_ref().is_some_and(|s| s.lyrics),
            fold(title.as_deref().unwrap_or_default()),
        ],
    );
    if let Err(e) = written {
        tracing::warn!("library index, {}: {e}", f.path.display());
    }
    if ok { Indexed::Parsed } else { Indexed::Failed }
}

/// Deletes the rows not seen, except those under unreadable roots; how
/// many went.
fn remove_unseen(conn: &Connection, seen: &HashSet<String>, keep_roots: &HashSet<String>) -> usize {
    let mut gone = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT id, path, root FROM files") {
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
            .execute("DELETE FROM files WHERE id = ?1", [id])
            .unwrap_or(0);
    }
    if let Err(e) = tx.commit() {
        tracing::warn!("library index: {e}");
        return 0;
    }
    n
}
