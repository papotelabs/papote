//! Files' editor slots.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;
use crate::host::Pipe;
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};

fn editor_params(slot: &str) -> Value {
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

fn live_params(slot: &str, text: &str) -> Value {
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

fn edit_at(line: u64, from: u64, to: u64, text: &str) -> Value {
    json!({ "range": { "start": { "line": line, "character": from }, "end": { "line": line, "character": to } }, "newText": text })
}

fn rename_params(new_name: Option<&str>) -> Value {
    let mut params = live_params("files.editor.rename", "x\nrun $parse(parse)\n");
    params["args"]["newName"] = json!(new_name);
    params
}

#[test]
fn prepare_rename_answers_the_range_and_placeholder_or_nothing() {
    let range =
        json!({ "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 10 } });
    for (answer, expected) in [
        (
            json!({ "range": range, "placeholder": "parse" }),
            json!([{ "range": { "from": { "line": 2, "col": 4 }, "to": { "line": 2, "col": 10 } }, "placeholder": "parse" }]),
        ),
        // A bare range: its text is the placeholder.
        (
            range.clone(),
            json!([{ "range": { "from": { "line": 2, "col": 4 }, "to": { "line": 2, "col": 10 } }, "placeholder": "$parse" }]),
        ),
        (
            json!({ "defaultBehavior": true }),
            json!([{ "range": { "from": { "line": 2, "col": 4 }, "to": { "line": 2, "col": 10 } }, "placeholder": "$parse" }]),
        ),
        (json!(null), json!([])),
    ] {
        let (mut session, _wire) = started::<Plain>(
            HashMap::from([("textDocument/prepareRename", answer)]),
            json!({}),
        );
        let answer = editor::call(
            &mut session,
            &files(),
            "rename",
            "src/main.plain",
            &rename_params(None),
        )
        .expect("answer");
        assert_eq!(answer, json!({ "items": expected, "rev": 7 }));
    }
    // A server without prepareRename: the word at the place.
    let (mut session, _wire) = started::<Plain>(HashMap::new(), json!({}));
    let answer = editor::call(
        &mut session,
        &files(),
        "rename",
        "src/main.plain",
        &rename_params(None),
    )
    .expect("answer");
    assert_eq!(answer["items"][0]["placeholder"], "$parse");
    assert_eq!(
        answer["items"][0]["range"]["to"],
        json!({ "line": 2, "col": 10 })
    );
}

#[test]
fn rename_answers_file_edits_and_says_when_it_is_partial() {
    let edit = json!({ "documentChanges": [
        { "textDocument": { "uri": uri("src/util.plain"), "version": null }, "edits": [edit_at(0, 4, 9, "analyse")] },
        { "textDocument": { "uri": uri("src/main.plain"), "version": 1 }, "edits": [edit_at(1, 12, 17, "analyse"), edit_at(1, 4, 10, "$analyse")] },
        { "kind": "create", "uri": uri("src/new.plain") },
        { "textDocument": { "uri": "file:///C:/elsewhere/lib.plain", "version": null }, "edits": [edit_at(0, 0, 1, "x")] },
    ] });
    let (mut session, wire) =
        started::<Plain>(HashMap::from([("textDocument/rename", edit)]), json!({}));
    let answer = editor::call(
        &mut session,
        &files(),
        "rename",
        "src/main.plain",
        &rename_params(Some("analyse")),
    )
    .expect("answer");
    assert_eq!(
        sent(&wire, "textDocument/rename")[0]["params"]["newName"],
        "analyse"
    );
    assert_eq!(answer["partial"], true);
    assert_eq!(
        answer["items"],
        json!([
            { "path": "src/main.plain", "changes": [
                { "from": { "line": 2, "col": 4 }, "to": { "line": 2, "col": 10 }, "insert": "$analyse" },
                { "from": { "line": 2, "col": 12 }, "to": { "line": 2, "col": 17 }, "insert": "analyse" },
            ] },
            { "path": "src/util.plain", "changes": [{ "from": { "line": 1, "col": 4 }, "to": { "line": 1, "col": 9 }, "insert": "analyse" }] },
        ])
    );
    // The `changes` form, whole: not partial.
    let edit = json!({ "changes": { uri("src/util.plain"): [edit_at(0, 4, 9, "analyse")] } });
    let (mut session, _wire) =
        started::<Plain>(HashMap::from([("textDocument/rename", edit)]), json!({}));
    let answer = editor::call(
        &mut session,
        &files(),
        "rename",
        "src/main.plain",
        &rename_params(Some("analyse")),
    )
    .expect("answer");
    assert!(answer.get("partial").is_none());
    assert_eq!(answer["items"][0]["path"], "src/util.plain");
    // An empty name is refused.
    assert!(
        editor::call(
            &mut session,
            &files(),
            "rename",
            "src/main.plain",
            &rename_params(Some(" "))
        )
        .is_err()
    );
}

fn actions_params(only: Option<&str>) -> Value {
    let mut params = live_params("files.editor.actions", "x\nrun $parse(parse)\n");
    params["args"]["range"] =
        json!({ "from": { "line": 2, "col": 4 }, "to": { "line": 2, "col": 6 } });
    params["args"]["only"] = json!(only);
    params
}

#[test]
fn code_actions_carry_their_diagnostics_and_are_resolved_to_edits() {
    let fix = json!({ "changes": { uri("src/main.plain"): [edit_at(1, 4, 10, "$parse2")] } });
    let list = json!([
        { "title": "Fix it", "kind": "quickfix", "isPreferred": true, "edit": fix, "diagnostics": [{ "message": "unused" }] },
        { "title": "Extract", "kind": "refactor.extract", "data": 1 },
        { "title": "Run a command", "command": "do.it" },
        { "title": "Disabled", "disabled": { "reason": "no" }, "edit": fix },
        { "title": "Creates a file", "edit": { "documentChanges": [{ "kind": "create", "uri": uri("a.plain") }] } },
    ]);
    let resolved = json!({ "title": "Extract", "edit": { "changes": { uri("src/main.plain"): [edit_at(1, 0, 3, "let")] } } });
    let (mut session, wire) = started::<Plain>(
        HashMap::from([
            ("textDocument/codeAction", list),
            ("codeAction/resolve", resolved),
        ]),
        json!({}),
    );
    let inside = json!({ "range": { "start": { "line": 1, "character": 2 }, "end": { "line": 1, "character": 9 } }, "message": "unused" });
    let elsewhere = json!({ "range": { "start": { "line": 5, "character": 0 }, "end": { "line": 5, "character": 1 } }, "message": "far" });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.plain"), "diagnostics": [inside, elsewhere] } }),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "actions",
        "src/main.plain",
        &actions_params(Some("quickfix")),
    )
    .expect("answer");
    let request = &sent(&wire, "textDocument/codeAction")[0]["params"];
    assert_eq!(
        request["range"],
        json!({ "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 6 } })
    );
    assert_eq!(request["context"]["only"], json!(["quickfix"]));
    assert_eq!(
        request["context"]["diagnostics"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(request["context"]["diagnostics"][0]["message"], "unused");
    let items = answer["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0],
        json!({ "title": "Fix it", "kind": "quickfix", "preferred": true, "diagnostic": "unused",
            "edits": [{ "path": "src/main.plain", "changes": [{ "from": { "line": 2, "col": 4 }, "to": { "line": 2, "col": 10 }, "insert": "$parse2" }] }] })
    );
    assert_eq!(items[1]["title"], "Extract");
    assert_eq!(items[1]["kind"], "refactor.extract");
    assert_eq!(items[1]["edits"][0]["changes"][0]["insert"], "let");
    assert_eq!(sent(&wire, "codeAction/resolve").len(), 1);
}

#[test]
fn an_action_that_does_not_resolve_to_an_edit_is_dropped() {
    let list = json!([{ "title": "Lazy", "data": 1 }]);
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([("textDocument/codeAction", list)]),
        json!({}),
    );
    // The fake server has no `codeAction/resolve`: it answers an error.
    let answer = editor::call(
        &mut session,
        &files(),
        "actions",
        "src/main.plain",
        &actions_params(None),
    )
    .expect("answer");
    assert_eq!(answer, json!({ "items": [], "rev": 7 }));
    let mut params = actions_params(None);
    params["args"]["range"] = json!({ "from": { "line": 0, "col": 0 } });
    assert!(editor::call(&mut session, &files(), "actions", "src/main.plain", &params).is_err());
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
    let (mut session, wire) = started::<Plain>(HashMap::new(), json!({}));
    let diagnostic = json!({ "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } }, "severity": 1, "message": "bad" });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.plain"), "version": 1, "diagnostics": [diagnostic] } }),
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

fn lsp_range(l1: u64, c1: u64, l2: u64, c2: u64) -> Value {
    json!({ "start": { "line": l1, "character": c1 }, "end": { "line": l2, "character": c2 } })
}

#[test]
fn symbols_are_the_outline_nested_with_the_contracts_kind_names() {
    let outline = json!([{
        "name": "Parser", "kind": 23, "detail": "struct", "range": lsp_range(0, 0, 9, 1), "selectionRange": lsp_range(0, 7, 0, 13),
        "children": [
            { "name": "parse", "kind": 6, "range": lsp_range(2, 4, 5, 5), "selectionRange": lsp_range(2, 7, 2, 12) },
            { "name": "bad", "kind": 99, "range": lsp_range(6, 0, 6, 1), "selectionRange": lsp_range(6, 0, 6, 1) },
        ],
    }, { "name": "Mode", "kind": 22, "range": lsp_range(10, 0, 12, 1) }]);
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/documentSymbol", outline)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "symbols",
        "src/main.plain",
        &live_params("files.editor.symbols", "x\n"),
    )
    .expect("answer");
    assert_eq!(
        answer["items"][0],
        json!({
            "name": "Parser", "kind": "struct", "detail": "struct",
            "range": { "from": { "line": 1, "col": 0 }, "to": { "line": 10, "col": 1 } },
            "selection": { "from": { "line": 1, "col": 7 }, "to": { "line": 1, "col": 13 } },
            "children": [{
                "name": "parse", "kind": "method",
                "range": { "from": { "line": 3, "col": 4 }, "to": { "line": 6, "col": 5 } },
                "selection": { "from": { "line": 3, "col": 7 }, "to": { "line": 3, "col": 12 } },
            }],
        })
    );
    // No selection range: the range; the unknown kind is left out.
    assert_eq!(answer["items"][1]["kind"], "enumMember");
    assert_eq!(answer["items"][1]["selection"], answer["items"][1]["range"]);
    assert_eq!(answer["rev"], 7);
    assert_eq!(sent(&wire, "textDocument/documentSymbol").len(), 1);
}

#[test]
fn a_flat_symbol_list_is_nested_by_range_containment() {
    let info = |name: &str, kind: u64, range: Value, container: &str| json!({ "name": name, "kind": kind, "containerName": container, "location": { "uri": uri("src/main.plain"), "range": range } });
    let flat = json!([
        info("parse", 6, lsp_range(2, 0, 4, 1), "Parser"),
        info("helper", 12, lsp_range(20, 0, 21, 1), ""),
        info("Parser", 5, lsp_range(0, 0, 9, 1), ""),
        info("inner", 13, lsp_range(3, 0, 3, 5), "parse"),
    ]);
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([("textDocument/documentSymbol", flat)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "symbols",
        "src/main.plain",
        &live_params("files.editor.symbols", "x\n"),
    )
    .expect("answer");
    let items = answer["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["name"], "Parser");
    assert_eq!(items[0]["children"][0]["name"], "parse");
    assert_eq!(items[0]["children"][0]["detail"], "Parser");
    assert_eq!(items[0]["children"][0]["children"][0]["name"], "inner");
    assert_eq!(items[1]["name"], "helper");
    assert!(items[1].get("children").is_none());
}

#[test]
fn highlights_are_the_other_uses_at_the_place_with_their_kind() {
    let found = json!([
        { "range": lsp_range(1, 4, 1, 9), "kind": 3 },
        { "range": lsp_range(3, 0, 3, 5), "kind": 2 },
        { "range": lsp_range(5, 0, 5, 5) },
        { "kind": 1 },
    ]);
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/documentHighlight", found)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "highlights",
        "src/main.plain",
        &editor_params("files.editor.highlights"),
    )
    .expect("answer");
    let kinds: Vec<&Value> = answer["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|i| &i["kind"])
        .collect();
    assert_eq!(kinds, ["write", "read", "text"]);
    assert_eq!(answer["items"][0]["from"], json!({ "line": 2, "col": 4 }));
    assert_eq!(
        sent(&wire, "textDocument/documentHighlight")[0]["params"]["position"],
        json!({ "line": 1, "character": 4 })
    );
    // A place is required.
    let mut params = editor_params("files.editor.highlights");
    params["args"]["position"] = json!(null);
    assert!(
        editor::call(
            &mut session,
            &files(),
            "highlights",
            "src/main.plain",
            &params
        )
        .is_err()
    );
}

#[test]
fn workspace_symbols_keep_the_workspaces_places_up_to_the_limit() {
    let sym = |name: &str, file: &str, container: &str| json!({ "name": name, "kind": 12, "containerName": container, "location": { "uri": file, "range": lsp_range(3, 4, 3, 9) } });
    let found = json!([
        sym("parse", &uri("src/util.plain"), "util"),
        sym("lib", "file:///C:/elsewhere/lib.plain", ""),
        json!({ "name": "no range", "kind": 12, "location": { "uri": uri("src/main.plain") } }),
        sym("parse_all", &uri("src/main.plain"), ""),
        sym("parse_one", &uri("src/main.plain"), ""),
    ]);
    let (mut session, wire) =
        started::<Plain>(HashMap::from([("workspace/symbol", found)]), json!({}));
    let params = json!({ "workspace": "w", "slot": "files.symbols", "args": { "query": "parse", "limit": 2 } });
    let answer = editor::workspace_symbols(&mut session, &params).expect("answer");
    assert_eq!(
        answer,
        json!({ "items": [
            { "name": "parse", "kind": "function", "path": "src/util.plain", "line": 4, "col": 4, "container": "util" },
            { "name": "parse_all", "kind": "function", "path": "src/main.plain", "line": 4, "col": 4 },
        ] })
    );
    assert_eq!(
        sent(&wire, "workspace/symbol")[0]["params"],
        json!({ "query": "parse" })
    );
    let all = json!({ "workspace": "w", "slot": "files.symbols", "args": { "query": "" } });
    let answer = editor::workspace_symbols(&mut session, &all).expect("answer");
    assert_eq!(answer["items"].as_array().expect("items").len(), 3);
    let bad = json!({ "args": { "query": "x", "limit": 0 } });
    assert!(editor::workspace_symbols(&mut session, &bad).is_err());
    assert!(editor::workspace_symbols(&mut session, &json!({ "args": {} })).is_err());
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

fn edit(from: (u64, u64), to: (u64, u64), text: &str) -> Value {
    json!({ "range": lsp_range(from.0, from.1, to.0, to.1), "newText": text })
}

#[test]
fn format_answers_text_changes_and_a_range_asks_range_formatting() {
    let found = json!([edit((1, 0), (1, 3), "  "), edit((0, 0), (0, 0), "// x\n")]);
    let (mut session, wire) = started::<Plain>(
        HashMap::from([
            ("textDocument/formatting", found.clone()),
            ("textDocument/rangeFormatting", found),
        ]),
        json!({}),
    );
    let mut params = editor_params("files.editor.format");
    params["args"]["options"] = json!({ "tabSize": 2, "insertSpaces": false });
    let answer =
        editor::call(&mut session, &files(), "format", "src/main.plain", &params).expect("answer");
    // Sorted by place, lines from 1.
    assert_eq!(
        answer["items"][0],
        json!({ "from": { "line": 1, "col": 0 }, "to": { "line": 1, "col": 0 }, "insert": "// x\n" })
    );
    assert_eq!(answer["items"][1]["from"], json!({ "line": 2, "col": 0 }));
    assert_eq!(
        sent(&wire, "textDocument/formatting")[0]["params"]["options"],
        json!({ "tabSize": 2, "insertSpaces": false })
    );
    params["args"]["range"] =
        json!({ "from": { "line": 2, "col": 1 }, "to": { "line": 3, "col": 0 } });
    editor::call(&mut session, &files(), "format", "src/main.plain", &params).expect("answer");
    assert_eq!(
        sent(&wire, "textDocument/rangeFormatting")[0]["params"]["range"],
        json!({ "start": { "line": 1, "character": 1 }, "end": { "line": 2, "character": 0 } })
    );
    params["args"]["range"] = json!({ "from": { "line": 0, "col": 1 } });
    assert!(editor::call(&mut session, &files(), "format", "src/main.plain", &params).is_err());
}

#[test]
fn inlay_hints_join_label_parts_and_name_their_kind() {
    let found = json!([
        { "position": { "line": 0, "character": 6 }, "label": ": int", "kind": 1, "paddingLeft": true },
        { "position": { "line": 1, "character": 4 }, "label": [{ "value": "text" }, { "value": ":" }], "kind": 2, "tooltip": { "kind": "markdown", "value": "the text" } },
        { "position": { "line": 1, "character": 5 }, "label": "" },
        { "label": "no place" },
    ]);
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/inlayHint", found)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "inlayHints",
        "src/main.plain",
        &editor_params("files.editor.inlay-hints"),
    )
    .expect("answer");
    assert_eq!(
        answer["items"],
        json!([
            { "at": { "line": 1, "col": 6 }, "label": ": int", "kind": "type", "paddingLeft": true },
            { "at": { "line": 2, "col": 4 }, "label": "text:", "kind": "parameter", "tooltip": "the text" },
        ])
    );
    // The whole file: the file has three lines, the last one empty.
    assert_eq!(
        sent(&wire, "textDocument/inlayHint")[0]["params"]["range"],
        json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 2, "character": 0 } })
    );
}

#[test]
fn folding_ranges_are_lines_from_one_and_single_lines_are_left_out() {
    let found = json!([
        { "startLine": 0, "endLine": 3, "kind": "imports" },
        { "startLine": 4, "endLine": 4 },
        { "startLine": 5, "endLine": 9, "kind": "other" },
    ]);
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([("textDocument/foldingRange", found)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "folding",
        "src/main.plain",
        &editor_params("files.editor.folding"),
    )
    .expect("answer");
    assert_eq!(
        answer["items"],
        json!([{ "from": 1, "to": 4, "kind": "imports" }, { "from": 6, "to": 10 }])
    );
}

fn save_params(text: &str) -> Value {
    json!({ "workspace": "w", "slot": "files.save.transform", "args": { "path": "src/main.plain", "language": "text", "text": text } })
}

#[test]
fn format_on_save_answers_the_args_with_the_formatted_text_or_unchanged() {
    let text = "a  b\r\nçx  y\n";
    let found = json!([edit((0, 1), (0, 3), " "), edit((1, 1), (1, 4), "x ")]);
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/formatting", found)]),
        json!({}),
    );
    let answer = editor::call(
        &mut session,
        &files(),
        "formatOnSave",
        "src/main.plain",
        &save_params(text),
    )
    .expect("answer");
    assert_eq!(
        answer,
        json!({ "path": "src/main.plain", "language": "text", "text": "a b\r\nçx y\n" })
    );
    assert_eq!(sent(&wire, "textDocument/formatting").len(), 1);

    // An edit outside the text, a busy server, and a server with no formatting leave the text.
    for answer in [
        json!([edit((9, 0), (9, 1), "x")]),
        json!("busy"),
        json!("error"),
    ] {
        let (mut session, _wire) = started::<Plain>(
            HashMap::from([("textDocument/formatting", answer)]),
            json!({}),
        );
        let answer = editor::call(
            &mut session,
            &files(),
            "formatOnSave",
            "src/main.plain",
            &save_params(text),
        )
        .expect("never an error");
        assert_eq!(answer["text"], text);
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
