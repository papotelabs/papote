//! The `diagnostics` tool: what the server published, for the workspace or one file, with the
//! counts of errors and warnings.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Readiness, Session};

/// The most diagnostics one answer lists, errors first: a server that checks the whole workspace
/// (rust-analyzer running `cargo check`) publishes thousands, past the agent's tokens and the
/// 4 MiB answer. The counts stay the whole list's.
pub const MAX_DIAGNOSTICS: usize = 200;

/// LSP's severity, by number.
pub fn severity_name(severity: Option<u64>) -> &'static str {
    match severity {
        Some(1) => "error",
        Some(2) => "warning",
        Some(3) => "info",
        Some(4) => "hint",
        _ => "error",
    }
}

/// One diagnostic for the agent: 1-based lines.
fn diagnostic<S: Server>(item: &Value) -> Value {
    let at = |pointer: &str| item.pointer(pointer).and_then(Value::as_u64).unwrap_or(0);
    let mut answer = json!({
        "line": at("/range/start/line").saturating_add(1),
        "col": at("/range/start/character"),
        "endLine": at("/range/end/line").saturating_add(1),
        "endCol": at("/range/end/character"),
        "severity": severity_name(item.get("severity").and_then(Value::as_u64)),
        "message": item.get("message").and_then(Value::as_str).unwrap_or_default(),
    });
    if let Some(source) = item.get("source").and_then(Value::as_str) {
        answer["source"] = json!(source);
    }
    if let Some(code) = S::code_of(item) {
        answer["code"] = json!(code);
    }
    answer
}

/// The file the agent asked about, told to the server and given a moment to be analysed; or
/// none, for the whole workspace.
fn only_file<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    args: &Args<'_>,
) -> Result<Option<String>, Failure> {
    let Some(path) = args.opt_string("path").map_err(Failure::Error)? else {
        session.pump(0);
        return Ok(None);
    };
    let path = S::tool_path(path).map_err(Failure::Error)?;
    session.sync(host, &path)?;
    // A file just opened is analysed in a moment: give it that moment.
    session.pump(1500);
    Ok(Some(path))
}

fn count(items: &[Value], severity: &str) -> usize {
    items
        .iter()
        .filter(|item| item["severity"] == severity)
        .count()
}

pub(super) fn diagnostics<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    args: &Args<'_>,
) -> Result<Value, Failure> {
    let only = only_file(session, host, args)?;
    let mut files = Vec::new();
    let (mut errors, mut warnings) = (0, 0);
    for (uri, items) in session.diagnostics() {
        let (path, external) = paths::place(session.root(), uri);
        if external || only.as_ref().is_some_and(|only| *only != path) {
            continue;
        }
        let items: Vec<Value> = items.iter().map(diagnostic::<S>).collect();
        errors += count(&items, "error");
        warnings += count(&items, "warning");
        files.push((path, items));
    }
    let (files, total) = capped(files);
    let mut answer =
        json!({ "errors": errors, "warnings": warnings, "files": files, "busy": session.busy() });
    if let Some(total) = total {
        answer["truncated"] = json!(format!(
            "the first {MAX_DIAGNOSTICS} of {total} diagnostics are listed, errors first: give a \
             path for one file's whole list"
        ));
    }
    if let Readiness::Loading(what) = session.readiness() {
        answer["note"] = json!(format!(
            "{} is {what}: the list may be incomplete. Call again in a few seconds.",
            S::NAME
        ));
    } else if session.busy() {
        answer["note"] = json!(format!(
            "{} is still {}: the list may be incomplete. Call again in a few seconds.",
            S::NAME,
            S::BUSY
        ));
    } else if let Some(note) = S::diagnostics_note(only.is_some()) {
        answer["note"] = json!(note);
    }
    Ok(answer)
}

/// Adds to `kept` the (file, item) positions whose item has rank `wanted`, until it holds
/// [`MAX_DIAGNOSTICS`].
fn keep_ranked(
    files: &[(String, Vec<Value>)],
    wanted: u8,
    rank: impl Fn(&Value) -> u8,
    kept: &mut std::collections::BTreeSet<(usize, usize)>,
) {
    let positions = files.iter().enumerate().flat_map(|(f, (_, items))| {
        items
            .iter()
            .enumerate()
            .map(move |(i, item)| ((f, i), item))
    });
    for (position, item) in positions {
        if kept.len() < MAX_DIAGNOSTICS && rank(item) == wanted {
            kept.insert(position);
        }
    }
}

/// `files` (each a path and its items) as the answer lists them: at most [`MAX_DIAGNOSTICS`]
/// items, errors first, then warnings, then the rest, each file's in their order, a file left
/// with none left out; and the whole count when some were cut.
fn capped(files: Vec<(String, Vec<Value>)>) -> (Vec<Value>, Option<usize>) {
    let total: usize = files.iter().map(|(_, items)| items.len()).sum();
    let rank = |item: &Value| match item["severity"].as_str() {
        Some("error") => 0,
        Some("warning") => 1,
        _ => 2,
    };
    let mut kept = std::collections::BTreeSet::new();
    if total > MAX_DIAGNOSTICS {
        for wanted in 0..3 {
            keep_ranked(&files, wanted, rank, &mut kept);
        }
    }
    let cut = total > MAX_DIAGNOSTICS;
    let files = files
        .into_iter()
        .enumerate()
        .filter_map(|(f, (path, items))| {
            let items: Vec<Value> = items
                .into_iter()
                .enumerate()
                .filter(|(i, _)| !cut || kept.contains(&(f, *i)))
                .map(|(_, item)| item)
                .collect();
            (!cut || !items.is_empty()).then(|| json!({ "path": path, "items": items }))
        })
        .collect();
    (files, cut.then_some(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_keeps_the_errors_first_and_says_how_many_there_were() {
        let item = |severity: &str| json!({ "severity": severity });
        let files = vec![
            ("a".to_owned(), vec![item("warning"); 300]),
            ("b".to_owned(), vec![item("error"); 150]),
            ("c".to_owned(), vec![item("hint"); 10]),
        ];
        let (files, total) = capped(files);
        assert_eq!(total, Some(460));
        assert_eq!(files.len(), 2, "c, left with none, is left out");
        assert_eq!(files[0]["items"].as_array().map(Vec::len), Some(50));
        assert_eq!(files[1]["path"], "b");
        assert_eq!(files[1]["items"].as_array().map(Vec::len), Some(150));
        // A short list is answered whole, an empty file included.
        let (files, total) = capped(vec![("a".to_owned(), Vec::new())]);
        assert_eq!((files.len(), total), (1, None));
    }
}
