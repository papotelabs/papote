//! `"format": "host"`: a list of strings naming hosts, each read as the core's origin rules read
//! an entry of the Browser plugin's `allowedHosts` ([`host_entry`]): a host name or an IP address
//! (`[::1]`, or a bare IPv6 address), with an optional port from 0 to 65535, or `file:`. An entry
//! with a scheme, a path, a user, a query, a `*` or a space allows nothing there.
//!
//! Checked when a value is **saved** (the page, **Always allow** on a card), never when the file
//! is read: the rules leave out an entry they cannot read, so an entry saved before this check,
//! or typed in the file by hand, never makes the setting fail. A save keeps the entries the file
//! already holds for that key as they are, and refuses only an entry it brings.

use super::{SettingSchema, SettingType};
use crate::plugin::browser::origin::host_entry;
use serde_json::Value;

/// The `format` of a list of hosts.
pub const HOST_FORMAT: &str = "host";

/// `"format": "host"` only on a list of strings.
pub(super) fn check_keywords(schema: &SettingSchema) -> Result<(), String> {
    if schema.format.as_deref() != Some(HOST_FORMAT) {
        return Ok(());
    }
    let strings = schema.kind == SettingType::Array
        && schema
            .items
            .as_ref()
            .is_some_and(|i| i.kind == SettingType::String);
    match strings {
        true => Ok(()),
        false => Err("`\"format\": \"host\"` is for a list of strings".into()),
    }
}

/// Whether the `value` saved for `key` brings only entries the rules read as hosts; an entry
/// `before` (the file's value now) already holds is kept unchecked. The error is a sentence for
/// the person, naming the field and the entry. No-op for a setting of another format.
pub(super) fn check_saved(
    schema: &SettingSchema,
    key: &str,
    value: &Value,
    before: Option<&Value>,
) -> Result<(), String> {
    if schema.format.as_deref() != Some(HOST_FORMAT) {
        return Ok(());
    }
    let kept = before.and_then(Value::as_array);
    let new = |item: &&Value| !kept.is_some_and(|k| k.contains(item));
    let list = value.as_array().into_iter().flatten();
    for item in list.filter(new) {
        let Some(text) = item.as_str() else { continue };
        if host_entry(text).is_none() {
            return Err(format!(
                "{}: {text:?} is not a host. Write a host name or an address, with a port if \
                 needed (docs.rs, staging.example.com:8443, 127.0.0.2, [::1]), without a scheme \
                 or a path, or file: for local files.",
                schema.label(key)
            ));
        }
    }
    Ok(())
}
