//! A hostile or broken server, and malformed arguments from the agent and the editor: each is
//! an answer or an error, never a panic, a hang or a memory that grows without bound.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;

fn plain() -> (Session<Plain>, Rc<RefCell<Wire>>) {
    started::<Plain>(HashMap::new(), json!({}))
}

/// Pumps until the server has nothing more to say (the fake hands out 97 bytes a read).
fn read_all<S: Server>(session: &mut Session<S>, wire: &Rc<RefCell<Wire>>) {
    for _ in 0..10_000 {
        if wire.borrow().pending.is_empty() {
            return;
        }
        session.pump(0);
    }
}

#[test]
fn replies_to_requests_never_made_are_dropped() {
    let (mut session, wire) = plain();
    for id in [-1_i64, 0, 2, 999, i64::MAX] {
        server_says(
            &wire,
            json!({ "jsonrpc": "2.0", "id": id, "result": "unasked" }),
        );
    }
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": "text", "result": 1 }),
    );
    server_says(&wire, json!({ "jsonrpc": "2.0", "id": null, "result": 1 }));
    server_says(&wire, json!({ "jsonrpc": "2.0" }));
    server_says(&wire, json!([1, 2, 3]));
    server_says(&wire, json!("a string"));
    session.pump(0);
    assert!(session.ended().is_none());
    assert_eq!(session.kept().0, 0);
    // The next request (id 2) is not answered by the earlier `2`.
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/hover", json!("silent"))]),
        json!({}),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 2, "result": "early" }),
    );
    session.pump(0);
    assert_eq!(
        session.request("textDocument/hover", json!({}), SHORT),
        Err(Failure::Busy)
    );
}

#[test]
fn an_error_reply_without_code_or_message_still_names_the_server() {
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/hover", json!("silent"))]),
        json!({}),
    );
    server_says(&wire, json!({ "jsonrpc": "2.0", "id": 2, "error": "boom" }));
    assert_eq!(
        session.request("textDocument/hover", json!({}), SHORT),
        Err(Failure::Error(
            "plain-server answered an error to textDocument/hover: no message".to_owned()
        ))
    );
    let _ = wire;
}

#[test]
fn notifications_with_the_wrong_shapes_change_nothing() {
    let (mut session, wire) = started::<Pulling>(HashMap::new(), json!({}));
    for params in [
        json!(null),
        json!([]),
        json!({ "uri": 7, "diagnostics": [] }),
        json!({ "uri": "file:///C:/work/app/a", "diagnostics": "nope" }),
    ] {
        server_says(
            &wire,
            json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": params }),
        );
    }
    for params in [
        json!(null),
        json!({ "value": { "kind": "begin" } }),
        json!({ "token": "x", "value": { "kind": "report", "message": "unknown token" } }),
        json!({ "token": "x", "value": { "kind": "what" } }),
        json!({ "token": "x", "value": "begin" }),
    ] {
        server_says(
            &wire,
            json!({ "jsonrpc": "2.0", "method": "$/progress", "params": params }),
        );
    }
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": 3, "quiescent": "yes" } }),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": "error", "message": "   " } }),
    );
    session.pump(0);
    assert!(session.diagnostics().is_empty());
    assert_eq!(session.progress().count(), 0);
    assert_eq!(session.health(), Some("error"));
    assert!(!session.busy(), "quiescent unless it says otherwise");
    assert!(session.ended().is_none());
}

#[test]
fn work_begun_and_never_ended_is_kept_to_a_bound() {
    let (mut session, wire) = plain();
    for token in 0..1000 {
        server_says(
            &wire,
            json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": token, "value": { "kind": "begin", "title": "x" } } }),
        );
    }
    read_all(&mut session, &wire);
    assert_eq!(session.progress().count(), crate::session::MAX_PROGRESS);
    assert!(session.busy());
}

#[test]
fn output_that_is_not_lsp_stops_the_server_and_kills_it() {
    let (mut session, wire) = plain();
    wire.borrow_mut()
        .pending
        .extend_from_slice(b"Content-Length: 5\r\n\r\n{nope");
    session.pump(0);
    let why = session.ended().expect("ended");
    assert!(why.contains("could not be read"), "{why}");
    assert!(wire.borrow().ended, "killed");

    // Bytes that never end a header: the same, before the buffer grows past a bound.
    let (mut session, wire) = plain();
    wire.borrow_mut().pending.extend(vec![b'A'; 300_000]);
    for _ in 0..10 {
        session.pump(0);
    }
    assert!(session.ended().is_some());
}

#[test]
fn a_chatty_stderr_keeps_its_last_words_only_and_cuts_on_a_char_boundary() {
    let (mut session, wire) = plain();
    // 3-byte characters, so the cut falls inside one unless it is moved.
    wire.borrow_mut()
        .stderr
        .extend("€".repeat(10_000).as_bytes());
    wire.borrow_mut()
        .stderr
        .extend_from_slice(b"\n\xff\xfe invalid utf-8\npanic: out of cheese\n\n");
    session.pump(0);
    assert!(session.kept().1 <= 8 * 1024);
    wire.borrow_mut().ended = true;
    session.pump(0);
    assert_eq!(
        session.ended(),
        Some("its output closed; its last words: panic: out of cheese")
    );
}

#[test]
fn a_closed_input_ends_the_session() {
    let (mut session, wire) = plain();
    wire.borrow_mut().closed = true;
    let failure = session
        .request("textDocument/hover", json!({}), SHORT)
        .expect_err("closed");
    assert_eq!(
        failure,
        Failure::Ended("its input closed (broken pipe)".to_owned())
    );
    assert!(session.notify("x", json!({})).is_err());
    session.stop();
    assert_eq!(session.ended(), Some("its input closed (broken pipe)"));
}

#[test]
fn a_server_that_says_it_exited_is_ended_once_its_output_is_read() {
    let (mut session, wire) = plain();
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "t", "value": { "kind": "begin", "title": "x" } } }),
    );
    wire.borrow_mut().ended = true;
    session.pump(0);
    assert_eq!(session.progress().count(), 1, "what it said is still read");
    session.pump(0);
    assert!(session.ended().is_some());
}

#[test]
fn huge_and_negative_positions_from_the_server_are_dropped_not_overflowed() {
    let huge = json!([
        { "uri": uri("src/util.plain"), "range": { "start": { "line": u64::MAX, "character": 0 } } },
        { "uri": uri("src/util.plain"), "range": { "start": { "line": u64::from(u32::MAX), "character": 0 } } },
        { "uri": uri("src/util.plain"), "range": { "start": { "line": -1, "character": 0 } } },
        { "uri": uri("src/util.plain"), "range": { "start": { "line": 0, "character": 4 } } },
        { "uri": 5, "range": {} },
        { "range": {} },
        "not a location",
    ]);
    let outline =
        json!([{ "name": 1, "kind": "x", "selectionRange": { "start": { "line": u64::MAX } } }]);
    let (mut session, wire) = started::<Plain>(
        HashMap::from([
            ("textDocument/definition", huge.clone()),
            ("textDocument/references", huge),
            ("textDocument/documentSymbol", outline),
        ]),
        json!({}),
    );
    let at = json!({ "path": "src/main.plain", "line": 1, "col": 0 });
    let answer = tools::call(&mut session, &files(), "definition", &at, SHORT).expect("answer");
    assert_eq!(answer["count"], 1);
    let answer = tools::call(&mut session, &files(), "references", &at, SHORT).expect("answer");
    assert_eq!(answer["count"], 7);
    assert_eq!(answer["files"][0]["count"], 1);
    let answer = tools::call(
        &mut session,
        &files(),
        "symbols",
        &json!({ "path": "src/util.plain" }),
        SHORT,
    )
    .expect("answer");
    assert_eq!(
        answer["symbols"][0],
        json!({ "name": "", "kind": "symbol", "line": u64::MAX, "depth": 0 })
    );

    let diagnostic = json!({ "range": { "start": { "line": u64::MAX, "character": 1 }, "end": { "line": u64::MAX } }, "severity": 99 });
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.plain"), "diagnostics": [diagnostic] } }),
    );
    let answer =
        tools::call(&mut session, &files(), "diagnostics", &json!({}), SHORT).expect("answer");
    assert_eq!(answer["files"][0]["items"][0]["line"], u64::MAX);
    assert_eq!(answer["files"][0]["items"][0]["severity"], "error");
    let params = json!({ "args": { "path": "src/main.plain", "rev": 1 } });
    let answer = editor::call(
        &mut session,
        &files(),
        "diagnostics",
        "src/main.plain",
        &params,
    )
    .expect("answer");
    assert_eq!(
        answer["items"],
        json!([]),
        "a range it cannot say is left out"
    );
}

#[test]
fn a_definition_flood_is_cut_to_the_most_places() {
    let place = json!({ "uri": uri("src/util.plain"), "range": { "start": { "line": 0, "character": 4 } } });
    let flood = Value::Array(vec![place; tools::MAX_PLACES * 3]);
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([("textDocument/definition", flood)]),
        json!({}),
    );
    let at = json!({ "path": "src/main.plain", "line": 1, "col": 0 });
    let answer = tools::call(&mut session, &files(), "definition", &at, SHORT).expect("answer");
    assert_eq!(answer["count"], tools::MAX_PLACES);
}

#[test]
fn malformed_tool_arguments_are_refused_with_a_reason() {
    let (mut session, wire) = plain();
    let refused: &[(&str, Value)] = &[
        ("status", json!([1])),
        ("status", json!("x")),
        ("status", json!({ "path": "a" })),
        ("hover", json!(null)),
        ("hover", json!({ "path": 7, "line": 1, "col": 0 })),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": 0, "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": -1, "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": 1.5, "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": "1", "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": 1e30, "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": 99, "col": 0 }),
        ),
        ("hover", json!({ "path": "src/main.plain", "line": 1 })),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": 1, "col": -1 }),
        ),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": 1, "symbol": "absent" }),
        ),
        (
            "hover",
            json!({ "path": "src/main.plain", "line": 1, "symbol": 3 }),
        ),
        (
            "hover",
            json!({ "path": "../outside.plain", "line": 1, "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "C:/outside.plain", "line": 1, "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "/etc/passwd.plain", "line": 1, "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "src\\..\\..\\x.plain", "line": 1, "col": 0 }),
        ),
        (
            "hover",
            json!({ "path": "src/missing.plain", "line": 1, "col": 0 }),
        ),
        ("hover", json!({ "path": "", "line": 1, "col": 0 })),
        (
            "definition",
            json!({ "path": "src/main.plain", "line": 1, "col": 0, "kind": "all" }),
        ),
        (
            "references",
            json!({ "path": "src/main.plain", "line": 1, "col": 0, "includeDeclaration": "yes" }),
        ),
        ("symbols", json!({ "path": "src/main.plain", "query": "x" })),
        ("symbols", json!({ "query": 5 })),
        ("diagnostics", json!({ "path": "../x.plain" })),
        ("diagnostics", json!({ "__proto__": { "path": "x" } })),
        (
            "hover",
            json!({ "__proto__": {}, "path": "src/main.plain", "line": 1, "col": 0 }),
        ),
    ];
    for (name, args) in refused {
        let answer = tools::call(&mut session, &files(), name, args, SHORT);
        assert!(answer.is_err(), "{name} {args}: {answer:?}");
    }
    assert!(
        sent(&wire, "textDocument/hover").is_empty(),
        "nothing asked"
    );
    assert!(session.ended().is_none());
}

#[test]
fn a_column_past_the_line_and_a_symbol_of_many_bytes_are_passed_as_given() {
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/hover", json!({ "contents": [] }))]),
        json!({}),
    );
    let answer = tools::call(
        &mut session,
        &files(),
        "hover",
        &json!({ "path": "src/main.plain", "line": 1, "col": u32::MAX }),
        SHORT,
    )
    .expect("answer");
    assert_eq!(answer["found"], false);
    assert_eq!(
        sent(&wire, "textDocument/hover")[0]["params"]["position"]["character"],
        u32::MAX
    );
}

#[test]
fn malformed_editor_calls_are_refused() {
    let (mut session, _wire) = plain();
    for params in [
        json!(null),
        json!({ "args": null }),
        json!({ "args": { "path": "src/main.plain", "position": { "line": 0, "col": 0 } } }),
        json!({ "args": { "path": "src/main.plain", "position": { "line": "1", "col": 0 } } }),
        json!({ "args": { "path": "src/main.plain", "position": { "line": 1, "col": -4 } } }),
        json!({ "args": { "path": "src/main.plain", "position": { "line": 1e40, "col": 0 } } }),
    ] {
        let answer = editor::call(
            &mut session,
            &files(),
            "definition",
            "src/main.plain",
            &params,
        );
        assert!(answer.is_err(), "{params}: {answer:?}");
    }
    for params in [
        json!({ "args": { "path": 5 } }),
        json!({ "args": { "path": "src/../../x.plain" } }),
        json!({ "args": "src/main.plain" }),
    ] {
        assert!(editor::source_path::<Plain>(&params).is_err(), "{params}");
    }
}

#[test]
fn hover_contents_of_every_shape_become_markdown() {
    assert_eq!(tools::hover_markdown(&json!(null)), "");
    assert_eq!(tools::hover_markdown(&json!(5)), "");
    assert_eq!(
        tools::hover_markdown(&json!([{ "language": "rust", "value": "fn f()" }, "", "doc", 7])),
        "```rust\nfn f()\n```\n\ndoc"
    );
    assert_eq!(tools::hover_markdown(&json!({ "kind": "markdown" })), "");
    assert_eq!(tools::kind_name(0), "symbol");
    assert_eq!(tools::kind_name(u64::MAX), "symbol");
    assert_eq!(tools::kind_name(26), "type parameter");
    assert_eq!(tools::severity_name(Some(4)), "hint");
    assert_eq!(tools::severity_name(Some(3)), "info");
    assert_eq!(tools::severity_name(None), "error");
}
