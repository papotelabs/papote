//! A configuration lent for one pull, and the tools while the project loads or failed to.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::{Plain, Pulling, ROOT, SHORT, files, sent, server_says, started};
use crate::session::{Lend, Readiness};
use crate::tools;

fn pulled(wire: &std::rc::Rc<std::cell::RefCell<super::Wire>>, id: i64) -> Value {
    let answer = wire
        .borrow()
        .sent
        .iter()
        .find(|message| message["id"] == id && message.get("method").is_none())
        .cloned()
        .expect("answered");
    answer["result"][0].clone()
}

fn pull(id: i64) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "workspace/configuration", "params": { "items": [{ "section": "pulling" }] } })
}

#[test]
fn a_lent_configuration_answers_one_pull_then_the_kept_one_comes_back() {
    let (mut session, wire) =
        started::<Pulling>(HashMap::new(), json!({ "a": 1, "b": { "c": false } }));
    session.pin_config(json!({ "b": { "d": "pinned" } }));
    let told = sent(&wire, "workspace/didChangeConfiguration").len();

    session
        .lend_config(json!({ "b": { "c": true } }))
        .expect("lent");
    assert_eq!(session.lends(), 1);
    assert!(session.lend_waiting() && session.lend_unworked().is_some());
    assert_eq!(session.lend(), Some(Lend::Waiting));
    assert_eq!(
        sent(&wire, "workspace/didChangeConfiguration").len(),
        told + 1,
        "told, so it pulls"
    );

    server_says(&wire, pull(7));
    session.pump(0);
    assert_eq!(
        pulled(&wire, 7),
        json!({ "a": 1, "b": { "c": true, "d": "pinned" } }),
        "the patch over the kept configuration, pins included"
    );
    assert!(!session.lend_waiting(), "one pull only");
    assert!(
        matches!(session.lend(), Some(Lend::Unreturned(_))),
        "served, not returned"
    );
    assert_eq!(
        sent(&wire, "workspace/didChangeConfiguration").len(),
        told + 2,
        "told again at once, so it pulls the kept one back"
    );
    server_says(&wire, pull(8));
    session.pump(0);
    assert_eq!(
        pulled(&wire, 8),
        json!({ "a": 1, "b": { "c": false, "d": "pinned" } })
    );
    assert_eq!(session.lend(), Some(Lend::Returned));
    // Ended: a later pull gets the kept configuration, and nothing is told again.
    session.end_lend();
    assert_eq!(session.lend(), None);
    server_says(&wire, pull(9));
    session.pump(0);
    assert_eq!(pulled(&wire, 9)["b"]["c"], false);
    assert_eq!(
        sent(&wire, "workspace/didChangeConfiguration").len(),
        told + 2
    );

    session.set_readiness(Readiness::Loading("loading".into()));
    assert_eq!(session.lends(), 1, "a load still under way keeps its count");
    session.set_readiness(Readiness::Ready);
    assert_eq!(session.lends(), 0, "the bound is per load");
}

fn status(quiescent: bool) -> Value {
    json!({ "jsonrpc": "2.0", "method": "experimental/serverStatus", "params": { "health": "warning", "quiescent": quiescent, "message": "m" } })
}

#[test]
fn only_a_working_status_read_after_the_lent_configuration_was_served_shows_what_it_started() {
    let (mut session, wire) = started::<Pulling>(HashMap::new(), json!({}));
    session.lend_config(json!({ "x": true })).expect("lent");
    // Written before the server got the lent configuration: about what it did before.
    server_says(&wire, status(false));
    server_says(&wire, status(true));
    server_says(&wire, pull(7));
    session.pump(0);
    assert!(
        matches!(session.lend(), Some(Lend::Unreturned(_))),
        "served"
    );
    assert!(session.lend_unworked().is_some(), "nothing shown since");
    server_says(&wire, pull(8));
    server_says(&wire, status(true));
    session.pump(0);
    assert_eq!(session.lend(), Some(Lend::Returned));
    assert!(
        session.lend_unworked().is_some(),
        "a quiescent status shows no work"
    );
    server_says(&wire, status(false));
    session.pump(0);
    assert!(session.lend_unworked().is_none() && !session.quiescent());
}

#[test]
fn a_pull_already_on_its_way_when_a_configuration_is_lent_takes_it_and_the_next_returns_it() {
    let (mut session, wire) = started::<Pulling>(HashMap::new(), json!({ "x": false }));
    // The server pulled for a reason of its own; the plugin has not read that pull yet.
    server_says(&wire, pull(7));
    let told = sent(&wire, "workspace/didChangeConfiguration").len();
    session.lend_config(json!({ "x": true })).expect("lent");
    session.pump(0);
    assert_eq!(pulled(&wire, 7)["x"], true, "the pull read first is served");
    assert!(matches!(session.lend(), Some(Lend::Unreturned(_))));
    // The pulls the two notifications ask for: the first returns it, the next gets the kept one.
    assert_eq!(
        sent(&wire, "workspace/didChangeConfiguration").len(),
        told + 2
    );
    server_says(&wire, pull(8));
    server_says(&wire, pull(9));
    session.pump(0);
    assert_eq!(
        (pulled(&wire, 8)["x"].clone(), pulled(&wire, 9)["x"].clone()),
        (json!(false), json!(false))
    );
    assert_eq!(session.lend(), Some(Lend::Returned));
    assert_eq!(
        sent(&wire, "workspace/didChangeConfiguration").len(),
        told + 2,
        "served once, told nothing more"
    );
}

#[test]
fn completion_asks_again_while_the_project_loads_and_not_once_it_failed_to_load() {
    let mut host = files();
    host.0.insert("src/a.pull".to_owned(), "let x\n".to_owned());
    let (mut session, wire) = started::<Pulling>(HashMap::new(), json!({}));
    let params =
        json!({ "args": { "path": "src/a.pull", "rev": 2, "position": { "line": 1, "col": 4 } } });
    let complete = |session: &mut crate::session::Session<Pulling>| {
        crate::editor::call(session, &host, "completion", "src/a.pull", &params).expect("an answer")
    };
    session.set_readiness(Readiness::Loading("loading the project".into()));
    assert_eq!(
        complete(&mut session),
        json!({ "items": [], "rev": 2, "incomplete": true })
    );
    session.set_readiness(Readiness::Failed("it will not load".into()));
    assert_eq!(
        complete(&mut session),
        json!({ "items": [], "rev": 2 }),
        "asked again, it would be for ever"
    );
    assert!(
        sent(&wire, "textDocument/completion").is_empty(),
        "not asked"
    );
}

#[test]
fn a_server_that_reads_its_options_once_is_lent_nothing() {
    let (mut session, wire) = started::<Plain>(HashMap::new(), json!({}));
    assert!(session.lend_config(json!({ "x": true })).is_err());
    assert_eq!(session.lend(), None);
    assert!(sent(&wire, "workspace/didChangeConfiguration").is_empty());
    assert_eq!(session.lends(), 0);
}

#[test]
fn while_the_project_loads_a_question_waits_then_says_so_and_a_failed_load_is_refused() {
    let mut host = files();
    host.0.insert("src/a.pull".to_owned(), "let x\n".to_owned());
    let (mut session, wire) = started::<Pulling>(
        HashMap::from([("textDocument/hover", json!({ "contents": "the x" }))]),
        json!({}),
    );
    let hover = json!({ "path": "src/a.pull", "line": 1, "symbol": "x" });

    session.set_readiness(Readiness::Loading("loading the project".into()));
    let answer = tools::call(&mut session, &host, "hover", &hover, SHORT).expect("an answer");
    assert_eq!(answer["busy"], true, "{answer}");
    assert_eq!(
        answer["note"],
        "pulling-server is loading the project: call again in a few seconds"
    );
    assert!(
        sent(&wire, "textDocument/hover").is_empty(),
        "not asked: it would answer nothing"
    );
    let status = tools::call(&mut session, &host, "status", &json!({}), SHORT).expect("status");
    assert_eq!(
        (status["busy"].clone(), status["loading"].clone()),
        (json!(true), json!("loading the project"))
    );
    let diagnostics =
        tools::call(&mut session, &host, "diagnostics", &json!({}), SHORT).expect("diagnostics");
    assert!(
        diagnostics["note"]
            .as_str()
            .is_some_and(|note| note.contains("is loading the project")),
        "{diagnostics}"
    );

    session.set_readiness(Readiness::Failed("it will not load: here is why".into()));
    let refused = tools::call(&mut session, &host, "hover", &hover, SHORT).expect_err("refused");
    assert_eq!(refused, "it will not load: here is why");
    let status = tools::call(&mut session, &host, "status", &json!({}), SHORT).expect("status");
    assert_eq!(status["failed"], "it will not load: here is why");

    session.set_readiness(Readiness::Ready);
    let answer = tools::call(&mut session, &host, "hover", &hover, SHORT).expect("an answer");
    assert_eq!(answer["markdown"], "the x", "{answer}");
    assert_eq!(session.root(), ROOT);
}
