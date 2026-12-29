//! The shapes of a QA run and a finding, as JSON objects, and the checks on what an agent sends.
//!
//! A run and a finding stay `serde_json` objects, so keys a newer version wrote are written back
//! as they were. Every text is checked for its length (in characters) before it is kept.

use papote_plugin_sdk::Args;
use serde_json::{Map, Value, json};

/// What a finding is about.
pub const KINDS: [&str; 3] = ["bug", "spec", "ui"];
/// How much a finding matters.
pub const SEVERITIES: [&str; 3] = ["high", "medium", "low"];
/// Where a finding stands.
pub const FINDING_STATES: [&str; 4] = ["new", "fixing", "fixed", "ignored"];
/// Where a run stands.
pub const RUN_STATES: [&str; 5] = ["pending", "running", "done", "stopped", "failed"];
/// What a piece of evidence is.
pub const EVIDENCE_KINDS: [&str; 3] = ["screenshot", "video", "log"];

const MAX_TITLE: usize = 200;
const MAX_TEXT: usize = 4000;
const MAX_STEPS: usize = 50;
const MAX_EVIDENCE: usize = 20;
const MAX_FILES: usize = 20;

/// The text of `key` in an object, or "".
pub fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A finding's fingerprint: its kind, a colon and its title in lower case with its white space
/// collapsed, so the same problem found twice is the same finding.
pub fn fingerprint(kind: &str, title: &str) -> String {
    let words: Vec<&str> = title.split_whitespace().collect();
    format!("{kind}:{}", words.join(" ").to_lowercase())
}

/// Whether `id` is a run id: `r`, the start time in digits, a short suffix of `0-9a-z`. Only such
/// an id is ever made a folder's name.
pub fn check_run_id(id: &str) -> Result<(), String> {
    let rest = id.strip_prefix('r').unwrap_or_default();
    let fine = id.len() <= 40
        && rest.starts_with(|c: char| c.is_ascii_digit())
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase());
    if fine {
        Ok(())
    } else {
        Err(format!(
            "{id:?} is not a run id (begin_run gives one, like r1766300000000ab12)."
        ))
    }
}

/// Refuses an evidence path that is not relative to `.papote/qa/` or leaves it.
pub fn check_evidence_path(path: &str) -> Result<(), String> {
    let wrong = |why: &str| Err(format!("The evidence path {path:?} {why}."));
    if path.is_empty() {
        return wrong("is empty");
    }
    if path.starts_with('/') || path.starts_with('\\') || path.contains(':') {
        return wrong("is absolute: give it relative to .papote/qa/");
    }
    if path.contains('\\') || path.contains('\0') {
        return wrong("holds a backslash or a NUL: write it with `/`");
    }
    if path
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return wrong("has an empty, `.` or `..` part: it must stay inside .papote/qa/");
    }
    Ok(())
}

fn limited<'a>(key: &str, text: &'a str, max: usize) -> Result<&'a str, String> {
    if text.chars().count() > max {
        Err(format!("{key} is longer than {max} characters"))
    } else {
        Ok(text)
    }
}

fn one_of<'a>(a: &Args<'a>, key: &str, allowed: &[&str]) -> Result<&'a str, String> {
    let value = a.string(key)?;
    if allowed.contains(&value) {
        Ok(value)
    } else {
        Err(format!("{key} must be one of {}", allowed.join(", ")))
    }
}

fn short<'a>(a: &Args<'a>, key: &str, max: usize) -> Result<Option<&'a str>, String> {
    a.opt_string(key)?
        .map(|s| limited(key, s.trim(), max))
        .transpose()
}

/// A new `pending` run `id` of scenario `scenario` (named `name` now, the file may go), created at
/// `started_at`: the tab made it, the agent has not begun it.
pub fn pending_run(id: &str, started_at: u64, scenario: &str, name: &str) -> Value {
    json!({
        "id": id,
        "scenario": scenario,
        "scenarioName": name,
        "startedAt": started_at,
        "state": "pending",
        "findingIds": [],
    })
}

/// The args of `begin_run`, checked.
#[derive(Debug, PartialEq)]
pub struct Begin {
    /// The pending run to begin.
    pub run_id: Option<String>,
    /// The scenario to create a run of and begin it, when there is no `run_id`.
    pub scenario: Option<String>,
    pub branch: String,
    pub to_commit: Option<String>,
    pub target: Option<String>,
}

impl Begin {
    /// Checks `begin_run`'s args: `runId` or `scenario` (one of them), `branch`, and the optional
    /// `toCommit` and `target`.
    pub fn from_args(args: &Value) -> Result<Begin, String> {
        let a = Args::new(args);
        a.only(&["runId", "scenario", "branch", "toCommit", "target"])?;
        let given = |key: &str| short(&a, key, 200).map(|s| s.filter(|s| !s.is_empty()));
        let (run_id, scenario) = (given("runId")?, given("scenario")?);
        if run_id.is_some() == scenario.is_some() {
            return Err(
                "give runId (the pending run you were told) or scenario (to create a run of it and begin it), one of them"
                    .into(),
            );
        }
        Ok(Begin {
            run_id: run_id.map(str::to_owned),
            scenario: scenario.map(str::to_owned),
            branch: given("branch")?.ok_or("branch is required")?.to_owned(),
            to_commit: short(&a, "toCommit", 200)?
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            target: short(&a, "target", 500)?
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        })
    }

    /// Turns the pending `run` into a running one.
    pub fn apply(&self, run: &mut Value) {
        run["state"] = json!("running");
        run["branch"] = json!(self.branch);
        if let Some(commit) = &self.to_commit {
            run["toCommit"] = json!(commit);
        }
        if let Some(target) = &self.target {
            run["target"] = json!(target);
        }
    }
}

fn read_steps(a: &Args<'_>) -> Result<Vec<String>, String> {
    let list = match a.get("steps") {
        None => return Err("steps is required".into()),
        Some(v) => v.as_array().ok_or("steps must be a list of texts")?,
    };
    if list.len() > MAX_STEPS {
        return Err(format!("steps holds more than {MAX_STEPS} entries"));
    }
    list.iter()
        .map(|s| {
            let text = s.as_str().ok_or("steps must be a list of texts")?;
            limited("a step", text.trim(), 500).map(str::to_owned)
        })
        .collect()
}

fn read_evidence(a: &Args<'_>) -> Result<Vec<Value>, String> {
    let Some(value) = a.get("evidence") else {
        return Ok(Vec::new());
    };
    let list = value.as_array().ok_or("evidence must be a list")?;
    if list.len() > MAX_EVIDENCE {
        return Err(format!("evidence holds more than {MAX_EVIDENCE} entries"));
    }
    list.iter().map(read_one_evidence).collect()
}

/// The source files a finding points at: up to [`MAX_FILES`] relative paths, kept as given.
fn read_files(a: &Args<'_>) -> Result<Option<Vec<String>>, String> {
    let Some(value) = a.get("files") else {
        return Ok(None);
    };
    let list = value.as_array().ok_or("files must be a list of paths")?;
    if list.len() > MAX_FILES {
        return Err(format!("files holds more than {MAX_FILES} entries"));
    }
    list.iter()
        .map(|v| {
            let path = v.as_str().ok_or("files must be a list of paths")?.trim();
            check_file_path(path)?;
            Ok(path.to_owned())
        })
        .collect::<Result<Vec<_>, String>>()
        .map(Some)
}

/// Refuses a source file path that is empty, too long, absolute or has a `..` part.
pub fn check_file_path(path: &str) -> Result<(), String> {
    let wrong = |why: &str| Err(format!("The file path {path:?} {why}."));
    if path.is_empty() || path.chars().count() > 300 {
        return wrong("must be 1 to 300 characters");
    }
    let bytes = path.as_bytes();
    if path.starts_with('/') || path.starts_with('\\') || bytes.get(1) == Some(&b':') {
        return wrong("is absolute: give it relative to the workspace");
    }
    if path.split(['/', '\\']).any(|s| s == "..") || path.contains('\0') {
        return wrong("has a `..` part or a NUL: it must stay inside the workspace");
    }
    Ok(())
}

fn read_one_evidence(item: &Value) -> Result<Value, String> {
    let a = Args::new(item);
    a.object()
        .map_err(|_| "each evidence must be an object".to_owned())?;
    a.only_for(&["kind", "path", "caption", "text"], "an evidence")?;
    let mut out = Map::new();
    let kind = a.string("kind")?;
    if !EVIDENCE_KINDS.contains(&kind) {
        return Err(format!(
            "an evidence's kind must be one of {}",
            EVIDENCE_KINDS.join(", ")
        ));
    }
    out.insert("kind".into(), json!(kind));
    if let Some(path) = a.opt_string("path")? {
        check_evidence_path(path)?;
        out.insert("path".into(), json!(path));
    }
    if let Some(caption) = short(&a, "caption", 300)? {
        out.insert("caption".into(), json!(caption));
    }
    if let Some(text) = a.opt_string("text")? {
        out.insert("text".into(), json!(limited("text", text, 20_000)?));
    }
    Ok(Value::Object(out))
}

/// The args of `add_finding`, checked, as a new finding `id` of run `run_id`.
pub fn new_finding(id: &str, run_id: &str, created_at: u64, args: &Value) -> Result<Value, String> {
    let a = Args::new(args);
    a.only(&[
        "runId", "kind", "severity", "title", "expected", "actual", "steps", "specPage",
        "evidence", "files",
    ])?;
    let kind = one_of(&a, "kind", &KINDS)?;
    let severity = one_of(&a, "severity", &SEVERITIES)?;
    let title = limited("title", a.string("title")?.trim(), MAX_TITLE)?;
    if title.is_empty() {
        return Err("title is empty".into());
    }
    let expected = limited("expected", a.string("expected")?.trim(), MAX_TEXT)?;
    let actual = limited("actual", a.string("actual")?.trim(), MAX_TEXT)?;
    let mut finding = Map::new();
    finding.insert("id".into(), json!(id));
    finding.insert("runId".into(), json!(run_id));
    finding.insert("kind".into(), json!(kind));
    finding.insert("severity".into(), json!(severity));
    finding.insert("title".into(), json!(title));
    finding.insert("expected".into(), json!(expected));
    finding.insert("actual".into(), json!(actual));
    finding.insert("steps".into(), json!(read_steps(&a)?));
    if let Some(page) = short(&a, "specPage", 300)?.filter(|s| !s.is_empty()) {
        finding.insert("specPage".into(), json!(page));
    }
    finding.insert("evidence".into(), json!(read_evidence(&a)?));
    if let Some(files) = read_files(&a)? {
        finding.insert("files".into(), json!(files));
    }
    finding.insert("state".into(), json!("new"));
    finding.insert("fingerprint".into(), json!(fingerprint(kind, title)));
    finding.insert("createdAt".into(), json!(created_at));
    Ok(Value::Object(finding))
}

/// The `conversation` argument, `{ id, title }`, checked, as the value stored.
pub fn conversation(a: &Args<'_>) -> Result<Value, String> {
    let given = a.get("conversation").ok_or("conversation is required")?;
    let c = Args::new(given);
    c.object()
        .map_err(|_| "conversation must be { id, title }")?;
    c.only_for(&["id", "title"], "a conversation")?;
    let (id, title) = (c.string("id")?.trim(), c.string("title")?.trim());
    if id.is_empty() || id.chars().count() > 200 || title.chars().count() > 300 {
        return Err(
            "conversation needs an id (up to 200 characters) and a title (up to 300)".into(),
        );
    }
    Ok(json!({ "id": id, "title": title }))
}

/// Whether a stored value is shaped as the plugin needs to read it: `shown` names the file.
pub fn check_stored(
    value: &Value,
    shown: &str,
    what: &str,
    strings: &[&str],
    states: &[&str],
) -> Result<(), String> {
    let wrong = |why: String| Err(format!("{shown}: {what} {why}."));
    if !value.is_object() {
        return wrong("is not an object".into());
    }
    if let Some(key) = strings.iter().find(|k| {
        value
            .get(**k)
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
    }) {
        return wrong(format!("has no {key}"));
    }
    if !states.is_empty() && !states.contains(&str_of(value, "state")) {
        return wrong(format!("has the state {:?}", str_of(value, "state")));
    }
    Ok(())
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
