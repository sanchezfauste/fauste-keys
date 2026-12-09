//! A folder of named JSON files, one item each (registration banks,
//! setlists): listing, lenient reading with backups and set-aside, and
//! names kept apart when two files hold the same one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::atomic::{backup_path, unused_sibling};

/// Largest file read.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// The `*.json` files of `dir`, sorted; none when it cannot be read.
pub(crate) fn json_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json") && p.is_file())
        .collect();
    files.sort();
    files
}

/// The JSON object in `path`, or in its newest usable backup. A damaged
/// file is set aside.
pub(crate) fn load_object(
    path: &Path,
    backups: usize,
    warnings: &mut Vec<String>,
) -> Option<Value> {
    let candidates = std::iter::once((true, path.to_path_buf()))
        .chain((1..=backups).map(|n| (false, backup_path(path, n))));
    for (primary, candidate) in candidates {
        match read(&candidate) {
            Ok(None) => {}
            Ok(Some(value)) => return Some(value),
            Err(why) => {
                warnings.push(format!("{}: unusable ({why})", candidate.display()));
                if primary {
                    let target = unused_sibling(&candidate, "corrupt");
                    if let Err(e) = fs::rename(&candidate, &target) {
                        warnings.push(format!("{}: could not set aside: {e}", candidate.display()));
                    }
                }
            }
        }
    }
    None
}

fn read(path: &Path) -> Result<Option<Value>, String> {
    match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(meta) if meta.len() > MAX_BYTES => {
            return Err(format!("{} bytes is too large", meta.len()));
        }
        Ok(_) => {}
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if value.is_object() {
        Ok(Some(value))
    } else {
        Err("not a JSON object".into())
    }
}

/// The `name` field of `value`, else the file's stem.
pub(crate) fn name_of(value: &Value, file: &Path) -> String {
    value
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| file.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

/// The file name of `file` as a string.
pub(crate) fn file_name(file: &Path) -> String {
    file.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// How the items are named and kept.
pub(crate) trait Named {
    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
    fn file(&self) -> &str;
    /// The file its name gives.
    fn own_file(&self) -> String;
}

/// Gives a name of its own (`Name (2)`) to each item whose name another
/// one already has (a copied file), preferring to keep the name for the
/// item in its name's own file; then sorts by name.
pub(crate) fn keep_apart<T: Named>(items: &mut [T], kind: &str, warnings: &mut Vec<String>) {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    items.sort_by_key(|b| (b.file() != b.own_file(), b.file().to_owned()));
    for i in 0..items.len() {
        let Some(name) = items.get(i).map(|b| b.name().to_owned()) else {
            continue;
        };
        if !items.iter().take(i).any(|b| same(b.name(), &name)) {
            continue;
        }
        let new = (2..)
            .map(|n| format!("{name} ({n})"))
            .find(|n| !items.iter().any(|b| same(b.name(), n)))
            .unwrap_or_default();
        if let Some(b) = items.get_mut(i) {
            warnings.push(format!(
                "{}: another {kind} is called {name}; shown as {new}",
                b.file()
            ));
            b.set_name(new);
        }
    }
    items.sort_by(|a, b| a.name().cmp(b.name()));
}
