//! Files' editor slots.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;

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
