//! Loading and saving `favourites.json`: the style paths marked as
//! favourites (Phase 2 design §2.1), as leniently as the sound map.

use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Value, json};

use crate::atomic::{backup_path, unused_sibling, write_atomic};

/// The layout this version writes.
const SCHEMA_VERSION: u64 = 1;
/// Largest file read.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// The favourite paths and what loading had to fix. Never fails: a damaged
/// file is set aside and the newest usable of its `backups` is used.
pub fn load_favourites(path: &Path, backups: usize) -> (Vec<String>, Vec<String>) {
    let mut warnings = Vec::new();
    let candidates = std::iter::once((true, path.to_path_buf()))
        .chain((1..=backups).map(|n| (false, backup_path(path, n))));
    for (primary, candidate) in candidates {
        match read(&candidate) {
            Ok(None) => {}
            Ok(Some(value)) => {
                let list = paths(&value, &candidate, &mut warnings);
                return (list, warnings);
            }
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
    (Vec::new(), warnings)
}

/// The string paths of `value`, once each, in order.
fn paths(value: &Value, file: &Path, warnings: &mut Vec<String>) -> Vec<String> {
    let Some(items) = value.get("paths").and_then(Value::as_array) else {
        warnings.push(format!("{}: no paths", file.display()));
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    let mut dropped = 0;
    for item in items {
        match item.as_str() {
            Some(p) if !out.iter().any(|q| q == p) => out.push(p.to_owned()),
            Some(_) => {}
            None => dropped += 1,
        }
    }
    if dropped > 0 {
        warnings.push(format!(
            "{}: {dropped} entries that are not paths dropped",
            file.display()
        ));
    }
    out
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

/// Saves the favourites atomically, keeping `backups` previous versions.
pub fn save_favourites(path: &Path, list: &[String], backups: usize) -> io::Result<()> {
    let value = json!({ "schema_version": SCHEMA_VERSION, "paths": list });
    let bytes = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(path, &bytes, backups)
}
