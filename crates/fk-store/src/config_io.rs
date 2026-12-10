//! Loading and saving `config.json` (spec §5.3).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fk_model::config::Config;
use serde_json::Value;

use crate::atomic::{backup_path, unused_sibling, write_atomic};
use crate::lenient::config_from_value;

/// Largest `config.json` read; anything bigger is not a config.
const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;

/// Where a loaded configuration came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadSource {
    Primary,
    Backup(usize),
    Defaults,
}

/// A configuration ready to use, with what loading had to fix.
#[derive(Clone, Debug)]
pub struct LoadedConfig {
    pub config: Config,
    pub source: LoadSource,
    pub warnings: Vec<String>,
    /// Where a damaged file was moved.
    pub quarantined: Option<PathBuf>,
}

enum Candidate {
    Missing,
    Unusable(String),
    TooNew(u64),
    Json(Value),
}

fn read(path: &Path) -> Candidate {
    match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Candidate::Missing,
        Err(e) => return Candidate::Unusable(e.to_string()),
        Ok(meta) if meta.len() > MAX_CONFIG_BYTES => {
            return Candidate::Unusable(format!("{} bytes is too large", meta.len()));
        }
        Ok(_) => {}
    }
    let value = match fs::read(path).map(|b| serde_json::from_slice::<Value>(&b)) {
        Ok(Ok(value)) => value,
        Ok(Err(e)) => return Candidate::Unusable(e.to_string()),
        Err(e) => return Candidate::Unusable(e.to_string()),
    };
    if !value.is_object() {
        return Candidate::Unusable("not a JSON object".into());
    }
    match value.get("schema_version").and_then(Value::as_u64) {
        Some(v) if v > u64::from(Config::SCHEMA_VERSION) => Candidate::TooNew(v),
        _ => Candidate::Json(value),
    }
}

/// Renames what earlier versions called otherwise: `library.style_folders`
/// (schema 2) is `library.folders`; `arranger.full_keyboard_window_ms` is
/// `arranger.chord_window_ms`.
fn migrate(value: &mut Value) {
    if let Some(Value::Object(arranger)) = value.get_mut("arranger")
        && !arranger.contains_key("chord_window_ms")
        && let Some(old) = arranger.remove("full_keyboard_window_ms")
    {
        arranger.insert("chord_window_ms".to_owned(), old);
    }
    if let Some(Value::Object(library)) = value.get_mut("library")
        && !library.contains_key("folders")
        && let Some(old) = library.remove("style_folders")
    {
        library.insert("folders".to_owned(), old);
    }
}

/// Gives a configuration written under schema `written` the default
/// shortcuts added since, unless their action already has a shortcut or
/// their key is taken.
fn add_new_shortcuts(config: &mut Config, written: u32) {
    let shortcuts = &mut config.controls.shortcuts;
    for d in fk_model::control::default_shortcuts() {
        if fk_model::control::shortcut_schema(d.action) > written
            && !shortcuts
                .iter()
                .any(|s| s.action == d.action || s.key == d.key)
        {
            shortcuts.push(d);
        }
    }
}

/// Loads the configuration. Never fails: a missing file gives the defaults
/// silently; a damaged one is quarantined (`config.json.corrupt-<secs>`) and
/// the newest usable backup is used; a file from a newer version is left
/// untouched and the defaults are used.
pub fn load_config(path: &Path, backups: usize) -> LoadedConfig {
    let mut warnings = Vec::new();
    let mut quarantined = None;
    let candidates = std::iter::once((LoadSource::Primary, path.to_path_buf()))
        .chain((1..=backups).map(|n| (LoadSource::Backup(n), backup_path(path, n))));
    for (source, candidate) in candidates {
        match read(&candidate) {
            Candidate::Missing => {}
            Candidate::TooNew(v) => {
                warnings.push(format!(
                    "{}: written by a newer version (schema {v}); left untouched, using the defaults",
                    candidate.display()
                ));
                return LoadedConfig {
                    config: Config::default(),
                    source: LoadSource::Defaults,
                    warnings,
                    quarantined,
                };
            }
            Candidate::Unusable(why) => {
                warnings.push(format!("{}: unusable ({why})", candidate.display()));
                if source == LoadSource::Primary {
                    let target = unused_sibling(&candidate, "corrupt");
                    match fs::rename(&candidate, &target) {
                        Ok(()) => quarantined = Some(target),
                        Err(e) => warnings.push(format!(
                            "{}: could not quarantine: {e}",
                            candidate.display()
                        )),
                    }
                }
            }
            Candidate::Json(mut value) => {
                migrate(&mut value);
                let mut config = config_from_value(&value, &mut warnings);
                let written = value
                    .get("schema_version")
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                add_new_shortcuts(&mut config, written);
                config.schema_version = Config::SCHEMA_VERSION;
                warnings.extend(
                    config
                        .validate()
                        .into_iter()
                        .map(|w| format!("config {}: {}", w.field, w.message)),
                );
                return LoadedConfig {
                    config,
                    source,
                    warnings,
                    quarantined,
                };
            }
        }
    }
    let mut config = Config::default();
    warnings.extend(
        config
            .validate()
            .into_iter()
            .map(|w| format!("config {}: {}", w.field, w.message)),
    );
    LoadedConfig {
        config,
        source: LoadSource::Defaults,
        warnings,
        quarantined,
    }
}

/// Saves the configuration atomically, keeping `backups` previous versions.
pub fn save_config(path: &Path, config: &Config, backups: usize) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(config).map_err(io::Error::other)?;
    write_atomic(path, &bytes, backups)
}
