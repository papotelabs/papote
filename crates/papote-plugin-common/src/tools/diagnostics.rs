//! The `diagnostics` tool: what the server published, for the workspace or one file, with the
//! counts of errors and warnings.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Session};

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
        files.push(json!({ "path": path, "items": items }));
    }
    let mut answer =
        json!({ "errors": errors, "warnings": warnings, "files": files, "busy": session.busy() });
    if session.busy() {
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
