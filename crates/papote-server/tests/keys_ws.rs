//! Settings › Keyboard shortcuts over the socket: `keys.list`, `keys.set` (canonical keys, a
//! **Replace** in one change, refusals that change nothing) and `keys.reset`, kept across a
//! restart.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn bindings_are_set_refused_reset_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let server = start_on(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    let listed = c.call("keys.list", json!({})).await;
    assert_eq!(
        listed["result"],
        json!({ "bindings": [], "reserved": ["Mod+K", "Ctrl+K", "Mod+,", "Ctrl+,", "Esc"] }),
        "{listed}"
    );

    let set = c
        .call(
            "keys.set",
            json!({ "bindings": [
                { "owner": "files", "command": "open", "keys": ["Shift+Mod+p"] },
                { "owner": "git", "command": "commit", "keys": ["Mod+Enter"] } ] }),
        )
        .await;
    assert_eq!(
        set["result"]["bindings"],
        json!([
            { "owner": "files", "command": "open", "keys": ["Mod+Shift+P"] },
            { "owner": "git", "command": "commit", "keys": ["Mod+Enter"] } ]),
        "{set}"
    );

    // A reserved key refuses the whole change: Git keeps its key.
    let refused = c
        .call(
            "keys.set",
            json!({ "bindings": [
                { "owner": "git", "command": "commit", "keys": [] },
                { "owner": "files", "command": "find", "keys": ["Ctrl+k"] } ] }),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("reserved"),
        "{refused}"
    );
    let unknown_field = c
        .call(
            "keys.set",
            json!({ "bindings": [{ "owner": "git", "command": "commit", "keys": [], "scope": "global" }] }),
        )
        .await;
    assert_eq!(unknown_field["error"]["code"], -32602, "{unknown_field}");

    let reset = c
        .call(
            "keys.reset",
            json!({ "commands": [{ "owner": "files", "command": "open" }] }),
        )
        .await;
    assert_eq!(
        reset["result"]["bindings"],
        json!([{ "owner": "git", "command": "commit", "keys": ["Mod+Enter"] }]),
        "{reset}"
    );

    // The person's, not the session's: a restart keeps them.
    server.accept.abort();
    drop(c);
    let again = start_on(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut c = Client::connect(again.port).await;
    c.hello().await;
    let listed = c.call("keys.list", json!({})).await;
    assert_eq!(
        listed["result"]["bindings"],
        json!([{ "owner": "git", "command": "commit", "keys": ["Mod+Enter"] }])
    );
    let reset = c.call("keys.reset", json!({ "owners": ["git"] })).await;
    assert_eq!(reset["result"]["bindings"], json!([]), "{reset}");
}
