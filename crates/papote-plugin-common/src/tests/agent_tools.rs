//! The agent's tools.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;

fn tool(session: &mut Session<Plain>, name: &str, args: Value) -> Result<Value, String> {
    tools::call(session, &files(), name, &args, SHORT)
}

#[test]
fn the_tools_use_the_servers_idea_of_a_name_a_path_and_a_code() {
    let (mut session, wire) = started::<Plain>(
        HashMap::from([(
            "textDocument/hover",
            json!({ "contents": "```plain\ndef parse\n```" }),
        )]),
        json!({}),
    );
    let answer = tool(
        &mut session,
        "hover",
        json!({ "path": "src/main.plain", "line": 2, "symbol": "parse" }),
    )
    .expect("answer");
    assert!(
        answer["markdown"]
            .as_str()
            .unwrap_or_default()
            .contains("def parse")
    );
    // `$parse` is a name of its own, so the whole word is the second one.
    assert_eq!(
        sent(&wire, "textDocument/hover")[0]["params"]["position"],
        json!({ "line": 1, "character": 11 })
    );
    let error = tool(
        &mut session,
        "hover",
        json!({ "path": "README.md", "line": 1, "col": 0 }),
    )
    .expect_err("refused");
    assert!(error.contains("not a plain file"), "{error}");
    let error = tool(
        &mut session,
        "hover",
        json!({ "path": "src/main.plain", "line": 1, "symbol": "x", "extra": 1 }),
    )
    .expect_err("refused");
    assert!(error.contains("unknown argument"), "{error}");
    let error = tool(&mut session, "nothing", json!({})).expect_err("unknown");
    assert!(error.contains("Unknown tool"), "{error}");

    let diagnostic = json!({ "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 9 } }, "severity": 1, "message": "bad", "code": 7 });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/util.plain"), "diagnostics": [diagnostic] } }),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": "file:///C:/elsewhere/lib.plain", "diagnostics": [diagnostic] } }),
    );
    let answer = tool(&mut session, "diagnostics", json!({})).expect("answer");
    assert_eq!(
        (
            answer["errors"].clone(),
            answer["files"][0]["path"].clone(),
            answer["files"][0]["items"][0]["code"].clone()
        ),
        (json!(1), json!("src/util.plain"), json!("P7"))
    );
    assert_eq!(answer["note"], "only opened files are checked");
    let answer = tool(
        &mut session,
        "diagnostics",
        json!({ "path": "src/main.plain" }),
    )
    .expect("answer");
    assert_eq!(answer["errors"], 0);
    assert!(answer.get("note").is_none());
}

#[test]
fn a_busy_server_is_an_answer_not_an_error() {
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([("textDocument/hover", json!("busy"))]),
        json!({}),
    );
    let answer = tool(
        &mut session,
        "hover",
        json!({ "path": "src/util.plain", "line": 1, "symbol": "parse" }),
    )
    .expect("answer");
    assert_eq!(answer["busy"], true);
    assert_eq!(
        answer["note"],
        "plain-server is busy (loading): call again in a few seconds"
    );
}

#[test]
fn status_says_what_runs() {
    let (mut session, _wire) = started::<Pulling>(HashMap::new(), json!({}));
    let answer = tools::call(&mut session, &files(), "status", &json!({}), SHORT).expect("answer");
    assert_eq!(
        (
            answer["running"].clone(),
            answer["version"].clone(),
            answer["root"].clone()
        ),
        (json!(true), json!("1.2.3"), json!(ROOT))
    );
    assert_eq!(answer["busy"], true);
}

#[test]
fn a_search_asks_the_server_kind_to_prepare_first() {
    let search = json!([{ "name": "parse", "kind": 12, "containerName": "util", "location": { "uri": uri("src/util.plain"), "range": { "start": { "line": 0, "character": 4 } } } }]);
    let (mut session, wire) =
        started::<Plain>(HashMap::from([("workspace/symbol", search)]), json!({}));
    let answer = tool(&mut session, "symbols", json!({ "query": "pars" })).expect("search");
    assert_eq!(
        sent(&wire, "textDocument/didOpen")[0]["params"]["textDocument"]["uri"],
        uri("src/main.plain")
    );
    assert_eq!(
        (
            answer["symbols"][0]["path"].clone(),
            answer["symbols"][0]["kind"].clone(),
            answer["symbols"][0]["container"].clone()
        ),
        (json!("src/util.plain"), json!("function"), json!("util"))
    );
    assert!(tool(&mut session, "symbols", json!({})).is_err());
}

#[test]
fn symbols_of_a_file_are_a_nested_outline() {
    let outline = json!([{ "name": "Parser", "kind": 23, "detail": "", "selectionRange": { "start": { "line": 4, "character": 11 } },
        "children": [{ "name": "new", "kind": 6, "detail": "fn() -> Self", "selectionRange": { "start": { "line": 5, "character": 4 } } }] }]);
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([("textDocument/documentSymbol", outline)]),
        json!({}),
    );
    let answer =
        tool(&mut session, "symbols", json!({ "path": "src/util.plain" })).expect("outline");
    assert_eq!(
        answer["symbols"][0],
        json!({ "name": "Parser", "kind": "struct", "line": 5, "depth": 0 })
    );
    assert_eq!(
        answer["symbols"][1],
        json!({ "name": "new", "kind": "method", "line": 6, "depth": 1, "detail": "fn() -> Self" })
    );
}

#[test]
fn references_are_grouped_by_file_and_definitions_are_relative_or_external() {
    let at = |path: &str, line: u64| json!({ "uri": uri(path), "range": { "start": { "line": line, "character": 4 } } });
    let found = json!([
        at("src/main.plain", 1),
        at("src/util.plain", 0),
        at("src/main.plain", 1)
    ]);
    let external = json!({ "uri": "file:///C:/elsewhere/lib.plain", "range": { "start": { "line": 9, "character": 0 } } });
    let (mut session, wire) = started::<Plain>(
        HashMap::from([
            ("textDocument/references", found),
            ("textDocument/typeDefinition", external),
        ]),
        json!({}),
    );
    let answer = tool(
        &mut session,
        "references",
        json!({ "path": "src/util.plain", "line": 1, "col": 4 }),
    )
    .expect("answer");
    assert_eq!(
        sent(&wire, "textDocument/references")[0]["params"]["context"]["includeDeclaration"],
        false
    );
    assert_eq!(
        (
            answer["count"].clone(),
            answer["files"][0]["path"].clone(),
            answer["files"][0]["count"].clone()
        ),
        (json!(3), json!("src/main.plain"), json!(2))
    );
    assert_eq!(answer["files"][1]["places"][0]["text"], "def parse(text)");
    let answer = tool(
        &mut session,
        "definition",
        json!({ "path": "src/main.plain", "line": 1, "col": 0, "kind": "type" }),
    )
    .expect("answer");
    assert_eq!(
        answer["places"][0],
        json!({ "path": "C:/elsewhere/lib.plain", "line": 10, "col": 0, "external": true })
    );
}
