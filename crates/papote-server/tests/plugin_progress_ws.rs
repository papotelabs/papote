//! A view's `plugin.call` asked with `progress: true` hears its handler's progress on the same
//! connection, as `plugin.callProgress` naming the request, before the answer; one asked
//! without gets none. Node must be on the PATH: the plugin is the host crate's `progress/waiter`
//! fixture.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::json;
use std::path::PathBuf;

fn waiter() -> Catalog {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../papote-plugin-host/tests/fixtures/progress");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

#[tokio::test]
async fn progress_reaches_the_connection_that_asked_before_the_answer() {
    let (port, _) = start_with(waiter()).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let call = json!({ "workspace": "default", "plugin": "waiter", "handler": "work",
        "args": { "everyMs": 300, "forMs": 900 }, "progress": true });
    let id = c.send("plugin.call", call).await;
    let mut heard = Vec::new();
    let answer = loop {
        let msg = c.recv_within(std::time::Duration::from_secs(20)).await;
        if msg["id"] == id {
            break msg;
        }
        if msg["method"] == "plugin.callProgress" {
            heard.push(msg["params"].clone());
        }
    };
    assert_eq!(
        answer["result"]["value"],
        json!({ "done": true, "reports": 3 }),
        "{answer}"
    );
    assert_eq!(heard.len(), 3, "{heard:?}");
    assert_eq!(
        heard[2],
        json!({ "requestId": id, "progress": 3.0, "total": 3.0, "message": "step 3 of 3" })
    );

    // Without `progress`: no token reaches the plugin, nothing comes back.
    let plain = c
        .call(
            "plugin.call",
            json!({ "workspace": "default", "plugin": "waiter", "handler": "meta" }),
        )
        .await;
    assert_eq!(plain["result"]["value"], json!(null), "{plain}");
    assert!(
        !c.notes.iter().any(|m| m["method"] == "plugin.callProgress"),
        "{:?}",
        c.notes
    );
}
