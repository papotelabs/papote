//! Files' editor slots: rename and code actions.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;
use super::editor_slots::{editor_params, live_params};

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
