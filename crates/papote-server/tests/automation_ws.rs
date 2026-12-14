//! The person's `automation.*` methods over the socket: routed to the core's automations, and
//! a plugin's own requests of the family are no methods of the shell's.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use serde_json::json;

#[tokio::test]
async fn the_shell_reaches_approve_run_now_and_revoke_and_nothing_else() {
    let (port, _provider) = start().await;
    let mut shell = Client::connect(port).await;
    shell.call("hello", json!({ "api": 1 })).await;
    let named = json!({ "workspace": "dev", "plugin": "dashboard", "key": "p1", "hash": "h" });
    // No plugin listed that automation: nothing to approve, nothing to run.
    for method in ["automation.approve", "automation.runNow"] {
        let answer = shell.call(method, named.clone()).await;
        assert_eq!(answer["error"]["code"], -32001, "{method}: {answer}");
    }
    let bad = shell
        .call("automation.approve", json!({ "key": "p1" }))
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
    // Turning off what is not on is done.
    let off = json!({ "workspace": "dev", "plugin": "dashboard", "key": "p1" });
    let revoked = shell.call("automation.revoke", off).await;
    assert_eq!(revoked["result"], json!({}), "{revoked}");
    // What a plugin's backend asks the core is not the shell's to send.
    for method in ["automation.sync", "automation.state", "automation.stop"] {
        let answer = shell.call(method, json!({ "automations": [] })).await;
        assert_eq!(answer["error"]["code"], -32601, "{method}: {answer}");
    }
}
