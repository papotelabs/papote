//! `plugin.runCommand`, `plugin.runMenuItem` and `plugin.search` over the WebSocket, with the
//! host crate's `teller` fixture (Node on the PATH): the shell names the entry, the core calls
//! its handler with the slot's params, answers a handler's `route` as a checked address, and
//! forwards the palette's `locale` to the search provider.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::path::PathBuf;

fn teller_catalog() -> Catalog {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../papote-plugin-host/tests/fixtures/events");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

async fn client() -> Client {
    let (port, _provider) = start_with(teller_catalog()).await;
    let mut c = Client::connect(port).await;
    c.call("hello", json!({ "api": 1 })).await;
    c
}

/// Runs teller's `go` command, whose handler answers the route `answer`.
async fn go(c: &mut Client, answer: Value) -> Value {
    let params = json!({ "workspace": "default", "plugin": "teller", "command": "go",
        "context": { "answer": answer } });
    c.call("plugin.runCommand", params).await
}

#[tokio::test]
async fn a_command_answers_the_address_of_its_route() {
    let mut c = client().await;
    let route = json!({ "tab": "tells", "path": ["a b"], "query": { "search": "foo" } });
    let r = go(&mut c, route.clone()).await;
    assert_eq!(
        r["result"]["route"], "/w/default/tells/a%20b?search=foo",
        "{r}"
    );
    assert_eq!(r["result"]["value"]["route"], route, "{r}");
    assert_eq!(
        r["result"]["value"]["got"],
        json!({ "workspace": "default", "command": "go", "context": { "answer": route } })
    );
    let none = go(&mut c, Value::Null).await;
    assert!(none["result"].get("route").is_none(), "{none}");
}

#[tokio::test]
async fn a_bad_route_fails_the_call_as_a_protocol_error() {
    let mut c = client().await;
    for bad in [
        json!({ "tab": "elsewhere" }),
        json!({ "tab": "tells", "path": [".."] }),
        json!({ "tab": "tells", "query": { "c": "c_x" } }),
        json!("/w/default/tells"),
    ] {
        let r = go(&mut c, bad.clone()).await;
        assert_eq!(r["error"]["code"], -32005, "{bad}: {r}");
        assert_eq!(r["error"]["data"]["reason"], "protocol", "{bad}: {r}");
    }
}

#[tokio::test]
async fn a_menu_item_is_called_with_its_place_and_item() {
    let mut c = client().await;
    let params = json!({ "workspace": "default", "plugin": "teller", "item": "go-here",
        "place": "teller.list", "context": { "answer": { "tab": "tells" }, "name": "x" } });
    let r = c.call("plugin.runMenuItem", params).await;
    assert_eq!(r["result"]["route"], "/w/default/tells", "{r}");
    assert_eq!(r["result"]["value"]["got"]["item"], "go-here", "{r}");
    assert_eq!(r["result"]["value"]["got"]["place"], "teller.list", "{r}");
}

/// Runs teller's `see-here`, an item of a conversation's own menu, with the facts the shell
/// gives there; its handler answers the route `answer`.
async fn see_here(c: &mut Client, answer: Value) -> (Value, Value) {
    let context = json!({ "answer": answer, "conversation": "c_1", "title": "Fix the tree",
        "workPlace": "own", "folder": ".papote/work/fix-the-tree" });
    let params = json!({ "workspace": "default", "plugin": "teller", "item": "see-here",
        "place": "conversation/item", "context": context });
    (c.call("plugin.runMenuItem", params).await, context)
}

#[tokio::test]
async fn a_conversations_menu_item_gets_its_facts_and_may_open_a_pane() {
    let mut c = client().await;
    let route = json!({ "tab": "tells", "pane": "side", "query": { "diff": "c_1" } });
    let (r, context) = see_here(&mut c, route).await;
    assert_eq!(
        r["result"]["route"], "/w/default/tells?pane=teller%3Aside&diff=c_1",
        "{r}"
    );
    assert_eq!(
        r["result"]["value"]["got"],
        json!({ "workspace": "default", "place": "conversation/item", "context": context,
            "item": "see-here" })
    );
    for bad in [
        json!({ "tab": "tells", "pane": "nope" }),
        json!({ "tab": "tells", "pane": "teller:side" }),
        json!({ "tab": "tells", "query": { "pane": "teller:side" } }),
    ] {
        let (r, _) = see_here(&mut c, bad.clone()).await;
        assert_eq!(r["error"]["code"], -32005, "{bad}: {r}");
        assert_eq!(r["error"]["data"]["reason"], "protocol", "{bad}: {r}");
    }
}

#[tokio::test]
async fn unknown_entries_are_not_found() {
    let mut c = client().await;
    let cmd = json!({ "workspace": "default", "plugin": "teller", "command": "nope" });
    let r = c.call("plugin.runCommand", cmd).await;
    assert_eq!(r["error"]["code"], -32001, "{r}");
    assert_eq!(r["error"]["data"]["reason"], "undeclared", "{r}");
    let item = json!({ "workspace": "default", "plugin": "teller", "item": "nope", "place": "p" });
    let r = c.call("plugin.runMenuItem", item).await;
    assert_eq!(r["error"]["data"]["reason"], "undeclared", "{r}");
    let ghost = json!({ "workspace": "default", "plugin": "ghost", "command": "go" });
    let r = c.call("plugin.runCommand", ghost).await;
    assert_eq!(r["error"]["data"]["reason"], "unknown-plugin", "{r}");
}

fn search(locale: Option<&str>, limit: u32) -> Value {
    let mut p = json!({ "workspace": "default", "plugin": "teller", "provider": "tells",
        "query": "rest", "seq": 3, "limit": limit, "context": { "route": "/w/default" } });
    if let Some(l) = locale {
        p["locale"] = json!(l);
    }
    p
}

#[tokio::test]
async fn search_forwards_the_locale() {
    let mut c = client().await;
    let r = c.call("plugin.search", search(Some("fr-CA"), 8)).await;
    assert_eq!(r["result"]["value"]["seq"], 3, "{r}");
    assert_eq!(
        r["result"]["value"]["got"],
        json!({ "workspace": "default", "query": "rest", "seq": 3, "limit": 8,
            "context": { "route": "/w/default" }, "locale": "fr-CA" })
    );
    let r = c.call("plugin.search", search(None, 8)).await;
    assert!(r["result"]["value"]["got"].get("locale").is_none(), "{r}");
    for bad in [search(Some("fr_CA"), 8), search(None, 0), search(None, 51)] {
        let r = c.call("plugin.search", bad.clone()).await;
        assert_eq!(r["error"]["code"], -32602, "{bad}: {r}");
    }
}
