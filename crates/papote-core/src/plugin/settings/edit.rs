//! Writing one setting into the settings file's text, as the page saves it (wiki: Plugin
//! manifest, Stored values): only overrides are stored, a value equal to its default is removed,
//! other keys (unknown or reserved, valid or not) are kept as they are, the file is pretty-printed
//! with sorted keys so a diff in git is small, and it goes when it would be empty.
//!
//! A `sensitive` value the file holds and the person has not approved is never written over: the
//! write is refused ([`SettingsRefusal::AwaitingApproval`]) until they approve it or discard it
//! (back to the default, which removes it). Saving over it would drop what the repository holds
//! without the person seeing it, and approving it as a side effect would skip the approval.

use super::resolve::parse_file;
use super::{
    SettingSchema, SettingType, SettingsError, SettingsRefusal, canonical, host_format, value_hash,
};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The file's new text after setting `key` to `value` (`None`: back to its default), from its
/// text now (`None`: no file). `approved` maps a key to the hash of its approved value, as
/// [`super::resolve::resolve`] reads it. `Ok(None)`: the file is to be deleted (no override left).
///
/// Refused, nothing written: a key the manifest does not declare, a secret, a value that fails
/// its schema or brings an entry its `format` refuses ([`SettingsError::Invalid`]), a file that
/// is not a JSON object ([`SettingsRefusal::FileInvalid`]: the core does not repair a file the
/// person is editing), and a value over a `sensitive` one of the file waiting for approval
/// ([`SettingsRefusal::AwaitingApproval`]).
pub fn set_value(
    schemas: &BTreeMap<String, SettingSchema>,
    text: Option<&str>,
    key: &str,
    value: Option<Value>,
    approved: &BTreeMap<String, String>,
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
            .check_labeled(key, v)
            .map_err(SettingsError::Invalid)?;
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
    if let Some(v) = &value {
        refuse_over_waiting(schema, key, file.get(key), approved)?;
        host_format::check_saved(schema, key, v, file.get(key)).map_err(SettingsError::Invalid)?;
    }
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

/// Refuses a new value of `key` while the file's value `held` is `sensitive`, valid and not
/// approved: what the page shows as waiting for approval. An invalid one is shown as such, and
/// applies nowhere: a save may replace it.
fn refuse_over_waiting(
    schema: &SettingSchema,
    key: &str,
    held: Option<&Value>,
    approved: &BTreeMap<String, String>,
) -> Result<(), SettingsError> {
    let waiting = held.filter(|held| {
        schema.sensitive
            && schema.check(held).is_ok()
            && approved.get(key) != Some(&value_hash(held))
    });
    match waiting {
        None => Ok(()),
        Some(_) => Err(SettingsError::refused(
            SettingsRefusal::AwaitingApproval,
            format!(
                "{}: the settings file holds a value that waits for your approval. Approve it \
                 or discard it first; nothing was saved.",
                schema.label(key)
            ),
        )),
    }
}

/// `value` with sorted keys, two-space indented, ending in a newline. A failure is an error,
/// never an empty text, which would write a file without the person's overrides.
fn pretty(value: &Value) -> Result<String, SettingsError> {
    let mut text = serde_json::to_string_pretty(&canonical(value))
        .map_err(|e| SettingsError::Io(format!("the settings could not be written out: {e}")))?;
    text.push('\n');
    Ok(text)
}
