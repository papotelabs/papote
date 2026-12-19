//! Files' editor slots: outline, highlights, symbols, formatting, hints and folding.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;
use super::editor_slots::{editor_params, live_params};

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
