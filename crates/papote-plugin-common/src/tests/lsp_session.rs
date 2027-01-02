//! The session: initialisation, configuration, status, replies and files.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;

#[test]
fn initialize_sends_the_root_the_options_and_the_capabilities_of_the_kind_of_server() {
    let (session, wire) = started::<Pulling>(HashMap::new(), json!({ "a": 1 }));
    let init = sent(&wire, "initialize").remove(0);
    assert_eq!(init["params"]["rootUri"], "file:///C:/work/app");
    assert_eq!(init["params"]["initializationOptions"], json!({ "a": 1 }));
    assert_eq!(
        init["params"]["capabilities"]["workspace"],
        json!({
            "configuration": true,
            "symbol": { "symbolKind": { "valueSet": (1..=26).collect::<Vec<u32>>() } },
            "workspaceEdit": { "documentChanges": true, "resourceOperations": [] },
        })
    );
    assert_eq!(
        init["params"]["capabilities"]["experimental"]["serverStatusNotification"],
        true
    );
    assert_eq!(sent(&wire, "initialized").len(), 1);
    assert_eq!(session.server_version(), Some("1.2.3"));

    let (_session, wire) = started::<Plain>(HashMap::new(), json!({}));
    let init = sent(&wire, "initialize").remove(0);
    let kinds = json!({ "valueSet": (1..=26).collect::<Vec<u32>>() });
    assert_eq!(
        init["params"]["capabilities"]["workspace"],
        json!({ "symbol": { "symbolKind": kinds }, "workspaceEdit": { "documentChanges": true, "resourceOperations": [] } })
    );
    let text = &init["params"]["capabilities"]["textDocument"];
    assert_eq!(
        text["documentSymbol"]["hierarchicalDocumentSymbolSupport"],
        true
    );
    assert_eq!(text["documentSymbol"]["symbolKind"], kinds);
    assert!(text.get("documentHighlight").is_some());
    assert!(init["params"]["capabilities"].get("experimental").is_none());
}

#[test]
fn a_server_that_pulls_its_configuration_gets_it_for_its_section_and_when_it_changes() {
    let (mut session, wire) = started::<Pulling>(HashMap::new(), json!({ "a": 1 }));
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 90, "method": "workspace/configuration", "params": { "items": [{ "section": "pulling" }, { "section": "other" }, {}] } }),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 91, "method": "window/workDoneProgress/create", "params": { "token": "t" } }),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 92, "method": "workspace/applyEdit", "params": {} }),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 93, "method": "unheard/of", "params": {} }),
    );
    session.pump(0);
    let answers: Vec<Value> = wire
        .borrow()
        .sent
        .iter()
        .filter(|m| m.get("method").is_none())
        .cloned()
        .collect();
    assert_eq!(answers[0]["result"], json!([{ "a": 1 }, null, { "a": 1 }]));
    assert_eq!(answers[1]["result"], Value::Null);
    assert_eq!(answers[2]["result"]["applied"], false);
    assert!(
        answers[2]["result"]["failureReason"]
            .as_str()
            .unwrap_or_default()
            .contains("Pull plugin")
    );
    assert_eq!(answers[3]["error"]["code"], -32601);

    session.configure(json!({ "a": 1 }));
    assert!(
        sent(&wire, "workspace/didChangeConfiguration").is_empty(),
        "unchanged"
    );
    session.configure(json!({ "a": 2 }));
    assert_eq!(sent(&wire, "workspace/didChangeConfiguration").len(), 1);
}

#[test]
fn a_pinned_part_of_the_configuration_outlives_every_new_configuration() {
    let pinned = json!({ "cargo": { "extraEnv": { "PIN": "1" } } });
    let config = crate::session::pinned_over(
        json!({ "a": 1, "cargo": { "extraEnv": { "X": "" }, "keep": true } }),
        &pinned,
    );
    assert_eq!(
        config,
        json!({ "a": 1, "cargo": { "extraEnv": { "X": "", "PIN": "1" }, "keep": true } })
    );
    assert_eq!(
        crate::session::pinned_over(json!({ "a": 1 }), &Value::Null),
        json!({ "a": 1 })
    );
    let (mut session, wire) = started::<Pulling>(HashMap::new(), config.clone());
    session.pin_config(pinned);
    assert!(
        sent(&wire, "workspace/didChangeConfiguration").is_empty(),
        "started with the pins: nothing changed"
    );
    // The settings change, the pin stays, even over a value that would replace it.
    session.configure(json!({ "a": 2, "cargo": { "extraEnv": { "PIN": "0" } } }));
    assert_eq!(sent(&wire, "workspace/didChangeConfiguration").len(), 1);
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 90, "method": "workspace/configuration", "params": { "items": [{ "section": "pulling" }] } }),
    );
    session.pump(0);
    let answer = wire
        .borrow()
        .sent
        .iter()
        .find(|m| m.get("method").is_none())
        .cloned()
        .expect("an answer");
    assert_eq!(
        answer["result"],
        json!([{ "a": 2, "cargo": { "extraEnv": { "PIN": "1" } } }])
    );
}

#[test]
fn a_server_that_reads_its_options_once_gets_nothing_for_its_sections() {
    let (mut session, wire) = started::<Plain>(HashMap::new(), json!({ "a": 1 }));
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": 90, "method": "workspace/configuration", "params": { "items": [{ "section": "plain" }, {}] } }),
    );
    session.pump(0);
    let answer = wire
        .borrow()
        .sent
        .iter()
        .find(|m| m.get("method").is_none())
        .cloned()
        .expect("an answer");
    assert_eq!(answer["result"], json!([null, null]));
    session.configure(json!({ "a": 2 }));
    assert!(sent(&wire, "workspace/didChangeConfiguration").is_empty());
}

#[test]
fn busy_follows_the_status_when_the_server_sends_it_and_progress_alone_otherwise() {
    let (mut session, wire) = started::<Pulling>(HashMap::new(), json!({}));
    assert!(session.busy(), "busy until it says it is quiescent");
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": "warning", "quiescent": true, "message": "no Cargo.toml" } }),
    );
    session.pump(0);
    assert!(!session.busy());
    assert_eq!(session.health(), Some("warning: no Cargo.toml"));
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "i", "value": { "kind": "begin", "title": "Indexing", "percentage": 0 } } }),
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "i", "value": { "kind": "report", "percentage": 40, "message": "3/9" } } }),
    );
    session.pump(0);
    assert!(session.busy());
    let progress = session.progress().next().cloned().expect("progress");
    assert_eq!(
        (
            progress.title.as_str(),
            progress.percentage,
            progress.message.as_deref()
        ),
        ("Indexing", Some(40), Some("3/9"))
    );
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "$/progress", "params": { "token": "i", "value": { "kind": "end" } } }),
    );
    session.pump(0);
    assert!(!session.busy());

    let (mut session, wire) = started::<Plain>(HashMap::new(), json!({}));
    assert!(!session.busy(), "idle until it reports work");
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": "error", "quiescent": false } }),
    );
    session.pump(0);
    assert!(
        !session.busy() && session.health().is_none(),
        "its status is not listened to"
    );
}

#[test]
fn an_unanswered_request_is_busy_and_cancelled_and_its_late_reply_dropped() {
    let (mut session, wire) = started::<Plain>(
        HashMap::from([("textDocument/hover", json!("silent"))]),
        json!({}),
    );
    let failure = session
        .request("textDocument/hover", json!({}), SHORT)
        .expect_err("no answer");
    assert_eq!(failure, Failure::Busy);
    let cancel = sent(&wire, "$/cancelRequest").remove(0);
    let id = cancel["params"]["id"].clone();
    server_says(
        &wire,
        json!({ "jsonrpc": "2.0", "id": id, "result": "late" }),
    );
    session.pump(0);
    // The late reply is not taken for the next request's.
    let next = session.request("textDocument/hover", json!({}), SHORT);
    assert_eq!(next, Err(Failure::Busy));
}

#[test]
fn content_modified_is_busy_and_other_errors_name_the_server() {
    let (mut session, _wire) = started::<Plain>(
        HashMap::from([("textDocument/hover", json!("busy"))]),
        json!({}),
    );
    assert_eq!(
        session.request("textDocument/hover", json!({}), SHORT),
        Err(Failure::Busy)
    );
    let failure = session
        .request("textDocument/other", json!({}), SHORT)
        .expect_err("an error");
    assert_eq!(
        failure,
        Failure::Error("plain-server answered an error to textDocument/other: unknown".to_owned())
    );
}

#[test]
fn failures_speak_for_their_server() {
    assert_eq!(
        Failure::Busy.message::<Pulling>(),
        "pulling-server is busy (indexing): call again in a few seconds"
    );
    assert_eq!(
        Failure::Busy.message::<Plain>(),
        "plain-server is busy (loading): call again in a few seconds"
    );
    assert_eq!(
        Failure::Ended("it exited".into()).message::<Plain>(),
        "plain-server stopped: it exited. The next call starts it again."
    );
    assert_eq!(Failure::Error("why".into()).message::<Plain>(), "why");
}

#[test]
fn a_stopped_server_says_so() {
    let (mut session, wire) = started::<Plain>(HashMap::new(), json!({}));
    wire.borrow_mut().ended = true;
    session.pump(0);
    assert!(session.ended().is_some());
    assert!(matches!(
        session.request("x", json!({}), SHORT),
        Err(Failure::Ended(_))
    ));
}

#[test]
fn files_are_opened_once_with_their_language_and_changed_when_the_disk_changes() {
    let (mut session, wire) = started::<Plain>(HashMap::new(), json!({}));
    let mut host = files();
    session.sync(&host, "src/main.plain").expect("opened");
    session.sync(&host, "src/main.plain").expect("same");
    let opens = sent(&wire, "textDocument/didOpen");
    assert_eq!(opens.len(), 1);
    assert_eq!(opens[0]["params"]["textDocument"]["languageId"], "plain");
    assert!(sent(&wire, "textDocument/didChange").is_empty());
    host.0
        .insert("src/main.plain".to_owned(), "run\n".to_owned());
    session.refresh(&host).expect("refreshed");
    let change = sent(&wire, "textDocument/didChange").remove(0);
    assert_eq!(change["params"]["textDocument"]["version"], 2);
    assert_eq!(sent(&wire, "textDocument/didSave").len(), 1);
    host.0.remove("src/main.plain");
    session.refresh(&host).expect("refreshed");
    assert_eq!(sent(&wire, "textDocument/didClose").len(), 1);
    assert!(!session.has_opened());
    assert!(
        session.sync(&host, "README.md").is_err(),
        "only the server's files are sent"
    );
}

#[test]
fn a_closed_file_keeps_its_diagnostics_only_for_a_server_that_does_not_forget_them() {
    for forgets in [true, false] {
        let diagnostic = json!({ "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } }, "message": "x" });
        let publish = json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri("src/main.plain"), "diagnostics": [diagnostic] } });
        let mut host = files();
        let kept = if forgets {
            let (mut session, wire) = started::<Plain>(HashMap::new(), json!({}));
            session.sync(&host, "src/main.plain").expect("opened");
            server_says(&wire, publish);
            session.pump(0);
            host.0.remove("src/main.plain");
            session.refresh(&host).expect("refreshed");
            session.diagnostics().len()
        } else {
            let (mut session, wire) = started::<Pulling>(HashMap::new(), json!({}));
            session.sync(&host, "src/main.plain").expect("opened");
            server_says(&wire, publish);
            session.pump(0);
            host.0.remove("src/main.plain");
            session.refresh(&host).expect("refreshed");
            session.diagnostics().len()
        };
        assert_eq!(kept, usize::from(!forgets));
    }
}
