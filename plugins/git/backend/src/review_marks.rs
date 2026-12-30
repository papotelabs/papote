//! The Review panel's marks (see `review.rs`): the content identity of each file on the head side,
//! and the record of the marks kept in `.git/papote-review.json`.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::compare;
use crate::git::{Git, WORKSPACE};
use crate::review::{RECORD, Target};

// ---- content identities ----

/// A path as `git hash-object --stdin-paths` reads it: C-style quoted when it holds a quote or a
/// backslash (a leading quote would otherwise be read as quoting syntax).
pub(crate) fn stdin_path(path: &str) -> String {
    if path.contains('"') || path.contains('\\') { format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\"")) } else { path.to_owned() }
}

/// The identity of each of `paths` on the head side: the blob id of `<head>:<path>`, or of the
/// working file's content; `deleted` when the side lacks the file, `other` for a folder or
/// submodule, `unreadable` for a path git cannot be asked about.
pub(crate) fn identities(git: &mut Git, target: &Target, paths: &[&str]) -> Result<HashMap<String, String>, String> {
    let mut ids = HashMap::new();
    let mut asked: Vec<&str> = Vec::new();
    let mut stdin = String::new();
    let cwd = git.cwd.clone();
    for path in paths {
        if compare::one_line(path).is_err() {
            ids.insert((*path).to_owned(), "unreadable".to_owned());
            continue;
        }
        match &target.head {
            Some(head) => stdin.push_str(&format!("{head}:{path}\n")),
            None => {
                let file = format!("{cwd}/{path}");
                if !git.host().exists(&file) {
                    ids.insert((*path).to_owned(), "deleted".to_owned());
                    continue;
                }
                if git.host().file_size(&file).is_none() {
                    ids.insert((*path).to_owned(), "other".to_owned());
                    continue;
                }
                stdin.push_str(&format!("{}\n", stdin_path(path)));
            }
        }
        asked.push(path);
    }
    if asked.is_empty() {
        return Ok(ids);
    }
    let args: &[&str] = if target.head.is_some() { &["cat-file", "--batch-check=%(objectname)"] } else { &["hash-object", "--stdin-paths"] };
    let out = git.ok_with(args, Some(stdin.as_bytes()))?;
    let text = String::from_utf8_lossy(&out);
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != asked.len() {
        return Err(format!("git answered {} identities for {} files", lines.len(), asked.len()));
    }
    for (path, line) in asked.iter().zip(lines) {
        let id = if line.ends_with(" missing") { "deleted" } else { line.trim() };
        ids.insert((*path).to_owned(), id.to_owned());
    }
    Ok(ids)
}

// ---- the marks ----

fn record_path() -> String {
    format!("{WORKSPACE}/{RECORD}")
}

/// The marks' file, as far as it is well formed: `{ version, reviews: { key: { files: { path:
/// { id, at } } } } }`. A file that cannot be read reads as no mark: for showing a review only.
pub(crate) fn read_record(git: &Git) -> Value {
    read_checked(git).unwrap_or_else(|_| kept(&Value::Null))
}

/// [`read_record`], but Err when the file is there and cannot be read, is not JSON, or is not an
/// object with an object of `reviews`: listing it as "nothing started" would be false, and a mark
/// written over it would lose every mark it holds. Only a file that is not there at all is empty.
pub(crate) fn read_checked(git: &Git) -> Result<Value, String> {
    let path = record_path();
    let Some(bytes) = git.host().read(&path) else {
        // `read` is None for any error: only a missing file is a first one.
        return if git.host().exists(&path) { Err(format!("{RECORD} could not be read")) } else { Ok(kept(&Value::Null)) };
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(raw) if raw.is_object() && (raw.get("reviews").is_none() || raw["reviews"].is_object()) => Ok(kept(&raw)),
        _ => Err(format!("{RECORD} is not the marks' JSON object")),
    }
}

/// The well formed part of the marks' file `raw`.
fn kept(raw: &Value) -> Value {
    let mut reviews = serde_json::Map::new();
    for (key, review) in raw["reviews"].as_object().into_iter().flatten() {
        if let Some(files) = review["files"].as_object() {
            reviews.insert(key.clone(), json!({ "files": files }));
        }
    }
    json!({ "version": 1, "reviews": reviews })
}

pub(crate) fn write_record(git: &Git, record: &Value) -> Result<(), String> {
    // `put` creates folders: never make a `.git` where there is none.
    if !git.host().exists(&format!("{WORKSPACE}/.git")) {
        return Err("the repository's .git folder is not in the workspace folder: the marks cannot be kept".to_owned());
    }
    let bytes = serde_json::to_vec(record).map_err(|e| e.to_string())?;
    git.host().put(&record_path(), &bytes)
}

/// `unreviewed`, `reviewed` or `modified` for a file whose current identity is `id`.
pub fn review_state(entry: Option<&Value>, id: &str) -> &'static str {
    match entry.and_then(|e| e["id"].as_str()) {
        None => "unreviewed",
        Some(stored) if stored == id => "reviewed",
        Some(_) => "modified",
    }
}

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
