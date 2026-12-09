//! Loading and saving `soundmap.json` (spec §4.3), as leniently as the
//! configuration: a missing or damaged file gives its newest usable backup
//! (else the default map), a damaged one is renamed aside, a bad entry is
//! dropped and the rest kept.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fk_model::soundmap::{MapEntry, SCHEMA_VERSION, SoundMap};
use serde_json::Value;

use crate::atomic::{backup_path, unused_sibling, write_atomic};
use crate::config_io::LoadSource;

/// Largest `soundmap.json` read; anything bigger is not a sound map.
const MAX_SOUND_MAP_BYTES: u64 = 16 * 1024 * 1024;

/// A sound map ready to use, with what loading had to fix.
#[derive(Clone, Debug)]
pub struct LoadedSoundMap {
    pub map: SoundMap,
    /// The file it came from: the map, a backup, or none (the default map).
    pub source: LoadSource,
    pub warnings: Vec<String>,
    /// Where a damaged file was moved.
    pub quarantined: Option<PathBuf>,
}

/// Loads the sound map. Never fails. A damaged file is renamed aside and
/// the newest usable of its `backups` is used. A file from a newer version
/// keeps its schema number, so [`save_sound_map`] will not overwrite it.
pub fn load_sound_map(path: &Path, backups: usize) -> LoadedSoundMap {
    let mut loaded = LoadedSoundMap {
        map: SoundMap::default_map(),
        source: LoadSource::Defaults,
        warnings: Vec::new(),
        quarantined: None,
    };
    let candidates = std::iter::once((LoadSource::Primary, path.to_path_buf()))
        .chain((1..=backups).map(|n| (LoadSource::Backup(n), backup_path(path, n))));
    for (source, candidate) in candidates {
        match read(&candidate) {
            Ok(None) => {}
            Ok(Some(value)) => {
                loaded.source = source;
                from_value(&value, &candidate, &mut loaded);
                return loaded;
            }
            Err(why) => {
                loaded
                    .warnings
                    .push(format!("{}: unusable ({why})", candidate.display()));
                if source == LoadSource::Primary {
                    let target = unused_sibling(&candidate, "corrupt");
                    match fs::rename(&candidate, &target) {
                        Ok(()) => loaded.quarantined = Some(target),
                        Err(e) => loaded.warnings.push(format!(
                            "{}: could not quarantine: {e}",
                            candidate.display()
                        )),
                    }
                }
            }
        }
    }
    loaded
}

/// The map in `value`, read from `path`, into `loaded`.
fn from_value(value: &Value, path: &Path, loaded: &mut LoadedSoundMap) {
    let schema = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(SCHEMA_VERSION);
    if schema > SCHEMA_VERSION {
        loaded.warnings.push(format!(
            "{}: written by a newer version (schema {schema}); reading what this version understands, never overwriting it",
            path.display()
        ));
    }
    let Some(entries) = value.get("entries").and_then(Value::as_array) else {
        loaded.warnings.push(format!(
            "{}: no entries; using the default map",
            path.display()
        ));
        return;
    };
    let mut map = SoundMap {
        schema_version: schema.max(SCHEMA_VERSION),
        entries: Vec::with_capacity(entries.len()),
    };
    for (i, e) in entries.iter().enumerate() {
        match serde_json::from_value::<MapEntry>(e.clone()) {
            Ok(entry) => map.entries.push(entry),
            // A newer version's entry is expected not to parse.
            Err(_) if schema > SCHEMA_VERSION => {}
            Err(err) => loaded
                .warnings
                .push(format!("sound map entry {}: dropped ({err})", i + 1)),
        }
    }
    loaded.warnings.extend(map.validate());
    loaded.map = map;
}

/// The file's JSON, `None` when there is no file, or why it is unusable.
fn read(path: &Path) -> Result<Option<Value>, String> {
    match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(meta) if meta.len() > MAX_SOUND_MAP_BYTES => {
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

/// Saves the sound map atomically, keeping `backups` previous versions.
/// Refuses a map read from a newer version's file.
pub fn save_sound_map(path: &Path, map: &SoundMap, backups: usize) -> io::Result<()> {
    if map.schema_version > SCHEMA_VERSION {
        return Err(io::Error::other(format!(
            "the sound map was written by a newer version (schema {}); not overwriting it",
            map.schema_version
        )));
    }
    let bytes = serde_json::to_vec_pretty(map).map_err(io::Error::other)?;
    write_atomic(path, &bytes, backups)
}
