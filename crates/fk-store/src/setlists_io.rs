//! Loading and saving setlists (Phase 2 design §2.3): one file per
//! setlist in `setlists/`, as leniently as the registration banks.

use std::io;
use std::path::Path;

use fk_model::setlist::{Setlist, SetlistEntry, setlist_file_name};
use serde_json::{Value, json};

use crate::atomic::write_atomic;
use crate::named_files::{Named, file_name, json_files, keep_apart, load_object, name_of};

/// The layout this version writes.
const SCHEMA_VERSION: u64 = 1;

/// Every setlist in `dir`, by name, and what loading had to fix. Never
/// fails: a damaged file is set aside and its newest usable backup used;
/// an entry that cannot be read is dropped.
pub fn load_setlists(dir: &Path, backups: usize) -> (Vec<Setlist>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut lists: Vec<Setlist> = json_files(dir)
        .iter()
        .filter_map(|f| {
            load_object(f, backups, &mut warnings).map(|v| setlist(&v, f, &mut warnings))
        })
        .collect();
    keep_apart(&mut lists, "setlist", &mut warnings);
    (lists, warnings)
}

impl Named for Setlist {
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
        setlist_file_name(&self.name)
    }
}

fn setlist(value: &Value, file: &Path, warnings: &mut Vec<String>) -> Setlist {
    let entries = value
        .get("entries")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| {
                    match serde_json::from_value::<SetlistEntry>(item.clone()) {
                        Ok(e) => Some(e),
                        Err(e) => {
                            warnings.push(format!(
                                "{}: entry {} unusable ({e}); dropped",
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
    Setlist {
        name: name_of(value, file),
        entries,
        file: file_name(file),
        revision: 0,
    }
}

/// Saves `list` in `dir` atomically, in its own file (or the one its name
/// gives when it has none), keeping `backups` previous versions.
pub fn save_setlist(dir: &Path, list: &Setlist, backups: usize) -> io::Result<()> {
    let value = json!({
        "schema_version": SCHEMA_VERSION,
        "name": list.name,
        "entries": list.entries,
    });
    let bytes = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    let file = if list.file.is_empty() {
        setlist_file_name(&list.name)
    } else {
        list.file.clone()
    };
    write_atomic(&dir.join(file), &bytes, backups)
}
