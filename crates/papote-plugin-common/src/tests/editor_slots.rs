//! Files' editor slots.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;
use crate::host::Pipe;
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};

pub(super) fn editor_params(slot: &str) -> Value {
    json!({ "workspace": "w", "slot": slot, "args": { "path": "src/main.plain", "version": "v", "rev": 6, "position": { "line": 2, "col": 4 } } })
}

#[test]
fn the_editor_gets_workspace_places_with_its_rev_and_nothing_when_busy() {
    let target = json!([
        { "targetUri": uri("src/util.plain"), "targetRange": {}, "targetSelectionRange": { "start": { "line": 0, "character": 4 } } },
        { "uri": "file:///C:/elsewhere/lib.plain", "range": { "start": { "line": 0, "character": 0 } } },
    ]);
    let found = json!([{ "uri": uri("src/util.plain"), "range": { "start": { "line": 0, "character": 4 } } }, { "uri": uri("src/main.plain"), "range": { "start": { "line": 1, "character": 8 } } }]);
    let (mut session, wire) = started::<Plain>(
        HashMap::from([
            ("textDocument/definition", target),
            ("textDocument/references", found),
            ("textDocument/hover", json!("busy")),
        ]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "definition",
        "src/main.plain",
        &editor_params("files.editor.definition"),
    )
    .expect("answer");
    assert_eq!(
        answer,
        json!({ "items": [{ "path": "src/util.plain", "line": 1, "col": 4 }], "rev": 6 })
    );
    assert_eq!(
        sent(&wire, "textDocument/definition")[0]["params"]["position"],
        json!({ "line": 1, "character": 4 })
    );

    let answer = editor::call(
        &mut session,
        &files(),
        "references",
        "src/main.plain",
        &editor_params("files.editor.references"),
    )
    .expect("answer");
    assert_eq!(
        sent(&wire, "textDocument/references")[0]["params"]["context"]["includeDeclaration"],
        true
    );
    assert_eq!(
        answer["items"][0],
        json!({ "path": "src/main.plain", "line": 2, "col": 8, "text": "run $parse(parse)" })
    );
    assert_eq!(answer["items"][1]["path"], "src/util.plain");

    let answer = editor::call(
        &mut session,
        &files(),
        "hover",
        "src/main.plain",
        &editor_params("files.editor.hover"),
    )
    .expect("answer");
    assert_eq!(answer, json!({ "items": [], "rev": 6 }));
    assert!(
        editor::call(
            &mut session,
            &files(),
            "nothing",
            "src/main.plain",
            &editor_params("x")
        )
        .is_err()
    );
    let missing = json!({ "args": { "path": "src/main.plain", "rev": 1 } });
    assert!(
        editor::call(
            &mut session,
            &files(),
            "definition",
            "src/main.plain",
            &missing
        )
        .is_err()
    );
}

#[test]
fn the_editor_gets_diagnostics_with_the_servers_name_as_their_default_source() {
    let (mut session, wire) = started::<Plain>(HashMap::new(), json!({}));
    let diagnostic = json!({ "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 9 } }, "severity": 2, "message": "unused", "code": 12 });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.plain"), "diagnostics": [diagnostic] } }),
    );
    let params = json!({ "slot": "files.editor.diagnostics", "args": { "path": "src/main.plain", "version": "v", "rev": 5 } });
    let answer = editor::call(
        &mut session,
        &files(),
        "diagnostics",
        "src/main.plain",
        &params,
    )
    .expect("answer");
    assert_eq!(answer["rev"], 5);
    assert_eq!(answer["items"][0]["from"], json!({ "line": 2, "col": 4 }));
    assert_eq!(answer["items"][0]["severity"], "warning");
    assert_eq!(answer["items"][0]["source"], "plain-server");
    assert_eq!(answer["items"][0]["code"], "P12");
}

pub(super) fn live_params(slot: &str, text: &str) -> Value {
    json!({ "workspace": "w", "slot": slot, "args": { "path": "src/main.plain", "rev": 7, "base": "v", "text": text, "position": { "line": 2, "col": 4 }, "trigger": "." } })
}

#[test]
fn completion_maps_the_servers_items_and_passes_the_trigger() {
    let list = json!({ "isIncomplete": true, "items": [
        { "label": "parse", "kind": 3, "detail": "fn(text)", "documentation": { "kind": "markdown", "value": "**p**" },
          "insertTextFormat": 2, "textEdit": { "newText": "parse(${1:text})$0", "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 6 } } },
          "filterText": "parse", "sortText": "1" },
        { "label": "Mode", "kind": 20, "insertText": "Mode", "labelDetails": { "description": "enum" } },
        { "documentation": "no label" },
    ] });
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/completion", list)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "completion",
        "src/main.plain",
        &live_params("files.editor.completion", "run x.\n"),
    )
    .expect("answer");
    assert_eq!(answer["rev"], 7);
    assert_eq!(answer["incomplete"], true);
    assert_eq!(
        answer["items"][0],
        json!({ "label": "parse", "kind": "function", "detail": "fn(text)", "documentation": "**p**", "insertText": "parse(${1:text})$0",
            "range": { "from": { "line": 2, "col": 4 }, "to": { "line": 2, "col": 6 } }, "snippet": true, "filterText": "parse", "sortText": "1" })
    );
    assert_eq!(
        answer["items"][1],
        json!({ "label": "Mode", "kind": "enumMember", "detail": "enum", "insertText": "Mode" })
    );
    assert_eq!(answer["items"].as_array().map(Vec::len), Some(2));
    let request = &sent(&wire, "textDocument/completion")[0]["params"];
    assert_eq!(
        request["context"],
        json!({ "triggerKind": 2, "triggerCharacter": "." })
    );
    assert_eq!(request["position"], json!({ "line": 1, "character": 4 }));
    // The unsaved text is what the server was told, not the disk's.
    assert_eq!(
        sent(&wire, "textDocument/didOpen")[0]["params"]["textDocument"]["text"],
        "run x.\n"
    );
}

#[test]
fn a_long_completion_list_is_cut_and_called_incomplete() {
    let items: Vec<Value> = (0..300)
        .map(|i| json!({ "label": format!("n{i:03}") }))
        .collect();
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([("textDocument/completion", json!(items))]),
        json!({}),
    );
    let mut params = live_params("files.editor.completion", "x\n");
    params["args"]["trigger"] = Value::Null;
    let answer = editor::call(
        &mut session,
        &files(),
        "completion",
        "src/main.plain",
        &params,
    )
    .expect("answer");
    assert_eq!(
        answer["items"].as_array().map(Vec::len),
        Some(editor::MAX_COMPLETIONS)
    );
    assert_eq!(answer["incomplete"], true);
}

#[test]
fn signature_help_maps_signatures_and_the_active_ones() {
    let help = json!({ "activeSignature": 1, "activeParameter": 0, "signatures": [
        { "label": "f(a)", "parameters": [{ "label": "a" }] },
        { "label": "f(a, b)", "documentation": "docs", "activeParameter": 1,
          "parameters": [{ "label": [2, 3], "documentation": { "kind": "markdown", "value": "A" } }, { "label": [5, 6] }] },
    ] });
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/signatureHelp", help)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "signature",
        "src/main.plain",
        &live_params("files.editor.signature", "f(\n"),
    )
    .expect("answer");
    assert_eq!(answer["activeSignature"], 1);
    assert_eq!(
        answer["items"][0],
        json!({ "label": "f(a)", "parameters": [{ "label": "a" }], "activeParameter": 0 })
    );
    assert_eq!(
        answer["items"][1],
        json!({ "label": "f(a, b)", "documentation": "docs", "activeParameter": 1,
            "parameters": [{ "label": [2, 3], "documentation": "A" }, { "label": [5, 6] }] })
    );
    let context = &sent(&wire, "textDocument/signatureHelp")[0]["params"]["context"];
    assert_eq!(context["triggerCharacter"], ".");
    assert_eq!(context["triggerKind"], 2);
}

#[test]
fn unsaved_text_is_synced_as_a_change_without_a_save() {
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/hover", json!(null))]),
        json!({}),
    );
    for text in ["one\n", "one\n", "two\n"] {
        editor::call(
            &mut session,
            &files(),
            "hover",
            "src/main.plain",
            &live_params("files.editor.hover", text),
        )
        .expect("answer");
    }
    assert_eq!(sent(&wire, "textDocument/didOpen").len(), 1);
    let changes = sent(&wire, "textDocument/didChange");
    assert_eq!(changes.len(), 1);
    assert_eq!(
        changes[0]["params"]["contentChanges"],
        json!([{ "text": "two\n" }])
    );
    assert_eq!(changes[0]["params"]["textDocument"]["version"], 2);
    assert!(sent(&wire, "textDocument/didSave").is_empty());
}

#[test]
fn live_diagnostics_wait_for_the_list_of_the_text_sent() {
    let diagnostic = json!({ "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } }, "severity": 1, "message": "bad" });
    // Its list for the text, once it was told the text.
    let published = json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.plain"), "version": 1, "diagnostics": [diagnostic] } });
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("after textDocument/didOpen", published)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "diagnostics",
        "src/main.plain",
        &live_params("files.editor.diagnostics", "x\n"),
    )
    .expect("answer");
    assert_eq!(answer["items"][0]["message"], "bad");
    assert_eq!(answer["items"][0]["severity"], "error");
    // A list for an older version is not the text's: dropped.
    session.sync_text("src/main.plain", "y\n").expect("synced");
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.plain"), "version": 1, "diagnostics": [] } }),
    );
    session.pump(0);
    assert!(!session.diagnosed(&uri("src/main.plain")));
}

#[test]
fn only_the_servers_files_reach_it() {
    let params = json!({ "args": { "path": "README.md", "rev": 1 } });
    assert_eq!(editor::source_path::<Plain>(&params), Ok(None));
    let params = json!({ "args": { "path": "src/a.plain", "rev": 1 } });
    assert_eq!(
        editor::source_path::<Plain>(&params)
            .ok()
            .flatten()
            .as_deref(),
        Some("src/a.plain")
    );
    assert!(editor::source_path::<Plain>(&json!({ "args": { "path": "../a.plain" } })).is_err());
    assert!(editor::source_path::<Plain>(&json!({ "args": {} })).is_err());
}

/// A host that counts its file reads.
struct CountingReads {
    files: Files,
    reads: std::cell::Cell<usize>,
}

impl Host for CountingReads {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        self.files.run(request)
    }

    fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        self.files.spawn(request)
    }

    fn read(&self, path: &str) -> Result<String, String> {
        self.reads.set(self.reads.get() + 1);
        self.files.read(path)
    }

    fn exists(&self, path: &str) -> bool {
        self.files.exists(path)
    }
}

/// The server is untrusted: a huge answer is capped before any file is read for it.
#[test]
fn a_huge_answer_is_capped_before_its_files_are_read() {
    let many = 2 * tools::MAX_PLACES;
    let place = |i: usize| json!({ "uri": uri(&format!("src/f{i}.plain")), "range": { "start": { "line": 0, "character": 0 } } });
    let outside = json!({ "uri": "file:///C:/elsewhere/lib.plain", "range": { "start": { "line": 0, "character": 0 } } });
    let mut found: Vec<Value> = vec![outside; many];
    found.extend((0..many).map(place));
    let found = Value::Array(found);
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([
            ("textDocument/definition", found.clone()),
            ("textDocument/references", found),
        ]),
        json!({}),
    );
    let host = CountingReads {
        files: files(),
        reads: std::cell::Cell::new(0),
    };
    let answer = editor::call(
        &mut session,
        &host,
        "definition",
        "src/main.plain",
        &editor_params("files.editor.definition"),
    )
    .expect("answer");
    assert_eq!(answer["items"].as_array().unwrap().len(), tools::MAX_PLACES);
    let before = host.reads.get();
    let answer = editor::call(
        &mut session,
        &host,
        "references",
        "src/main.plain",
        &editor_params("files.editor.references"),
    )
    .expect("answer");
    assert_eq!(answer["items"].as_array().unwrap().len(), tools::MAX_PLACES);
    // The externals are left out first, and only the places kept are read (and the file asked
    // about, to open it).
    assert!(
        host.reads.get() - before <= tools::MAX_PLACES + 1,
        "{}",
        host.reads.get() - before
    );
}
