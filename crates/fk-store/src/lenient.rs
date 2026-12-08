//! Lenient reading of a hand-edited `config.json`: every field is taken on
//! its own, so one bad value falls back to its default instead of
//! discarding the whole file. Range checks are left to `Config::validate`.

use fk_model::config::Config;
use serde_json::Value;

/// Builds a `Config` from the user's JSON, keeping every valid field.
pub fn config_from_value(user: &Value, warnings: &mut Vec<String>) -> Config {
    let Ok(mut root) = serde_json::to_value(Config::default()) else {
        return Config::default();
    };
    merge(&mut root, "", user, warnings);
    serde_json::from_value(root).unwrap_or_default()
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn accepts(root: &Value) -> bool {
    serde_json::from_value::<Config>(root.clone()).is_ok()
}

fn set(root: &mut Value, parent: &str, key: &str, value: Option<Value>) {
    if let Some(Value::Object(map)) = root.pointer_mut(parent) {
        match value {
            Some(v) => {
                map.insert(key.to_owned(), v);
            }
            None => {
                map.remove(key);
            }
        }
    }
}

fn merge(root: &mut Value, parent: &str, user: &Value, warnings: &mut Vec<String>) {
    let Some(fields) = user.as_object() else {
        if !user.is_null() {
            warnings.push(format!(
                "config{parent}: expected an object; using the defaults"
            ));
        }
        return;
    };
    for (key, value) in fields {
        let field = format!("{parent}/{}", escape(key));
        let Some(default) = root.pointer(&field).cloned() else {
            warnings.push(format!("config{field}: not used by this version; ignored"));
            continue;
        };
        if let (Value::Object(_), Value::Object(_)) = (&default, value) {
            merge(root, &field, value, warnings);
            continue;
        }
        let accepted = candidates(value, &default).into_iter().any(|candidate| {
            set(root, parent, key, Some(candidate));
            accepts(root)
        });
        if !accepted {
            set(root, parent, key, Some(default));
            warnings.push(format!(
                "config{field}: invalid value {}; using the default",
                short(value)
            ));
        }
    }
}

/// Values to try, most faithful first: the value itself, then, for an
/// integer field given a number, the number rounded and saturated to
/// decreasing widths (so `300` still fits a `u8` field as `255`, which
/// `validate` then clamps).
fn candidates(value: &Value, default: &Value) -> Vec<Value> {
    let mut out = vec![value.clone()];
    if (default.is_u64() || default.is_i64())
        && let Some(f) = value.as_f64()
        && f.is_finite()
    {
        let n = f.round().clamp(i64::MIN as f64, i64::MAX as f64) as i64;
        for (lo, hi) in [
            (i64::from(u32::MIN), i64::from(u32::MAX)),
            (i64::from(i16::MIN), i64::from(u16::MAX)),
            (i64::from(i8::MIN), i64::from(u8::MAX)),
            (i64::from(i8::MIN), i64::from(i8::MAX)),
            (0, i64::from(u8::MAX)),
        ] {
            out.push(Value::from(n.clamp(lo, hi)));
        }
    }
    out
}

/// `value` as JSON, cut to 40 characters for a log line.
fn short(value: &Value) -> String {
    let text = value.to_string();
    match text.char_indices().nth(40) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text,
    }
}
