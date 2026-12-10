//! The database: opened, checked, and rebuilt when it is not ours.

use std::path::Path;

use rusqlite::Connection;

/// The layout this build writes (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i32 = 2;

const SCHEMA: &str = "
CREATE TABLE files (id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, root TEXT NOT NULL,
  folder TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  ok INTEGER NOT NULL, error TEXT, tempo REAL, beats INTEGER, unit INTEGER,
  name_f TEXT NOT NULL, folder_f TEXT NOT NULL,
  kind INTEGER NOT NULL DEFAULT 0, title TEXT, bars INTEGER, lyrics INTEGER NOT NULL DEFAULT 0,
  title_f TEXT NOT NULL DEFAULT '');
CREATE TABLE songs (style_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  title TEXT NOT NULL, genre TEXT NOT NULL, tempo REAL, text_f TEXT NOT NULL);
CREATE INDEX songs_style ON songs(style_id);
PRAGMA user_version = 2;
";

/// The library index: style files and MIDI songs.
pub struct Index {
    /// `None` only when not even a database in memory could be made: the
    /// index is then empty and finds nothing.
    pub(crate) conn: Option<Connection>,
}

impl Index {
    /// The index in `path`. A file that does not open, is not a database
    /// or holds another layout is deleted and made again; if even that
    /// fails the index lives in memory. Never fails.
    pub fn open(path: &Path) -> Index {
        match open_at(path) {
            Ok(conn) => return Index { conn: Some(conn) },
            Err(e) => tracing::warn!("library index {}: {e}; rebuilding it", path.display()),
        }
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut p = path.as_os_str().to_owned();
            p.push(suffix);
            let _ = std::fs::remove_file(p);
        }
        match open_at(path) {
            Ok(conn) => Index { conn: Some(conn) },
            Err(e) => {
                tracing::warn!(
                    "library index {}: {e}; keeping it in memory",
                    path.display()
                );
                Index::open_in_memory()
            }
        }
    }

    /// An index that lives in memory only.
    pub fn open_in_memory() -> Index {
        match Connection::open_in_memory().and_then(|c| prepare(&c).map(|()| c)) {
            Ok(conn) => Index { conn: Some(conn) },
            Err(e) => {
                tracing::error!("library index in memory: {e}");
                Index { conn: None }
            }
        }
    }

    /// Files indexed (styles and songs).
    pub fn count(&self) -> usize {
        self.scalar("SELECT count(*) FROM files")
    }

    /// Files that could not be read.
    pub fn failed(&self) -> usize {
        self.scalar("SELECT count(*) FROM files WHERE ok = 0")
    }

    fn scalar(&self, sql: &str) -> usize {
        self.conn
            .as_ref()
            .and_then(|c| c.query_row(sql, [], |r| r.get::<_, i64>(0)).ok())
            .map_or(0, |n| usize::try_from(n).unwrap_or(0))
    }
}

fn open_at(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    prepare(&conn)?;
    Ok(conn)
}

/// Checks the layout, making it in an empty database.
fn prepare(conn: &Connection) -> rusqlite::Result<()> {
    conn.pragma_update(None, "foreign_keys", true)?;
    let version: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    match (version, tables) {
        (0, 0) => conn.execute_batch(SCHEMA),
        (SCHEMA_VERSION, _) => conn.query_row("SELECT count(*) FROM files", [], |_| Ok(())),
        _ => Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISMATCH),
            Some(format!("another layout (version {version})")),
        )),
    }
}
