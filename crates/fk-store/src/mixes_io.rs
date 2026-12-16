//! Loading and saving `mixes.json`: the part mixer's volume overrides per
//! style and song file (part mixer design, R70), as leniently as the
//! favourites.

use std::fs;
use std::io;
use std::path::Path;

use fk_model::mixer::{MixEntry, MixMemory, SONG_CHANNELS};
use serde_json::{Value, json};

use crate::atomic::{backup_path, unused_sibling, write_atomic};

/// The layout this version writes.
const SCHEMA_VERSION: u64 = 1;
/// Largest file read.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_VOLUME: u64 = 127;

/// The remembered mixes, at most `limit` files, and what loading had to
/// fix. Never fails: a damaged file is set aside and the newest usable of
/// its `backups` is used.
pub fn load_mixes(path: &Path, backups: usize, limit: usize) -> (MixMemory, Vec<String>) {
    let mut warnings = Vec::new();
    let candidates = std::iter::once((true, path.to_path_buf()))
        .chain((1..=backups).map(|n| (false, backup_path(path, n))));
    for (primary, candidate) in candidates {
        match read(&candidate) {
            Ok(None) => {}
            Ok(Some(value)) => {
                let entries = entries(&value, &candidate, &mut warnings);
                return (MixMemory::from_entries(entries, limit), warnings);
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
    (MixMemory::default(), warnings)
}

/// The usable entries of `value`, in order.
fn entries(value: &Value, file: &Path, warnings: &mut Vec<String>) -> Vec<MixEntry> {
    let Some(items) = value.get("files").and_then(Value::as_array) else {
        warnings.push(format!("{}: no files", file.display()));
        return Vec::new();
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match entry(item) {
            Ok((e, clamped)) => {
                if clamped {
                    warnings.push(format!(
                        "{}: entry {}: volumes over 127 lowered",
                        file.display(),
                        i + 1
                    ));
                }
                Some(e)
            }
            Err(why) => {
                warnings.push(format!(
                    "{}: entry {} dropped ({why})",
                    file.display(),
                    i + 1
                ));
                None
            }
        })
        .collect()
}

/// One entry, and whether a volume was lowered to 127.
fn entry(item: &Value) -> Result<(MixEntry, bool), &'static str> {
    let path = item.get("path").and_then(Value::as_str).ok_or("no path")?;
    let list = item
        .get("volumes")
        .and_then(Value::as_array)
        .ok_or("no volumes")?;
    if list.is_empty() || list.len() > SONG_CHANNELS {
        return Err("wrong number of volumes");
    }
    let mut clamped = false;
    let mut volumes = Vec::with_capacity(list.len());
    for v in list {
        volumes.push(match v {
            Value::Null => None,
            v => {
                let n = v.as_u64().ok_or("a volume is not a number")?;
                clamped |= n > MAX_VOLUME;
                Some(u8::try_from(n.min(MAX_VOLUME)).unwrap_or(127))
            }
        });
    }
    Ok((
        MixEntry {
            path: path.to_owned(),
            volumes,
        },
        clamped,
    ))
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

/// Saves the mixes atomically, keeping `backups` previous versions.
pub fn save_mixes(path: &Path, mixes: &MixMemory, backups: usize) -> io::Result<()> {
    let files: Vec<Value> = mixes
        .entries()
        .iter()
        .map(|e| json!({ "path": e.path, "volumes": e.volumes }))
        .collect();
    let value = json!({ "schema_version": SCHEMA_VERSION, "files": files });
    let bytes = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(path, &bytes, backups)
}
