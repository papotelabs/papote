//! The demo's contribution to Files' editor (wiki: Code editor widget › Extension points): every
//! line with `TODO` gets a diagnostic (`files.editor.diagnostics`) and a gutter marker
//! (`files.editor.gutter`). Files calls these through the core's `slot.call`; the demo never
//! talks to Files itself. Its entries say `"live": true`, so it is given the text being typed
//! (`args.text`, at `args.rev`) as well as asked about the saved file, which it then reads from
//! the workspace folder it may read.
//!
//! The handler gets `{ workspace, slot, args }`, `args` being Files' `{ path, language, version?,
//! base?, rev?, position?, text? }`, and answers `{ items, rev? }`: the `rev` it was sent, so the
//! editor can drop an answer for text that has moved on.

use papote_plugin_sdk::RpcError;
use serde_json::{Value, json};
use std::path::{Component, Path};

/// The word looked for.
const WORD: &str = "TODO";
/// A file larger than this is not read: a demo has no need to scan a huge file.
const MAX_BYTES: u64 = 1024 * 1024;
/// Items at most in one answer.
const MAX_ITEMS: usize = 200;
/// The longest message, in characters.
const MAX_MESSAGE: usize = 120;

/// A `TODO` found: its line (1-based), its column in UTF-16 units (as the editor counts) and
/// what follows it on the line.
#[derive(Debug, PartialEq)]
pub struct Todo {
    pub line: usize,
    pub col: usize,
    pub note: String,
}

/// The first `TODO` of each line of `text`, at most [`MAX_ITEMS`].
pub fn find(text: &str) -> Vec<Todo> {
    text.split('\n')
        .enumerate()
        .filter_map(|(i, line)| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let at = line.find(WORD)?;
            let rest = line[at + WORD.len()..].trim_start_matches([':', ' ', '(', ')']).trim();
            Some(Todo {
                line: i + 1,
                col: line[..at].encode_utf16().count(),
                note: rest.chars().take(MAX_MESSAGE).collect(),
            })
        })
        .take(MAX_ITEMS)
        .collect()
}

/// The handler `todos`, for both slots: the items of the slot it is called for. Wrong arguments
/// are `invalid_params`; a file that is there but cannot be read is `failed`.
pub fn handle(params: &Value, workspace: &Path) -> Result<Value, RpcError> {
    let bad = RpcError::invalid_params;
    let slot = params["slot"].as_str().ok_or_else(|| bad("slot is required"))?;
    let args = &params["args"];
    let text = match args.get("text") {
        Some(t) => t.as_str().ok_or_else(|| bad("text must be a string"))?.to_owned(),
        None => read(workspace, args["path"].as_str().ok_or_else(|| bad("path is required"))?)?,
    };
    let todos = find(&text);
    let items: Vec<Value> = match slot {
        "files.editor.diagnostics" => todos.iter().map(diagnostic).collect(),
        "files.editor.gutter" => todos.iter().map(marker).collect(),
        other => return Err(RpcError::invalid_params(format!("the demo does not fill {other}"))),
    };
    let mut answer = json!({ "items": items });
    if let Some(rev) = args.get("rev").and_then(Value::as_u64) {
        answer["rev"] = json!(rev);
    }
    Ok(answer)
}

fn title(t: &Todo) -> String {
    if t.note.is_empty() { WORD.to_owned() } else { format!("{WORD}: {}", t.note) }
}

fn diagnostic(t: &Todo) -> Value {
    json!({
        "from": { "line": t.line, "col": t.col },
        "to": { "line": t.line, "col": t.col + WORD.len() },
        "severity": "info",
        "message": title(t),
        "source": "demo",
        "code": "todo",
    })
}

fn marker(t: &Todo) -> Value {
    json!({ "line": t.line, "icon": "square-check", "tone": "primary", "title": title(t) })
}

/// The saved file, read from the workspace folder: `path` must stay inside it.
fn read(workspace: &Path, path: &str) -> Result<String, RpcError> {
    let rel = Path::new(path);
    // `\` is no separator on wasm32-wasip2, where `src\..\x` is one component: refuse it everywhere.
    if path.is_empty() || path.contains('\\') || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(RpcError::invalid_params(format!("{path} is not a path inside the workspace")));
    }
    let abs = workspace.join(rel);
    // A file deleted or not yet on disk has no TODO: an empty text, not an error.
    let failed = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Ok(String::new())
        } else {
            Err(RpcError::failed(format!("{path}: {e}")))
        }
    };
    let size = match std::fs::metadata(&abs) {
        Ok(m) => m.len(),
        Err(e) => return failed(e),
    };
    if size > MAX_BYTES {
        return Ok(String::new());
    }
    match std::fs::read(&abs) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) => failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::temp_dir;

    #[test]
    fn finds_the_first_todo_of_each_line_in_utf16_columns() {
        let found = find("fn a() {}\n// TODO: tidy up\r\n\"é😀\" TODO(x) TODO again\nTODO");
        assert_eq!(
            found,
            [
                Todo {
                    line: 2,
                    col: 3,
                    note: "tidy up".into()
                },
                Todo {
                    line: 3,
                    col: 6,
                    note: "x) TODO again".into()
                },
                Todo {
                    line: 4,
                    col: 0,
                    note: String::new()
                },
            ]
        );
        assert!(find("todo is not TODo").is_empty());
    }

    #[test]
    fn answers_diagnostics_and_markers_for_the_live_text_with_its_rev() {
        let params = json!({ "workspace": "dev", "slot": "files.editor.diagnostics", "args": { "path": "a.rs", "rev": 7, "text": "x\n  TODO: y" } });
        let answer = handle(&params, Path::new("/nowhere")).unwrap();
        assert_eq!(answer["rev"], 7);
        assert_eq!(
            answer["items"],
            json!([{ "from": { "line": 2, "col": 2 }, "to": { "line": 2, "col": 6 }, "severity": "info", "message": "TODO: y", "source": "demo", "code": "todo" }])
        );
        let params = json!({ "slot": "files.editor.gutter", "args": { "path": "a.rs", "text": "TODO" } });
        let answer = handle(&params, Path::new("/nowhere")).unwrap();
        assert_eq!(
            answer,
            json!({ "items": [{ "line": 1, "icon": "square-check", "tone": "primary", "title": "TODO" }] })
        );
        let params = json!({ "slot": "files.editor.lens", "args": { "path": "a.rs", "text": "" } });
        assert!(handle(&params, Path::new("/nowhere")).is_err());
    }

    #[test]
    fn reads_the_saved_file_inside_the_workspace_only() {
        let root = temp_dir("todos");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.rs"), "// TODO saved\n").unwrap();
        let params = json!({ "slot": "files.editor.gutter", "args": { "path": "src/a.rs", "version": "v" } });
        assert_eq!(handle(&params, &root).unwrap()["items"][0]["title"], "TODO: saved");
        for bad in ["../x", "/etc/passwd", "", "src/../../x", "src\\..\\..\\x", "src\\a.rs"] {
            let params = json!({ "slot": "files.editor.gutter", "args": { "path": bad } });
            assert_eq!(handle(&params, &root).unwrap_err().code, papote_plugin_sdk::rpc::INVALID_PARAMS, "{bad}");
        }
        // A path inside the workspace that cannot be read (a folder) is a failure, not wrong arguments.
        let params = json!({ "slot": "files.editor.gutter", "args": { "path": "src" } });
        assert_eq!(handle(&params, &root).unwrap_err().code, papote_plugin_sdk::rpc::HANDLER_FAILED);
        // A file not on disk (deleted, or not saved yet) has no items, and no error.
        let params = json!({ "slot": "files.editor.gutter", "args": { "path": "src/gone.rs", "rev": 3 } });
        assert_eq!(handle(&params, &root).unwrap(), json!({ "items": [], "rev": 3 }));
        let _ = std::fs::remove_dir_all(&root);
    }
}
