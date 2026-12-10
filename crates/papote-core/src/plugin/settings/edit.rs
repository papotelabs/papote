//! Writing one setting into the settings file's text, as the page saves it (wiki: Plugin
//! manifest, Stored values): only overrides are stored, a value equal to its default is removed,
//! other keys (unknown or reserved, valid or not) are kept as they are, the file is pretty-printed
//! with sorted keys so a diff in git is small, and it goes when it would be empty.

use super::resolve::parse_file;
use super::{SettingSchema, SettingType, SettingsError, SettingsRefusal, canonical};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The file's new text after setting `key` to `value` (`None`: back to its default), from its
/// text now (`None`: no file). `Ok(None)`: the file is to be deleted (no override left).
///
/// Refused, nothing written: a key the manifest does not declare, a secret, a value that fails
/// its schema ([`SettingsError::Invalid`]), and a file that is not a JSON object
/// ([`SettingsRefusal::FileInvalid`]: the core does not repair a file the person is editing).
pub fn set_value(
    schemas: &BTreeMap<String, SettingSchema>,
    text: Option<&str>,
    key: &str,
    value: Option<Value>,
) -> Result<Option<String>, SettingsError> {
    let schema = schemas
        .get(key)
        .ok_or_else(|| SettingsError::Invalid(format!("no setting {key:?}")))?;
    if schema.kind == SettingType::Secret {
        return Err(SettingsError::Invalid(format!(
            "{key:?} is a secret: it is set in the secret store, never in the settings file"
        )));
    }
    if super::folder::is_absolute(schema) {
        return Err(SettingsError::Invalid(format!(
            "{key:?} is a folder of this computer: it is kept in Papote's own store, never in \
             the settings file"
        )));
    }
    if let Some(v) = &value {
        schema
            .check(v)
            .map_err(|why| SettingsError::Invalid(format!("{key}: {why}")))?;
    }
    let mut file = match text {
        None => Map::new(),
        Some(text) => parse_file(text).map_err(|why| {
            SettingsError::refused(
                SettingsRefusal::FileInvalid,
                format!("the settings file {why}: fix it by hand first; nothing was written"),
            )
        })?,
    };
    match value {
        Some(v) if Some(&v) != schema.default.as_ref() => {
            file.insert(key.to_owned(), v);
        }
        _ => {
            file.remove(key);
        }
    }
    if file.is_empty() {
        return Ok(None);
    }
    pretty(&Value::Object(file)).map(Some)
}

/// `value` with sorted keys, two-space indented, ending in a newline. A failure is an error,
/// never an empty text, which would write a file without the person's overrides.
fn pretty(value: &Value) -> Result<String, SettingsError> {
    let mut text = serde_json::to_string_pretty(&canonical(value))
        .map_err(|e| SettingsError::Io(format!("the settings could not be written out: {e}")))?;
    text.push('\n');
    Ok(text)
}
