//! `shell.link` over the WebSocket, with the host crate's `teller` fixture (Node on the PATH),
//! which owns `tell:` links: `link.resolve` answers one result per link, in order, through the
//! owner, and a backend's `linksChanged` reaches the plugins topic's watchers as `link.changed`.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::json;
use std::path::PathBuf;

fn teller_catalog() -> Catalog {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../papote-plugin-host/tests/fixtures/events");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

#[tokio::test]
async fn links_resolve_through_their_owner_in_the_order_asked() {
    let (port, _provider) = start_with(teller_catalog()).await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    let links = json!(["tell:a", "file:src/main.rs#3", "no scheme", "tell:b"]);
    let resolved = c
        .call(
            "link.resolve",
            json!({ "workspace": "default", "links": links }),
        )
        .await;
    assert_eq!(
        resolved["result"]["results"],
        json!([
            { "error": "not-found", "message": "No tell:a.", "plugin": "teller", "offeredBy": [] },
            { "error": "no-owner", "scheme": "file", "offeredBy": [] },
            { "error": "invalid", "message": "a link starts with its scheme, as in file:",
              "offeredBy": [] },
            { "error": "not-found", "message": "No tell:b.", "plugin": "teller", "offeredBy": [] },
        ]),
        "{resolved}"
    );

    let many = vec!["tell:a"; 201];
    let refused = c
        .call(
            "link.resolve",
            json!({ "workspace": "default", "links": many }),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let ghost = c
        .call("link.resolve", json!({ "workspace": "ghost", "links": [] }))
        .await;
    assert_eq!(ghost["error"]["code"], -32001, "{ghost}");
}

#[tokio::test]
async fn links_changed_reaches_the_watchers_of_the_plugins_topic() {
    let (port, _provider) = start_with(teller_catalog()).await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c.call("sub", json!({ "topic": "workspace/default/plugins" }))
        .await;
    let args = json!({ "schemes": ["tell", "file"] });
    let call = json!({ "workspace": "default", "plugin": "teller", "handler": "change_links",
        "args": args });
    c.call("plugin.call", call).await;
    let changed = c.notification("link.changed").await;
    assert_eq!(
        changed["params"],
        json!({ "workspace": "default", "plugin": "teller", "schemes": ["tell"] })
    );
}
