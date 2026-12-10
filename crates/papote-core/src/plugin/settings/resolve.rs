//! From the settings file's text to the values a plugin gets (wiki: Plugin manifest, Stored
//! values: an invalid file, hand edits, the guard on `sensitive` values).

use super::folder::is_absolute;
use super::{
    DISABLED_KEY, PluginSettings, SLOT_PREFIX, SettingIssue, SettingIssueKind, SettingSchema,
    SettingType, settings_path, value_hash,
};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The file's text read as an object of values, or why it is ignored whole.
pub fn parse_file(text: &str) -> Result<Map<String, Value>, String> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err("is not a JSON object".into()),
        Err(e) => Err(format!(
            "is not valid JSON (line {}, column {}): {e}",
            e.line(),
            e.column()
        )),
    }
}

/// The settings of `plugin` from `text`, its settings file (`None`: there is none), checked
/// against `schemas`. `approved` maps a key to the hash of its approved value: a `sensitive`
/// value of the file applies only when its hash is there. Never read-only: the host sets that.
pub fn resolve(
    plugin: &str,
    schemas: &BTreeMap<String, SettingSchema>,
    text: Option<&str>,
    approved: &BTreeMap<String, String>,
) -> PluginSettings {
    resolve_with(plugin, schemas, text, approved, &BTreeMap::new())
}

/// [`resolve`], with the settings kept on this computer (`local`, by key; [`super::local`]).
/// An absolute folder setting takes its value from `local` only: the same key in the file is
/// listed as `unknown` and ignored, so a clone cannot point a plugin at a folder. A `local`
/// value that is not an absolute folder setting's, or fails its schema now (the plugin was
/// updated), is ignored.
pub fn resolve_with(
    plugin: &str,
    schemas: &BTreeMap<String, SettingSchema>,
    text: Option<&str>,
    approved: &BTreeMap<String, String>,
    local: &BTreeMap<String, Value>,
) -> PluginSettings {
    let mut values: BTreeMap<String, Value> = schemas
        .iter()
        .filter_map(|(k, s)| Some((k.clone(), s.default.clone()?)))
        .collect();
    let mut out = PluginSettings {
        file: settings_path(plugin),
        values: BTreeMap::new(),
        overridden: Vec::new(),
        file_error: None,
        issues: Vec::new(),
        read_only: None,
    };
    let file = match text.map(parse_file) {
        None => Map::new(),
        Some(Ok(map)) => map,
        Some(Err(e)) => {
            out.file_error = Some(e);
            Map::new()
        }
    };
    let issue = |key: &str, kind, reason: String, value: &Value| SettingIssue {
        key: key.to_owned(),
        kind,
        reason,
        value: value.clone(),
    };
    for (key, value) in &file {
        if key == DISABLED_KEY {
            continue;
        }
        if key.starts_with(SLOT_PREFIX) {
            values.insert(key.clone(), value.clone());
            continue;
        }
        let Some(schema) = schemas.get(key).filter(|s| s.kind != SettingType::Secret) else {
            let unknown = match schemas.get(key) {
                // Never echoed: the page and the plugins topic would show the secret.
                Some(_) => issue(
                    key,
                    SettingIssueKind::Unknown,
                    "a secret is never read from the settings file: remove it from the file \
                     and set it in the secret store"
                        .into(),
                    &Value::Null,
                ),
                None => issue(
                    key,
                    SettingIssueKind::Unknown,
                    "this plugin declares no such setting".into(),
                    value,
                ),
            };
            out.issues.push(unknown);
            continue;
        };
        if is_absolute(schema) {
            out.issues.push(issue(
                key,
                SettingIssueKind::Unknown,
                "a folder outside the workspace is never read from the settings file: remove it \
                 from the file and choose it on the settings page"
                    .into(),
                value,
            ));
            continue;
        }
        if let Err(why) = schema.check(value) {
            out.issues
                .push(issue(key, SettingIssueKind::Invalid, why, value));
            continue;
        }
        if schema.sensitive && approved.get(key) != Some(&value_hash(value)) {
            out.issues.push(issue(
                key,
                SettingIssueKind::NeedsApproval,
                "a command or a path to run, read from the file: it applies once you approve it"
                    .into(),
                value,
            ));
            continue;
        }
        values.insert(key.clone(), value.clone());
        out.overridden.push(key.clone());
    }
    for (key, value) in local {
        let fits = schemas
            .get(key)
            .is_some_and(|s| is_absolute(s) && s.check(value).is_ok());
        if fits {
            values.insert(key.clone(), value.clone());
            out.overridden.push(key.clone());
        }
    }
    out.values = values;
    out
}

/// The values of `now` that differ from `before`: each new or changed value, and `null` for a
/// key that lost its value. Empty when nothing the plugin sees changed.
pub fn changed(
    before: &BTreeMap<String, Value>,
    now: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    let mut out: BTreeMap<String, Value> = now
        .iter()
        .filter(|(k, v)| before.get(*k) != Some(v))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for key in before.keys().filter(|k| !now.contains_key(*k)) {
        out.insert(key.clone(), Value::Null);
    }
    out
}
