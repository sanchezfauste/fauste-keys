//! Loading and saving `panel.json`: the panel as the player left it
//! (R74), as leniently as the other state files.

use std::io;
use std::path::Path;

use fk_model::panel::Panel;
use serde_json::Value;

use crate::atomic::write_atomic;
use crate::named_files::load_object;

/// The layout this version writes.
const SCHEMA_VERSION: u64 = 1;

/// The panel kept in `path` (`None` when there is none yet) and what
/// loading had to fix. Never fails: a damaged file is set aside and the
/// newest usable of its `backups` is used; a field that cannot be read
/// takes its default.
pub fn load_panel(path: &Path, backups: usize) -> (Option<Panel>, Vec<String>) {
    let mut warnings = Vec::new();
    let Some(mut value) = load_object(path, backups, &mut warnings) else {
        return (None, warnings);
    };
    if let Some(map) = value.as_object_mut() {
        map.remove("schema_version");
    }
    let Ok(mut root) = serde_json::to_value(Panel::default()) else {
        return (None, warnings);
    };
    let mut bad = Vec::new();
    merge(&mut root, "", &value, &mut bad);
    warnings.extend(
        bad.into_iter()
            .map(|field| format!("{}: {field} unusable; ignored", path.display())),
    );
    let mut panel: Panel = serde_json::from_value(root).unwrap_or_default();
    panel.sanitize();
    (Some(panel), warnings)
}

/// Puts each field of `value` that a panel accepts over the one in `root`;
/// the others are listed in `bad`. Objects and lists are taken field by
/// field, so what the file leaves out keeps its default.
fn merge(root: &mut Value, at: &str, value: &Value, bad: &mut Vec<String>) {
    let fields: Vec<(String, &Value)> = match value {
        Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(i, v)| (i.to_string(), v))
            .collect(),
        _ => return,
    };
    for (key, v) in fields {
        let field = format!("{at}/{}", key.replace('~', "~0").replace('/', "~1"));
        let Some(slot) = root.pointer_mut(&field) else {
            bad.push(field);
            continue;
        };
        if matches!(
            (&*slot, v),
            (Value::Object(_), Value::Object(_)) | (Value::Array(_), Value::Array(_))
        ) {
            merge(root, &field, v, bad);
            continue;
        }
        let default = std::mem::replace(slot, v.clone());
        if serde_json::from_value::<Panel>(root.clone()).is_err() {
            if let Some(slot) = root.pointer_mut(&field) {
                *slot = default;
            }
            bad.push(field);
        }
    }
}

/// Saves the panel atomically, keeping `backups` previous versions.
pub fn save_panel(path: &Path, panel: &Panel, backups: usize) -> io::Result<()> {
    let mut value = serde_json::to_value(panel).map_err(io::Error::other)?;
    if let Some(map) = value.as_object_mut() {
        map.insert("schema_version".to_owned(), SCHEMA_VERSION.into());
    }
    let bytes = serde_json::to_vec_pretty(&value).map_err(io::Error::other)?;
    write_atomic(path, &bytes, backups)
}
