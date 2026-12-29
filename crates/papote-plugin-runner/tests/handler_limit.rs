//! A handler call's limit through the real runner: the one the core gives in
//! `params._meta["papote/limitMs"]` replaces the runner's handler limit, so a call the core
//! waits on for long (a worktree's end, 120 s) is not cut at 15 s; a call without it keeps the
//! handler limit. The call waits on the core (a `run.list` the test answers late), the wait the
//! runner bounds by the call's limit and a little slack.

use crate::common;

use std::time::{Duration, Instant};

use common::{Lab, Runner};
use serde_json::{Value, json};

/// The runner's handler limit in these tests: far below the waits they make.
const HANDLER_MS: u64 = 300;

/// A runner whose handler limit is [`HANDLER_MS`], initialized, and its lab, kept for as long.
async fn runner() -> (Lab, Runner) {
    let lab = Lab::new();
    let mut config = lab.config();
    config.limits.handler_call_ms = HANDLER_MS;
    let mut r = Runner::start(&config).await;
    r.request("initialize", json!({})).await;
    (lab, r)
}

/// Sends the handler call `runs` (id 900), which asks the core `run.list`, with `meta` as its
/// `_meta`; returns the runner's `run.list` request.
async fn ask_runs(r: &mut Runner, meta: Option<Value>) -> Value {
    let mut args = json!({ "method": "run.list", "params": {} });
    if let Some(meta) = meta {
        args["_meta"] = meta;
    }
    let call = json!({ "jsonrpc": "2.0", "id": 900, "method": "runs", "params": args });
    r.send_raw(&call.to_string()).await;
    let asked = r.next_value().await;
    assert_eq!(asked["method"], "run.list", "{asked}");
    asked
}

#[tokio::test]
async fn a_handler_call_with_a_longer_limit_is_not_cut_at_the_handler_limit() {
    let (_lab, mut r) = runner().await;
    let asked = ask_runs(&mut r, Some(json!({ "papote/limitMs": 30_000 }))).await;
    // Well past the handler limit and the slack for a host wait (1 s).
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let answer = json!({ "jsonrpc": "2.0", "id": asked["id"], "result": { "runs": [] } });
    r.send_raw(&answer.to_string()).await;
    let answered = r.next_value().await;
    assert_eq!(answered["id"], 900, "{answered}");
    assert_eq!(answered["result"], json!({ "runs": [] }), "{answered}");
    r.stop().await;
}

#[tokio::test]
async fn a_handler_call_without_a_limit_keeps_the_handler_limit() {
    let (_lab, mut r) = runner().await;
    let started = Instant::now();
    ask_runs(&mut r, None).await;
    // Never answered: the runner ends the call at its handler limit and the slack. Its
    // component is started again, so it first has the core end what that instance left in the
    // tray; then the call's failure.
    let reset = r.next_value().await;
    assert_eq!(reset["method"], "background.reset", "{reset}");
    assert!(reset.get("id").is_none(), "a notification: {reset}");
    let answered = r.next_value().await;
    let took = started.elapsed();
    assert_eq!(answered["id"], 900, "{answered}");
    assert_eq!(answered["error"]["code"], -32005, "{answered}");
    assert_eq!(answered["error"]["data"]["reason"], "timeout", "{answered}");
    assert!(
        took >= Duration::from_millis(HANDLER_MS) && took < Duration::from_secs(10),
        "ended after {took:?}"
    );
    r.stop().await;
}
