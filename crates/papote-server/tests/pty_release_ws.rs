//! A terminal stream lasts only while what let it attach holds: it ends with `pty.detached` when
//! its plugin's last view closes on its connection, and its input is then refused; and one
//! connection holds a bounded number of streams.

use crate::pty_ws::{attach, client, code, next_pty, server, session, until};
use papote_server::pty_methods::MAX_STREAMS_PER_CONNECTION;
use serde_json::json;

const VIEW: &str = "shell.tab:terminal";

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_ends_once_its_plugins_last_view_closes() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let id = session.id().to_string();
    let mut c = client(server.port, "term").await;
    let r = c.call("pty.attach", attach("term", VIEW, &id, None)).await;
    let stream = r["result"]["stream"].clone();
    assert!(stream.is_string(), "{r}");

    let closed = c
        .call(
            "plugin.viewClosed",
            json!({ "workspace": "default", "plugin": "term" }),
        )
        .await;
    assert!(closed.get("error").is_none(), "{closed}");
    loop {
        let m = next_pty(&mut c).await;
        if m["method"] == "pty.detached" {
            assert_eq!(m["params"]["stream"], stream, "{m}");
            break;
        }
    }
    until("the seat to go", || session.seats() == 0).await;
    let typed = c
        .call("pty.input", json!({ "stream": stream, "data": "bHMK" }))
        .await;
    assert_eq!(code(&typed), -32001, "{typed}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_connection_holds_a_bounded_number_of_streams() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let id = session.id().to_string();
    let mut c = client(server.port, "term").await;
    let mut p = attach("term", VIEW, &id, None);
    p["mode"] = json!("view");
    for n in 0..MAX_STREAMS_PER_CONNECTION {
        let r = c.call("pty.attach", p.clone()).await;
        assert!(r["result"]["stream"].is_string(), "attach {n}: {r}");
    }
    let over = c.call("pty.attach", p.clone()).await;
    assert_eq!(code(&over), -32602, "{over}");
    // Another connection is not held back by this one's.
    let mut other = client(server.port, "term").await;
    let r = other.call("pty.attach", p).await;
    assert!(r["result"]["stream"].is_string(), "{r}");
}
