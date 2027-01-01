//! The manifest's `settings`: a subset of JSON Schema, read strictly (wiki: Plugin manifest,
//! 8. Settings). Each entry is one [`SettingSchema`]; [`parse_all`] refuses the manifest when one
//! is malformed or its `default` fails its own schema, so a plugin can never start with a default
//! the core would refuse from the form.

use super::folder::{self, PathAccess, PathScope};
use super::is_setting_key;
use super::path_format::{self, PathMode};
use crate::plugin::permissions::Permissions;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// Longest `pattern`, in bytes.
const MAX_PATTERN: usize = 512;

/// The `type` of a setting: what the form draws and what a value must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum SettingType {
    /// A switch.
    Boolean,
    /// A whole number field.
    Integer,
    /// A number field.
    Number,
    /// A text field.
    String,
    /// A list; only lists of strings are drawn (a glob list with `format: "glob"`).
    Array,
    /// A declared secret: never stored in the settings file nor sent with the settings; the
    /// plugin reads it with `secret.read`. The key is the id of an entry of
    /// `permissions.secrets`.
    Secret,
}

/// One choice of a select written as `oneOf` (`{ "const": …, "title": … }`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingChoice {
    /// The value stored.
    #[serde(rename = "const")]
    #[ts(rename = "const", type = "unknown")]
    pub value: Value,
    /// Its label.
    pub title: String,
}

/// One entry of the manifest's `settings`, as the core checks it and the settings page draws it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SettingSchema {
    /// What a value is.
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub kind: SettingType,
    /// The field's label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// A line under the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    /// The value when the settings file has none; it always satisfies this schema. Absent: the
    /// setting has no value until one is set (never for a secret, which has no value here).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub default: Option<Value>,
    /// The only values allowed (a select).
    #[serde(default, rename = "enum", skip_serializing_if = "Option::is_none")]
    #[ts(optional, rename = "enum", type = "Array<unknown>")]
    pub allowed: Option<Vec<Value>>,
    /// The only values allowed, each with a label (a select).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub one_of: Option<Vec<SettingChoice>>,
    /// Smallest number allowed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub minimum: Option<f64>,
    /// Largest number allowed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub maximum: Option<f64>,
    /// A regular expression a string must contain a match of (JSON Schema's `pattern`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(as = "Option<String>", optional)]
    pub pattern: Option<Pattern>,
    /// For an array: the schema of each item (a boolean, number or string).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub items: Option<Box<SettingSchema>>,
    /// A hint for the form, as written (`glob` draws a glob list). `path` is checked: only on
    /// a string or a list of strings, whose values are paths relative to the workspace folder
    /// ([`super::path_format`]). `host`: only on a list of strings, each a host as the origin
    /// rules read it, checked when saved ([`super::host_format`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub format: Option<String>,
    /// With `format: "path"`: what the selector picks; absent means `any`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path_mode: Option<PathMode>,
    /// With `format: "path"` and `pathMode: "file"`: the extensions a value may have,
    /// lowercase, without the dot (`["json", "toml"]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path_extensions: Option<Vec<String>>,
    /// With `format: "path"`: where the value lies; absent means `workspace` (relative to the
    /// workspace folder, in the settings file). `absolute`: a folder of this computer, kept in
    /// Papote's own store and granted on a card ([`super::folder`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path_scope: Option<PathScope>,
    /// With `pathScope: "absolute"` (and required there): the grant saving it needs,
    /// `files.read` or `files.write` on the folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path_access: Option<PathAccess>,
    /// Shown after a number field and never converted: the value is in this unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit: Option<String>,
    /// Drawn under the collapsed **Advanced**.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub advanced: bool,
    /// A command or a path to run: a value read from the settings file is inert until the
    /// person approves it (row 168 of MVP scope); a value saved from the form needs none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub sensitive: bool,
}

/// A setting's `pattern`, compiled once as the manifest is read: values are checked against it
/// at every resolve, and an array's at each item. Written and compared as its text.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Pattern {
    source: String,
    regex: Regex,
}

impl Pattern {
    /// The pattern as the manifest writes it.
    pub fn as_str(&self) -> &str {
        &self.source
    }

    /// Whether `text` contains a match of the pattern.
    pub fn is_match(&self, text: &str) -> bool {
        self.regex.is_match(text)
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
    }
}

impl TryFrom<String> for Pattern {
    type Error = String;

    /// Refused past [`MAX_PATTERN`] bytes, or when it is not a regular expression the `regex`
    /// crate builds within its size limit.
    fn try_from(source: String) -> Result<Self, String> {
        if source.len() > MAX_PATTERN {
            return Err(format!("`pattern` is over {MAX_PATTERN} bytes"));
        }
        let regex = Regex::new(&source)
            .map_err(|e| format!("`pattern` is not a regular expression: {e}"))?;
        Ok(Self { source, regex })
    }
}

impl From<Pattern> for String {
    fn from(pattern: Pattern) -> Self {
        pattern.source
    }
}

/// Reads every entry of the manifest's `settings`, checking keys, schemas and defaults; a
/// `secret` must name a secret `permissions` declares. The error names the entry.
pub fn parse_all(
    raw: &BTreeMap<String, Value>,
    permissions: &Permissions,
) -> Result<BTreeMap<String, SettingSchema>, String> {
    let mut out = BTreeMap::new();
    for (key, value) in raw {
        let at = |e: String| format!("settings.{key}: {e}");
        if !is_setting_key(key) {
            return Err(at(
                "a key is a letter then letters, digits or `_`, at most 64, and not `disabled`"
                    .into(),
            ));
        }
        let schema: SettingSchema =
            serde_json::from_value(value.clone()).map_err(|e| at(e.to_string()))?;
        check_schema(&schema, false).map_err(at)?;
        if schema.kind == SettingType::Secret && !permissions.secrets.iter().any(|s| s.id == *key) {
            return Err(at(format!(
                "a secret setting must be the id of an entry of `permissions.secrets`, and {key:?} is none"
            )));
        }
        if let Some(default) = &schema.default {
            schema
                .check(default)
                .map_err(|e| at(format!("its default: {e}")))?;
            // Saved from the form, the default would be refused otherwise.
            super::host_format::check_saved(&schema, key, default, None)
                .map_err(|e| at(format!("its default: {e}")))?;
        }
        out.insert(key.clone(), schema);
    }
    Ok(out)
}

/// The keywords that fit `schema`'s type; `item` is true inside `items`.
fn check_schema(schema: &SettingSchema, item: bool) -> Result<(), String> {
    check_bounds(schema)?;
    if schema.pattern.is_some() && schema.kind != SettingType::String {
        return Err("`pattern` is for strings".into());
    }
    check_items(schema)?;
    check_values(schema, item)?;
    path_format::check_keywords(schema)?;
    super::host_format::check_keywords(schema)?;
    folder::check_keywords(schema, item)?;
    check_choices(schema)
}

/// `minimum` and `maximum`: only on numbers, and in order.
fn check_bounds(schema: &SettingSchema) -> Result<(), String> {
    let numeric = matches!(schema.kind, SettingType::Integer | SettingType::Number);
    if (schema.minimum.is_some() || schema.maximum.is_some()) && !numeric {
        return Err("`minimum` and `maximum` are for numbers".into());
    }
    match (schema.minimum, schema.maximum) {
        (Some(min), Some(max)) if min > max => Err("`minimum` is above `maximum`".into()),
        _ => Ok(()),
    }
}

/// `items`: required on an array and only there, of a plain type, checked as an item.
fn check_items(schema: &SettingSchema) -> Result<(), String> {
    use SettingType::*;
    match (schema.kind, &schema.items) {
        (Array, None) => Err("an array needs `items`".into()),
        (Array, Some(items)) if !matches!(items.kind, Boolean | Integer | Number | String) => {
            Err("`items` must be a boolean, integer, number or string".into())
        }
        (Array, Some(items)) => check_schema(items, true),
        (_, Some(_)) => Err("`items` is for arrays".into()),
        (_, None) => Ok(()),
    }
}

/// The value keywords: none on a secret (it is never stored), no `default`, `advanced` or
/// `sensitive` on an item, and one non-empty list of `enum` or `oneOf` at most.
fn check_values(schema: &SettingSchema, item: bool) -> Result<(), String> {
    if schema.kind == SettingType::Secret
        && (schema.default.is_some()
            || schema.allowed.is_some()
            || schema.one_of.is_some()
            || schema.sensitive)
    {
        return Err("a secret has no `default`, `enum`, `oneOf` or `sensitive`".into());
    }
    if item && (schema.default.is_some() || schema.advanced || schema.sensitive) {
        return Err("`items` takes no `default`, `advanced` or `sensitive`".into());
    }
    if schema.allowed.is_some() && schema.one_of.is_some() {
        return Err("`enum` and `oneOf` together".into());
    }
    if schema.allowed.as_ref().is_some_and(Vec::is_empty)
        || schema.one_of.as_ref().is_some_and(Vec::is_empty)
    {
        return Err("an empty `enum` or `oneOf`".into());
    }
    Ok(())
}

/// Each `enum` and `oneOf` value satisfies the rest of the schema (its type, range, pattern,
/// path rules): a choice the form offers is one the core takes when saved.
fn check_choices(schema: &SettingSchema) -> Result<(), String> {
    let allowed = schema.allowed.iter().flatten();
    let choices = schema.one_of.iter().flatten().map(|c| &c.value);
    let values: Vec<&Value> = allowed.chain(choices).collect();
    if values.is_empty() {
        return Ok(());
    }
    let rest = SettingSchema {
        allowed: None,
        one_of: None,
        ..schema.clone()
    };
    for value in values {
        rest.check(value)
            .map_err(|e| format!("the choice {value}: {e}"))?;
    }
    Ok(())
}

impl SettingSchema {
    /// Whether `value` satisfies this schema; the error says why not, for the page.
    pub fn check(&self, value: &Value) -> Result<(), String> {
        use SettingType::*;
        let fits = match self.kind {
            Boolean => value.is_boolean(),
            Integer => value.is_i64() || value.is_u64(),
            Number => value.is_number(),
            String => value.is_string(),
            Array => value.is_array(),
            Secret => return Err("a secret is never stored in the settings".into()),
        };
        if !fits {
            return Err(format!("not a {}", type_name(self.kind)));
        }
        if let Some(n) = value.as_f64() {
            if self.minimum.is_some_and(|m| n < m) {
                return Err(format!("below the minimum {}", show(self.minimum)));
            }
            if self.maximum.is_some_and(|m| n > m) {
                return Err(format!("above the maximum {}", show(self.maximum)));
            }
        }
        if let (Some(p), Some(s)) = (&self.pattern, value.as_str())
            && !p.regex.is_match(s)
        {
            return Err(format!("does not match the pattern {}", p.as_str()));
        }
        if let Some(allowed) = &self.allowed
            && !allowed.contains(value)
        {
            return Err("not one of the values allowed".into());
        }
        if let Some(choices) = &self.one_of
            && !choices.iter().any(|c| c.value == *value)
        {
            return Err("not one of the choices".into());
        }
        if let (Some(items), Some(list)) = (&self.items, value.as_array()) {
            for (i, item) in list.iter().enumerate() {
                items.check(item).map_err(|e| format!("item {i}: {e}"))?;
            }
        }
        path_format::check_value(self, value)
    }
}

fn type_name(kind: SettingType) -> &'static str {
    match kind {
        SettingType::Boolean => "boolean",
        SettingType::Integer => "whole number",
        SettingType::Number => "number",
        SettingType::String => "string",
        SettingType::Array => "list",
        SettingType::Secret => "secret",
    }
}

fn show(n: Option<f64>) -> String {
    n.map(|n| n.to_string()).unwrap_or_default()
}
