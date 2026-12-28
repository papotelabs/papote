//! `pty.attach`'s `window`: a reloaded window's `hold` takes the hold from its own old
//! connection (not yet seen closed) at once, and from nobody else. On real shells, through the
//! helpers of `pty_ws`.

use crate::common::Client;
use crate::pty_ws::{LIMIT, attach, client, code, server, session, start};
use papote_terminal::session::Session;
use serde_json::{Value, json};

const VIEW: &str = "shell.tab:terminal";

/// Attaches `c` to `session` in `hold` mode as `window`; the answer's `result` or whole reply.
async fn open(c: &mut Client, session: &Session, window: Option<&str>) -> Value {
    let mut p = attach("term", VIEW, &session.id().to_string(), None);
    if let Some(w) = window {
        p["window"] = json!(w);
    }
    let r = c.call("pty.attach", p).await;
    let result = r["result"].clone();
    if result.is_object() {
        start(c, result["seq"].as_u64().unwrap()).await;
        return result;
    }
    r
}

fn holds(r: &Value) -> (bool, bool) {
    (
        r["holder"].as_bool().unwrap(),
        r["heldElsewhere"].as_bool().unwrap(),
    )
}

/// The next `pty.state` of `c` that says who holds.
async fn next_hold(c: &mut Client) -> (bool, bool) {
    loop {
        let m = match c.notes.iter().position(|m| m["method"] == "pty.state") {
            Some(i) => c.notes.remove(i).unwrap(),
            None => {
                let m = c.recv_within(LIMIT).await;
                c.notes.push_back(m);
                continue;
            }
        };
        let s = &m["params"];
        if let (Some(mine), Some(elsewhere)) = (s["holder"].as_bool(), s["heldElsewhere"].as_bool())
        {
            return (mine, elsewhere);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reloaded_window_holds_at_once_and_its_old_stream_views() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut old = client(server.port, "term").await;
    assert_eq!(
        holds(&open(&mut old, &session, Some("w-1")).await),
        (true, false)
    );
    // The old socket is still open: the server has not seen the reload.
    let mut fresh = client(server.port, "term").await;
    let r = open(&mut fresh, &session, Some("w-1")).await;
    assert_eq!(
        holds(&r),
        (true, false),
        "the same window holds at once: {r}"
    );
    assert_eq!(
        next_hold(&mut old).await,
        (false, true),
        "the old stream is demoted"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_window_or_no_window_is_still_a_viewer() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut a = client(server.port, "term").await;
    assert_eq!(
        holds(&open(&mut a, &session, Some("w-1")).await),
        (true, false)
    );
    let mut b = client(server.port, "term").await;
    assert_eq!(
        holds(&open(&mut b, &session, Some("w-2")).await),
        (false, true)
    );
    let mut c = client(server.port, "term").await;
    assert_eq!(holds(&open(&mut c, &session, None).await), (false, true));
    // A second widget of the same window and connection does not take it from the first.
    let mut a2 = client(server.port, "term").await;
    let r = open(&mut a2, &session, Some("w-2")).await;
    assert_eq!(holds(&r), (false, true), "{r}");
    let same = open(&mut a, &session, Some("w-1")).await;
    assert_eq!(
        holds(&same),
        (false, true),
        "the same connection's widget views: {same}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_malformed_window_id_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut a = client(server.port, "term").await;
    for bad in ["", "has space", "../x", &"w".repeat(65)] {
        let r = open(&mut a, &session, Some(bad)).await;
        assert_eq!(code(&r), -32602, "{bad:?}: {r}");
    }
}
