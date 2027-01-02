//! The relays: what a component may list, the params a relayed call passes on, and a call
//! answered by the router while the loop never sees it.

use super::*;
use crate::incoming::Incoming;
use crate::state::{Captured, Lines};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::mpsc::UnboundedReceiver;

/// The `initialize` answer of a component listing `relays`.
fn initialized(relays: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": 0, "result": { "protocolVersion": "2025-06-18",
        "_meta": { RELAYS_META: relays } } })
    .to_string()
}

fn unshare() -> Value {
    json!({ "method": "page.unshare", "request": "browser.unshare",
        "keys": ["tab", "conversation"], "required": ["tab"], "with": { "v": 1 } })
}

fn relays(listed: Value) -> Relays {
    let relays = Relays::default();
    relays.learn(&initialized(listed), Duration::from_secs(15));
    relays
}

fn call(id: Value, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

#[test]
fn only_browser_requests_of_calls_that_are_not_the_protocols_are_kept() {
    let listed = json!([
        unshare(),
        { "method": "tools/call", "request": "browser.read" },
        { "method": "initialize", "request": "browser.status" },
        { "method": "page.run", "request": "run.start" },
        { "method": "page.x", "request": "browser.x", "keys": ["a"], "required": ["b"] },
        { "method": "page.y", "request": "browser.y", "keys": ["_meta"] },
        { "method": "page.z", "request": "browser.z", "keys": [1] },
        { "method": "page.w", "request": "browser.w", "with": [] },
        { "method": 3, "request": "browser.w" },
        { "method": "page.tabs", "request": "browser.tabs" },
    ]);
    let r = relays(listed);
    let table = r.table.read().unwrap_or_else(|p| p.into_inner());
    let mut kept: Vec<&String> = table.entries.keys().collect();
    kept.sort();
    assert_eq!(kept, ["page.tabs", "page.unshare"]);
    drop(table);
    // An answer listing none, or a handshake that fails, keeps none: every call is the
    // component's.
    r.learn(
        r#"{"jsonrpc":"2.0","id":0,"result":{}}"#,
        Duration::from_secs(1),
    );
    assert!(r.take(&call(json!(1), "page.tabs", json!({}))).is_none());
    let too_many: Vec<Value> = (0..=MOST_RELAYS)
        .map(|n| json!({ "method": format!("page.m{n}"), "request": "browser.tabs" }))
        .collect();
    let r = relays(json!(too_many));
    let count = r.table.read().map(|t| t.entries.len()).unwrap_or_default();
    assert_eq!(count, MOST_RELAYS);
}

#[test]
fn a_relayed_call_passes_on_its_keys_and_the_relays_own_values_only() {
    let r = relays(json!([unshare()]));
    let passed = |params: Value| -> Result<Value, (i64, String)> {
        let job = r.take(&call(json!(4), "page.unshare", params));
        let job = job.ok_or((0, "not relayed".to_owned()))?;
        job.call.map(|(request, params)| {
            assert_eq!(request, "browser.unshare");
            params
        })
    };
    // The host's `_meta` is not a param; the limit in it is the call's.
    let given = json!({ "tab": "t1", "conversation": null,
        "_meta": { "papote/actsForPerson": true } });
    assert_eq!(passed(given), Ok(json!({ "v": 1, "tab": "t1" })));
    let refused = |params: Value| passed(params).err();
    assert_eq!(
        refused(json!({ "tab": "t1", "owner": "person" })),
        Some((-32602, "page.unshare: unknown parameter owner".into()))
    );
    assert_eq!(
        refused(json!({ "tab": null })),
        Some((-32602, "page.unshare: tab is required".into()))
    );
    assert_eq!(
        refused(json!(["t1"])),
        Some((-32602, "page.unshare: the params must be an object".into()))
    );
    let limited = json!({ "tab": "t1", "_meta": { "papote/limitMs": 2500 } });
    let job = r.take(&call(json!(5), "page.unshare", limited));
    assert_eq!(job.map(|j| j.limit), Some(Duration::from_millis(2500)));
    let job = r.take(&call(json!(6), "page.unshare", json!({ "tab": "t1" })));
    assert_eq!(job.map(|j| j.limit), Some(Duration::from_secs(15)));
}

#[test]
fn only_a_request_with_a_number_id_is_relayed_and_never_more_than_at_once() {
    let r = relays(json!([unshare()]));
    let params = json!({ "tab": "t1" });
    let notification = json!({ "jsonrpc": "2.0", "method": "page.unshare", "params": params });
    assert!(r.take(&notification).is_none());
    assert!(
        r.take(&call(json!("a"), "page.unshare", params.clone()))
            .is_none()
    );
    assert!(
        r.take(&call(json!(1), "page.other", params.clone()))
            .is_none()
    );
    let running: Vec<Job> = (0..AT_ONCE as u64)
        .filter_map(|n| r.take(&call(json!(n), "page.unshare", params.clone())))
        .collect();
    assert_eq!(running.len(), AT_ONCE);
    // All busy: the component answers this one, in its turn.
    assert!(
        r.take(&call(json!(99), "page.unshare", params.clone()))
            .is_none()
    );
    drop(running);
    assert!(r.take(&call(json!(100), "page.unshare", params)).is_some());
}

/// A core over a channel the test writes, its lines captured, the relays listed.
fn routed() -> (
    Arc<Core>,
    DuplexStream,
    UnboundedReceiver<Incoming>,
    Captured,
) {
    let (lines, captured) = Lines::captured();
    let core = Core::new(lines);
    core.relays()
        .learn(&initialized(json!([unshare()])), Duration::from_secs(15));
    let (to_runner, from_core) = tokio::io::duplex(1 << 16);
    let rx = core.route(BufReader::new(from_core).lines(), |_| {});
    (core, to_runner, rx, captured)
}

/// The first line `captured` holds that `pick` matches, once there is one.
async fn sent(captured: &Captured, pick: impl Fn(&Value) -> bool) -> Value {
    loop {
        let found = captured
            .lines()
            .iter()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| pick(v));
        if let Some(found) = found {
            return found;
        }
        tokio::task::yield_now().await;
    }
}

async fn write(to_runner: &mut DuplexStream, message: Value) {
    let line = format!("{message}\n");
    to_runner
        .write_all(line.as_bytes())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test]
async fn a_relayed_call_is_answered_by_the_router_and_never_reaches_the_component() {
    let (_core, mut to_runner, mut rx, captured) = routed();
    let person = json!({ "tab": "t1", "_meta": { "papote/actsForPerson": true } });
    write(&mut to_runner, call(json!(7), "page.unshare", person)).await;
    // The request goes to the core for the call being served: its own id.
    let request = sent(&captured, |v| v["method"] == "browser.unshare").await;
    assert_eq!(
        request["params"],
        json!({ "serving": 7, "params": { "v": 1, "tab": "t1" } })
    );
    let answer = json!({ "tabs": [], "active": null });
    write(
        &mut to_runner,
        json!({ "jsonrpc": "2.0", "id": request["id"], "result": answer }),
    )
    .await;
    let answered = sent(&captured, |v| v["id"] == 7).await;
    assert_eq!(answered["result"], answer);
    // A refusal is the component's `-32002`, in the core's words.
    write(
        &mut to_runner,
        call(json!(8), "page.unshare", json!({ "tab": "t2" })),
    )
    .await;
    let request = sent(&captured, |v| {
        v["method"] == "browser.unshare" && v["params"]["serving"] == 8
    })
    .await;
    let refusal = json!({ "code": -32001, "message": "only the person's view manages tabs" });
    write(
        &mut to_runner,
        json!({ "jsonrpc": "2.0", "id": request["id"], "error": refusal }),
    )
    .await;
    let refused = sent(&captured, |v| v["id"] == 8).await;
    assert_eq!(
        refused["error"],
        json!({ "code": -32002, "message": "only the person's view manages tabs" })
    );
    // Bad params are answered at once, the core never asked.
    write(&mut to_runner, call(json!(9), "page.unshare", json!({}))).await;
    let invalid = sent(&captured, |v| v["id"] == 9).await;
    assert_eq!(invalid["error"]["code"], -32602);
    // Any other call is the component's, in order.
    write(&mut to_runner, call(json!(10), "page.open", json!({}))).await;
    drop(to_runner);
    let mut passed = Vec::new();
    while let Some(incoming) = rx.recv().await {
        passed.push(incoming.method().to_owned());
    }
    assert_eq!(passed, ["page.open"]);
}

/// A relayed request the core does not answer within the call's limit ends as a call that ran
/// past it.
#[tokio::test(start_paused = true)]
async fn a_relayed_call_past_its_limit_is_answered_timeout() {
    let (_core, mut to_runner, _rx, captured) = routed();
    let limited = json!({ "tab": "t1", "_meta": { "papote/limitMs": 1000 } });
    write(&mut to_runner, call(json!(11), "page.unshare", limited)).await;
    sent(&captured, |v| v["method"] == "browser.unshare").await;
    tokio::time::advance(Duration::from_millis(1001)).await;
    let answered = sent(&captured, |v| v["id"] == 11).await;
    assert_eq!(answered["error"]["data"]["reason"], "timeout");
}
