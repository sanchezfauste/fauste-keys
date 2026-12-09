//! The search: every folded word of the query must appear in the style's
//! name or folder, or in one of its songs (`instr`, so `%`, `_` and quotes
//! match themselves).

use std::path::PathBuf;

use rusqlite::types::Value;
use rusqlite::{Row, params_from_iter};

use crate::fold::fold;
use crate::index::Index;

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub text: String,
    /// Only styles directly or deeper under this first-level folder.
    pub folder: Option<String>,
    /// Only these paths.
    pub favourites: Option<Vec<String>>,
    pub limit: usize,
}

/// The song a style was found by.
#[derive(Clone, Debug, PartialEq)]
pub struct SongHit {
    pub title: String,
    pub genre: String,
    pub tempo_bpm: Option<f32>,
}

/// One style found.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleHit {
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
            .map(|_| "(instr(s.name_f, ?) > 0 OR instr(s.folder_f, ?) > 0)")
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
                   NULL, NULL, NULL
                 FROM styles s WHERE 1{filters} ORDER BY s.name_f, s.name LIMIT ?"
            );
            args.push(Value::Integer(limit));
        } else {
            sql = format!(
                "SELECT path, name, folder, tempo, beats, unit, ok, error, title, genre, stempo FROM (
                   SELECT s.path, s.name, s.folder, s.tempo, s.beats, s.unit, s.ok, s.error,
                     NULL AS title, NULL AS genre, NULL AS stempo,
                     CASE WHEN substr(s.name_f, 1, length(?)) = ? THEN 0 ELSE 1 END AS rank,
                     s.name_f AS key
                   FROM styles s WHERE {style_match}{filters}
                   UNION ALL
                   SELECT s.path, s.name, s.folder, s.tempo, s.beats, s.unit, s.ok, s.error,
                     g.title, g.genre, g.tempo, 2, s.name_f
                   FROM styles s JOIN songs g ON g.style_id = s.id
                   WHERE {song_match}{filters}
                     AND NOT ({style_match})
                     AND g.rowid = (SELECT min(g2.rowid) FROM songs g2
                                    WHERE g2.style_id = s.id AND {song_match2})
                 ) ORDER BY rank, key, name LIMIT ?",
                song_match2 = song_match.replace("g.text_f", "g2.text_f"),
            );
            let first = words.first().cloned().unwrap_or_default();
            let mut all = vec![Value::Text(first.clone()), Value::Text(first)];
            for w in &words {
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
        match rows {
            Ok(rows) => rows.flatten().collect(),
            Err(e) => {
                tracing::warn!("library search: {e}");
                Vec::new()
            }
        }
    }

    /// The first-level folders, sorted ("" for files at a root).
    pub fn folders(&self) -> Vec<String> {
        let Some(conn) = self.conn.as_ref() else {
            return Vec::new();
        };
        let Ok(mut st) = conn.prepare("SELECT DISTINCT folder FROM styles ORDER BY folder") else {
            return Vec::new();
        };
        st.query_map([], |r| r.get::<_, String>(0))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }
}

fn hit(r: &Row<'_>) -> rusqlite::Result<StyleHit> {
    let beats: Option<u8> = r.get(4)?;
    let unit: Option<u8> = r.get(5)?;
    let title: Option<String> = r.get(8)?;
    Ok(StyleHit {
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
