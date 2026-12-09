//! Loading and saving registration banks (Phase 2 design §2.2): one file
//! per bank in `registrations/`, as leniently as the favourites.

use std::io;
use std::path::Path;

use fk_model::registration::{Bank, Registration};
use serde_json::{Value, json};

use crate::atomic::write_atomic;
use crate::named_files::{Named, file_name, json_files, keep_apart, load_object, name_of};

/// The layout this version writes.
const SCHEMA_VERSION: u64 = 1;

pub use fk_model::registration::bank_file_name;

/// Every bank in `dir`, by name, and what loading had to fix. Never fails:
/// a damaged file is set aside and its newest usable backup is used; a slot
/// that cannot be read is empty.
pub fn load_banks(dir: &Path, backups: usize) -> (Vec<Bank>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut banks: Vec<Bank> = json_files(dir)
        .iter()
        .filter_map(|f| load_object(f, backups, &mut warnings).map(|v| bank(&v, f, &mut warnings)))
        .collect();
    keep_apart(&mut banks, "bank", &mut warnings);
    (banks, warnings)
}

impl Named for Bank {
    fn name(&self) -> &str {
        &self.name
    }
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
    fn file(&self) -> &str {
        &self.file
    }
    fn own_file(&self) -> String {
        bank_file_name(&self.name)
    }
}

fn bank(value: &Value, file: &Path, warnings: &mut Vec<String>) -> Bank {
    let name = name_of(value, file);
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
        file: file_name(file),
        revision: 0,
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
