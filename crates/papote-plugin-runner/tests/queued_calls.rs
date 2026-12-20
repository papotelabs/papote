//! Calls queued behind a slow one, through the real runner: one that waited its turn for longer
//! than the core waits for its answer (`params._meta["papote/limitMs"]`, counted from the
//! runner's read of the line) is answered without being run, so the call behind it is served
//! at once; one the core still waits for is run.
//!
//! Each call is the handler `runs`, which asks the core `run.list` as soon as it runs and ends
//! when the test answers: a call that ran is seen by that request, and no test waits on a clock.

use crate::common;

use common::{Lab, Runner, text};
use serde_json::{Value, json};

/// A limit the core still waits under when the call's turn comes.
const WAITED_FOR_MS: u64 = 600_000;

/// Sends the handler call `runs` with `id`, which the core waits for `limit_ms` from now.
async fn send_runs(r: &mut Runner, id: u64, limit_ms: u64) {
    let call = json!({ "jsonrpc": "2.0", "id": id, "method": "runs", "params": {
        "method": "run.list", "params": {}, "_meta": { "papote/limitMs": limit_ms } } });
    r.send_raw(&call.to_string()).await;
}

/// The next line, which must be the `run.list` of a `runs` call that is running.
async fn running(r: &mut Runner) -> Value {
    let asked = r.next_value().await;
    assert_eq!(asked["method"], "run.list", "{asked}");
    asked
}

/// Answers `asked`, a running call's `run.list`: the call ends with that answer.
async fn end(r: &mut Runner, asked: &Value) {
    let answer = json!({ "jsonrpc": "2.0", "id": asked["id"], "result": { "runs": [] } });
    r.send_raw(&answer.to_string()).await;
}

/// The next line, which must be the answer of call `id`.
async fn answer_of(r: &mut Runner, id: u64) -> Value {
    let answered = r.next_value().await;
    assert_eq!(answered["id"], id, "{answered}");
    assert!(answered.get("method").is_none(), "{answered}");
    answered
}

#[tokio::test]
async fn a_queued_call_the_core_gave_up_on_is_not_run_and_the_next_is_served_at_once() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;
    assert_eq!(text(&r.tool("count", json!({})).await), "1");

    // The slow call: it holds the component until the test ends it.
    send_runs(&mut r, 900, WAITED_FOR_MS).await;
    let slow = running(&mut r).await;
    // Behind it: a call the core waits no time for, so its caller is gone whenever its turn
    // comes; then one the core still waits for. A positive limit running out in the queue is
    // covered by `serve`'s unit tests, with the instants given.
    send_runs(&mut r, 901, 0).await;
    send_runs(&mut r, 902, WAITED_FOR_MS).await;
    end(&mut r, &slow).await;
    assert_eq!(
        answer_of(&mut r, 900).await["result"],
        json!({ "runs": [] })
    );

    // The dead call is answered next, without having run: had it run, its `run.list` would
    // come first, and the call behind would wait until that was answered or timed out.
    let dead = answer_of(&mut r, 901).await;
    assert_eq!(dead["error"]["code"], -32005, "{dead}");
    assert_eq!(dead["error"]["data"]["reason"], "timeout", "{dead}");

    // The call behind it is the very next thing the runner does.
    let live = running(&mut r).await;
    end(&mut r, &live).await;
    assert_eq!(
        answer_of(&mut r, 902).await["result"],
        json!({ "runs": [] })
    );

    // Nothing ran past a limit: the component was not started again, its state is whole.
    assert_eq!(text(&r.tool("count", json!({})).await), "2");
    assert!(r.log_shows("runs not run: it waited").await, "{}", r.log());
    r.stop().await;
}

/// A call the core gave no limit for (an older core) is run however long it queued, as before.
#[tokio::test]
async fn a_queued_call_without_a_limit_is_run_when_its_turn_comes() {
    let lab = Lab::new();
    let mut r = Runner::start(&lab.config()).await;
    r.request("initialize", json!({})).await;

    send_runs(&mut r, 900, WAITED_FOR_MS).await;
    let slow = running(&mut r).await;
    let plain = json!({ "jsonrpc": "2.0", "id": 901, "method": "runs",
        "params": { "method": "run.list", "params": {} } });
    r.send_raw(&plain.to_string()).await;
    end(&mut r, &slow).await;
    answer_of(&mut r, 900).await;

    let queued = running(&mut r).await;
    end(&mut r, &queued).await;
    assert_eq!(
        answer_of(&mut r, 901).await["result"],
        json!({ "runs": [] })
    );
    r.stop().await;
}
