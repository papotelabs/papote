//! `"format": "path"`: a setting that names a path in the workspace folder (wiki: Plugin
//! manifest › 8. Settings, File selector › The first plugin use: plugin settings).
//!
//! Only on a `string`, or an `array` of strings. The value is **relative to the workspace
//! folder**, `/`-separated, with no `..`, so its text never names a place outside the
//! workspace. The check is **lexical**, as the rest of the schema: it reads no file, so it
//! cannot see that a part of the path is a link. A cloned repository can bring a link
//! (`link -> C:\Users\…`), and `link/secret.txt` passes here. Following links is the file
//! layer's job: a wasm plugin opens files through `wasi:filesystem` (wasmtime-wasi, over
//! `cap-std`), which resolves a path inside the opened folder only; a process plugin opens the
//! path as its operating system does, links followed.

use super::schema::{SettingSchema, SettingType};
use crate::plugin::names::check_relative_path;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The `format` that makes a setting a path.
pub const PATH_FORMAT: &str = "path";
/// Longest path value, in bytes (as `fs.list`'s path).
pub const MAX_PATH: usize = 4096;
/// Most entries of `pathExtensions`.
pub const MAX_EXTENSIONS: usize = 20;
/// Longest entry of `pathExtensions`, in characters.
pub const MAX_EXTENSION: usize = 16;

/// What a `path` setting picks (`pathMode`): drawn as the selector's `mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PathMode {
    /// A file.
    File,
    /// A folder.
    Folder,
    /// Either (the default).
    #[default]
    Any,
}

/// The `path` keywords that fit `schema`: `format: "path"` only on a string or a list of
/// strings, `pathMode` and `pathExtensions` only with it, `pathExtensions` only for files,
/// each lowercase letters and digits without the dot.
pub(super) fn check_keywords(schema: &SettingSchema) -> Result<(), String> {
    let is_path = schema.format.as_deref() == Some(PATH_FORMAT);
    if !is_path {
        if schema.path_mode.is_some() || schema.path_extensions.is_some() {
            return Err("`pathMode` and `pathExtensions` need `\"format\": \"path\"`".into());
        }
        return Ok(());
    }
    if !holds_strings(schema) {
        return Err("`\"format\": \"path\"` is for a string or a list of strings".into());
    }
    match &schema.path_extensions {
        Some(exts) => check_extensions(schema.path_mode, exts),
        None => Ok(()),
    }
}

/// Whether `schema` is a string or a list of strings.
fn holds_strings(schema: &SettingSchema) -> bool {
    match schema.kind {
        SettingType::String => true,
        SettingType::Array => schema
            .items
            .as_ref()
            .is_some_and(|i| i.kind == SettingType::String),
        _ => false,
    }
}

/// `pathExtensions`: only for files, 1 to [`MAX_EXTENSIONS`] entries, each lowercase letters
/// and digits without the dot, at most [`MAX_EXTENSION`].
fn check_extensions(mode: Option<PathMode>, exts: &[String]) -> Result<(), String> {
    if mode != Some(PathMode::File) {
        return Err("`pathExtensions` needs `\"pathMode\": \"file\"`".into());
    }
    if exts.is_empty() || exts.len() > MAX_EXTENSIONS {
        return Err(format!(
            "`pathExtensions` holds 1 to {MAX_EXTENSIONS} entries"
        ));
    }
    let fine = |e: &String| {
        !e.is_empty()
            && e.chars().count() <= MAX_EXTENSION
            && e.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    };
    match exts.iter().find(|e| !fine(e)) {
        Some(bad) => Err(format!(
            "`pathExtensions` entry {bad:?}: lowercase letters and digits, without the dot, \
             at most {MAX_EXTENSION}"
        )),
        None => Ok(()),
    }
}

/// Whether `value` (already of the schema's type) holds acceptable paths: each relative to the
/// workspace folder, `/`-separated, without `.` or `..` segments, a folder optionally ending in
/// `/`, and with one of `pathExtensions` when given; for `"pathScope": "absolute"`, an absolute
/// folder of this OS ([`super::folder::check_absolute`]). No-op for a setting that is not a path.
pub(super) fn check_value(schema: &SettingSchema, value: &Value) -> Result<(), String> {
    if schema.format.as_deref() != Some(PATH_FORMAT) {
        return Ok(());
    }
    if super::folder::is_absolute(schema) {
        // One string (the keywords allow nothing else): an absolute folder of this computer.
        return match value.as_str() {
            Some(s) => {
                super::folder::check_absolute(s, crate::plugin::permissions::HostOs::current())
            }
            None => Ok(()),
        };
    }
    match value {
        Value::String(s) => check_path(schema, s),
        Value::Array(list) => list.iter().enumerate().try_for_each(|(i, item)| {
            item.as_str()
                .map_or(Ok(()), |s| check_path(schema, s))
                .map_err(|e| format!("item {i}: {e}"))
        }),
        _ => Ok(()),
    }
}

fn check_path(schema: &SettingSchema, path: &str) -> Result<(), String> {
    if path.len() > MAX_PATH {
        return Err(format!("a path over {MAX_PATH} bytes"));
    }
    if path.chars().any(char::is_control) {
        return Err("a path with a control character".into());
    }
    let inner = path.strip_suffix('/').unwrap_or(path);
    if check_relative_path(inner).is_err() || inner.starts_with("./") {
        return Err(format!(
            "{path:?} must be relative to the workspace folder, '/'-separated, without '..' \
             (an absolute path is refused)"
        ));
    }
    if let Some(exts) = &schema.path_extensions {
        let ext = inner
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty() && !stem.ends_with('/'))
            .map(|(_, ext)| ext.to_lowercase());
        if path.ends_with('/') || !ext.is_some_and(|e| exts.contains(&e)) {
            return Err(format!("{path:?} is not a {} file", exts.join(", ")));
        }
    }
    Ok(())
}
