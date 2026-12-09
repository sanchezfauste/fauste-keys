//! Loading and saving registration banks (Phase 2 design §2.2): one file
//! per bank in `registrations/`, as leniently as the favourites.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fk_model::registration::{Bank, Registration};
use serde_json::{Value, json};

use crate::atomic::{backup_path, unused_sibling, write_atomic};

/// The layout this version writes.
const SCHEMA_VERSION: u64 = 1;
/// Largest file read.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

pub use fk_model::registration::bank_file_name;

/// Every bank in `dir`, by name, and what loading had to fix. Never fails:
/// a damaged file is set aside and its newest usable backup is used; a slot
/// that cannot be read is empty.
pub fn load_banks(dir: &Path, backups: usize) -> (Vec<Bank>, Vec<String>) {
    let mut warnings = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return (Vec::new(), warnings);
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json") && p.is_file())
        .collect();
    files.sort();
    let mut banks: Vec<Bank> = files
        .iter()
        .filter_map(|f| load_bank(f, backups, &mut warnings))
        .collect();
    // Two files with the same bank name (a copied file): the one not in
    // its name's own file gets a name of its own, so both stay apart.
    banks.sort_by_key(|b| (b.file != bank_file_name(&b.name), b.file.clone()));
    for i in 0..banks.len() {
        let taken = |n: &str, banks: &[Bank]| {
            banks
                .iter()
                .take(i)
                .any(|b| b.name.to_lowercase() == n.to_lowercase())
        };
        let Some(name) = banks.get(i).map(|b| b.name.clone()) else {
            continue;
        };
        if !taken(&name, &banks) {
            continue;
        }
        let new = (2..)
            .map(|n| format!("{name} ({n})"))
            .find(|n| {
                !banks
                    .iter()
                    .any(|b| b.name.to_lowercase() == n.to_lowercase())
            })
            .unwrap_or_default();
        if let Some(b) = banks.get_mut(i) {
            warnings.push(format!(
                "{}: another bank is called {name}; shown as {new}",
                b.file
            ));
            b.name = new;
        }
    }
    banks.sort_by(|a, b| a.name.cmp(&b.name));
    (banks, warnings)
}

fn load_bank(path: &Path, backups: usize, warnings: &mut Vec<String>) -> Option<Bank> {
    let candidates = std::iter::once((true, path.to_path_buf()))
        .chain((1..=backups).map(|n| (false, backup_path(path, n))));
    for (primary, candidate) in candidates {
        match read(&candidate) {
            Ok(None) => {}
            Ok(Some(value)) => return Some(bank(&value, path, warnings)),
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

fn bank(value: &Value, file: &Path, warnings: &mut Vec<String>) -> Bank {
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| file.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let slots = value
        .get("slots")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    if item.is_null() {
                        return None;
                    }
                    match serde_json::from_value::<Registration>(item.clone()) {
                        Ok(mut r) => {
                            r.sanitize();
                            Some(r)
                        }
                        Err(e) => {
                            warnings.push(format!(
                                "{}: slot {} unusable ({e}); left empty",
                                file.display(),
                                i + 1
                            ));
                            None
                        }
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Bank {
        name,
        slots,
        file: file
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        revision: 0,
    }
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

/// Saves `bank` in `dir` atomically, in its own file (or the one its name
/// gives when it has none), keeping `backups` previous versions.
pub fn save_bank(dir: &Path, bank: &Bank, backups: usize) -> io::Result<()> {
    let value = json!({
        "schema_version": SCHEMA_VERSION,
        "name": bank.name,
        "slots": bank.slots,
    });
    let bytes = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    let file = if bank.file.is_empty() {
        bank_file_name(&bank.name)
    } else {
        bank.file.clone()
    };
    write_atomic(&dir.join(file), &bytes, backups)
}
