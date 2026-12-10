//! The search: every folded word of the query must appear in the file's
//! name, folder or (for a MIDI song) title, or in one of a style's songs (`instr`, so `%`, `_` and quotes
//! match themselves).

use std::path::PathBuf;

use rusqlite::types::Value;
use rusqlite::{Row, params_from_iter};

use crate::fold::fold;
use crate::index::Index;
use crate::scan::FileKind;

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub text: String,
    /// Only styles directly or deeper under this first-level folder.
    pub folder: Option<String>,
    /// Only these paths.
    pub favourites: Option<Vec<String>>,
    /// Only styles or only songs; `None` for both.
    pub kind: Option<FileKind>,
    pub limit: usize,
}

/// The song a style was found by.
#[derive(Clone, Debug, PartialEq)]
pub struct SongHit {
    pub title: String,
    pub genre: String,
    pub tempo_bpm: Option<f32>,
}

/// One file found: a style, or a MIDI song.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleHit {
    pub kind: FileKind,
    /// A song's title, as the file gives it.
    pub title: Option<String>,
    /// A song's length.
    pub bars: Option<u32>,
    /// The song has lyrics.
    pub lyrics: bool,
    pub path: PathBuf,
    pub name: String,
    pub folder: String,
    pub tempo_bpm: Option<f32>,
    pub time_signature: Option<(u8, u8)>,
    pub ok: bool,
    pub error: Option<String>,
    /// Set when only a song matched.
    pub song: Option<SongHit>,
}

impl Index {
    /// The styles matching `q`, best first: name starts with the first
    /// word, then name or folder contains every word, then a song does;
    /// by name within each.
    pub fn search(&self, q: &Query) -> Vec<StyleHit> {
        let Some(conn) = self.conn.as_ref() else {
            return Vec::new();
        };
        let words: Vec<String> = fold(&q.text)
            .split(' ')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect();
        let mut args: Vec<Value> = Vec::new();
        let mut filters = String::new();
        if let Some(kind) = q.kind {
            filters.push_str(" AND s.kind = ?");
            args.push(Value::Integer(kind.code()));
        }
        if let Some(folder) = &q.folder {
            filters.push_str(" AND s.folder = ?");
            args.push(Value::Text(folder.clone()));
        }
        if let Some(favs) = &q.favourites {
            if favs.is_empty() {
                return Vec::new();
            }
            filters.push_str(" AND s.path IN (");
            filters.push_str(&vec!["?"; favs.len()].join(","));
            filters.push(')');
            args.extend(favs.iter().cloned().map(Value::Text));
        }
        let style_match = words
            .iter()
            .map(|_| "(instr(s.name_f, ?) > 0 OR instr(s.folder_f, ?) > 0 OR instr(s.title_f, ?) > 0)")
            .collect::<Vec<_>>()
            .join(" AND ");
        let song_match = words
            .iter()
            .map(|_| "instr(g.text_f, ?) > 0")
            .collect::<Vec<_>>()
            .join(" AND ");
        let limit = i64::try_from(q.limit).unwrap_or(i64::MAX);
        let sql;
        if words.is_empty() {
            sql = format!(
                "SELECT s.path, s.name, s.folder, s.tempo, s.beats, s.unit, s.ok, s.error,
                   NULL, NULL, NULL, s.kind, s.title, s.bars, s.lyrics
                 FROM files s WHERE 1{filters} ORDER BY s.name_f, s.name LIMIT ?"
            );
            args.push(Value::Integer(limit));
        } else {
            sql = format!(
                "SELECT path, name, folder, tempo, beats, unit, ok, error, title, genre, stempo,
                   kind, ftitle, bars, lyrics FROM (
                   SELECT s.path, s.name, s.folder, s.tempo, s.beats, s.unit, s.ok, s.error,
                     NULL AS title, NULL AS genre, NULL AS stempo,
                     s.kind AS kind, s.title AS ftitle, s.bars AS bars, s.lyrics AS lyrics,
                     CASE WHEN substr(s.name_f, 1, length(?)) = ? THEN 0
                          WHEN {name_match} THEN 1 ELSE 2 END AS rank,
                     s.name_f AS key
                   FROM files s WHERE {style_match}{filters}
                   UNION ALL
                   SELECT s.path, s.name, s.folder, s.tempo, s.beats, s.unit, s.ok, s.error,
                     g.title, g.genre, g.tempo, s.kind, s.title, s.bars, s.lyrics, 3, s.name_f
                   FROM files s JOIN songs g ON g.style_id = s.id
                   WHERE {song_match}{filters}
                     AND NOT ({style_match})
                     AND g.rowid = (SELECT min(g2.rowid) FROM songs g2
                                    WHERE g2.style_id = s.id AND {song_match2})
                 ) ORDER BY rank, key, name LIMIT ?",
                song_match2 = song_match.replace("g.text_f", "g2.text_f"),
                name_match = words
                    .iter()
                    .map(|_| "instr(s.name_f, ?) > 0")
                    .collect::<Vec<_>>()
                    .join(" AND "),
            );
            let first = words.first().cloned().unwrap_or_default();
            let mut all = vec![Value::Text(first.clone()), Value::Text(first)];
            all.extend(words.iter().map(|w| Value::Text(w.clone())));
            for w in &words {
                all.push(Value::Text(w.clone()));
                all.push(Value::Text(w.clone()));
                all.push(Value::Text(w.clone()));
            }
            all.extend(args.iter().cloned());
            for w in &words {
                all.push(Value::Text(w.clone()));
            }
            all.extend(args.iter().cloned());
            for w in &words {
                all.push(Value::Text(w.clone()));
                all.push(Value::Text(w.clone()));
                all.push(Value::Text(w.clone()));
            }
            for w in &words {
                all.push(Value::Text(w.clone()));
            }
            all.push(Value::Integer(limit));
            args = all;
        }
        let Ok(mut st) = conn.prepare(&sql) else {
            return Vec::new();
        };
        let rows = st.query_map(params_from_iter(args), hit);
        let mut hits: Vec<StyleHit> = match rows {
            Ok(rows) => rows.flatten().collect(),
            Err(e) => {
                tracing::warn!("library search: {e}");
                Vec::new()
            }
        };
        if let Some(favs) = &q.favourites {
            missing_favourites(conn, favs, &words, q.limit, &mut hits);
        }
        hits
    }

    /// The first-level folders, sorted ("" for files at a root).
    pub fn folders(&self) -> Vec<String> {
        let Some(conn) = self.conn.as_ref() else {
            return Vec::new();
        };
        let Ok(mut st) = conn.prepare("SELECT DISTINCT folder FROM files ORDER BY folder") else {
            return Vec::new();
        };
        st.query_map([], |r| r.get::<_, String>(0))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }
}

/// Favourites the index does not hold (a file gone, a folder removed)
/// stay listed, failed, after the others, when their name matches.
fn missing_favourites(
    conn: &rusqlite::Connection,
    favs: &[String],
    words: &[String],
    limit: usize,
    hits: &mut Vec<StyleHit>,
) {
    for path in favs {
        if hits.len() >= limit {
            return;
        }
        let known = conn
            .query_row("SELECT 1 FROM files WHERE path = ?1", [path], |_| Ok(()))
            .is_ok();
        if known || hits.iter().any(|h| h.path.as_os_str() == path.as_str()) {
            continue;
        }
        let path = PathBuf::from(path);
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folded = fold(&name);
        if words.iter().all(|w| folded.contains(w.as_str())) {
            hits.push(StyleHit {
                kind: FileKind::of(&path).unwrap_or_default(),
                path,
                name,
                folder: String::new(),
                tempo_bpm: None,
                time_signature: None,
                ok: false,
                error: Some("not in the library (the file or its folder is gone)".to_owned()),
                ..StyleHit::default()
            });
        }
    }
}

fn hit(r: &Row<'_>) -> rusqlite::Result<StyleHit> {
    let beats: Option<u8> = r.get(4)?;
    let unit: Option<u8> = r.get(5)?;
    let title: Option<String> = r.get(8)?;
    Ok(StyleHit {
        kind: FileKind::from_code(r.get(11)?),
        title: r.get(12)?,
        bars: r.get(13)?,
        lyrics: r.get(14)?,
        path: PathBuf::from(r.get::<_, String>(0)?),
        name: r.get(1)?,
        folder: r.get(2)?,
        tempo_bpm: r.get::<_, Option<f64>>(3)?.map(|t| t as f32),
        time_signature: beats.zip(unit),
        ok: r.get(6)?,
        error: r.get(7)?,
        song: match title {
            Some(title) => Some(SongHit {
                title,
                genre: r.get::<_, Option<String>>(9)?.unwrap_or_default(),
                tempo_bpm: r.get::<_, Option<f64>>(10)?.map(|t| t as f32),
            }),
            None => None,
        },
    })
}
