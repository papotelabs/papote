//! Over the WebSocket: MCP servers behind their experimental switch (Settings › Experimental,
//! `mcpServers`, off by default). While it is off every `mcp.*` method but `mcp.list`,
//! `mcp.remove` and `mcp.enable` turning a link off answers `-32008` and no outside server is
//! reached; the links already made stay saved, on where they
//! were, and lend no tool to a turn; `papote.link_mcp` is refused in words that name the
//! switch. Turned on, they are connected to and lent again. The switch is saved in
//! `experimental.json` and told to every window as the other flags are.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;
use crate::mcp_links_ws::{Seen, draft, mcp_server};

use common::*;
use papote_core::link_mcp::MCP_SERVERS_OFF;
use papote_core::provider::ModelRequest;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_plugin_host::Catalog;
use papote_server::experimental::Experimental;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// A server whose flags are `data`'s `experimental.json` (none yet: the defaults, so MCP
/// servers off), its secret store unlocked.
async fn papote(data: &Path) -> Server {
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.secrets = Arc::new(MemorySecretStore::new(true));
    let (experimental, warning) = Experimental::load(data);
    assert_eq!(warning, None);
    stores.experimental = Arc::new(experimental);
    start_stores_bare(stores, Catalog::default()).await
}

async fn client(port: u16) -> Client {
    let mut c = Client::connect(port).await;
    c.hello().await;
    c
}

/// Sets the switch over the socket and returns the flags answered.
async fn switch(c: &mut Client, on: bool) -> Value {
    let set = json!({ "flag": "mcpServers", "enabled": on });
    let reply = c.call("experimental.set", set).await;
    assert_eq!(reply["result"]["mcpServers"], on, "{reply}");
    reply["result"].clone()
}

/// Adds the link `lab` to `default`, its tool `search` on.
async fn add_lab(c: &mut Client, port: u16) {
    let add = json!({ "draft": draft("lab", port, true), "tools": ["search"],
        "workspace": "default" });
    let added = c.call("mcp.add", add).await;
    assert_eq!(
        added["result"]["link"]["status"]["state"], "connected",
        "{added}"
    );
}

fn sent(seen: &Seen) -> usize {
    seen.lock().unwrap().len()
}

#[tokio::test]
async fn while_off_every_method_but_the_list_is_refused_and_no_server_is_reached() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let (port, seen) = mcp_server().await;
    let mut c = client(server.port).await;

    let flags = c.call("experimental.get", json!({})).await;
    assert_eq!(flags["result"]["mcpServers"], false, "off by default");

    let lab = json!({ "link": "lab" });
    for (method, params) in [
        ("mcp.test", json!({ "draft": draft("lab", port, true) })),
        (
            "mcp.add",
            json!({ "draft": draft("lab", port, true), "tools": ["search"],
                "workspace": "default" }),
        ),
        ("mcp.update", json!({ "draft": draft("lab", port, true) })),
        ("mcp.check", lab.clone()),
        (
            "mcp.enable",
            json!({ "workspace": "default", "link": "lab", "on": true }),
        ),
        (
            "mcp.setTool",
            json!({ "link": "lab", "tool": "search", "on": true }),
        ),
        ("mcp.signIn", lab.clone()),
        ("mcp.cancelSignIn", lab),
    ] {
        let refused = c.call(method, params).await;
        assert_eq!(refused["error"]["code"], -32008, "{method}: {refused}");
        assert_eq!(
            refused["error"]["data"],
            json!({ "flag": "mcpServers" }),
            "{method}"
        );
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("Settings › Experimental"), "{message}");
    }
    // The saved links are still read: the list and the topic answer, from the records alone.
    let listed = c.call("mcp.list", json!({})).await;
    assert_eq!(listed["result"], json!({ "links": [] }), "{listed}");
    let topic = c.resub("mcpLinks").await;
    assert_eq!(topic["snapshot"], json!({ "links": [] }), "{topic}");
    // A method that does not exist is not one of the feature's.
    let unknown = c.call("mcp.nope", json!({})).await;
    assert_eq!(unknown["error"]["code"], -32601, "{unknown}");
    // Taking a link's access away is not refused: here there is no such link.
    let off = json!({ "workspace": "default", "link": "lab", "on": false });
    for (method, params) in [
        ("mcp.enable", off),
        ("mcp.remove", json!({ "link": "lab" })),
    ] {
        let answered = c.call(method, params).await;
        assert_eq!(answered["error"]["code"], -32001, "{method}: {answered}");
    }
    assert_eq!(sent(&seen), 0, "nothing reached the server");
}

#[tokio::test]
async fn while_off_a_saved_link_can_still_be_turned_off_and_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let (port, seen) = mcp_server().await;
    let mut c = client(server.port).await;
    switch(&mut c, true).await;
    add_lab(&mut c, port).await;
    switch(&mut c, false).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let connected = sent(&seen);

    let on = json!({ "workspace": "default", "link": "lab", "on": true });
    let refused = c.call("mcp.enable", on).await;
    assert_eq!(
        refused["error"]["code"], -32008,
        "on stays refused: {refused}"
    );
    let off = json!({ "workspace": "default", "link": "lab", "on": false });
    let disabled = c.call("mcp.enable", off).await;
    assert_eq!(disabled["result"]["link"]["on"], json!([]), "{disabled}");
    let removed = c.call("mcp.remove", json!({ "link": "lab" })).await;
    assert!(removed.get("error").is_none(), "{removed}");
    let listed = c.call("mcp.list", json!({})).await;
    assert_eq!(listed["result"], json!({ "links": [] }), "{listed}");
    assert_eq!(sent(&seen), connected, "no server was connected to");
}

#[tokio::test]
async fn the_switch_is_saved_and_told_and_links_stay_saved_while_it_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let (port, seen) = mcp_server().await;
    let mut c = client(server.port).await;
    let mut other = client(server.port).await;

    let on = switch(&mut c, true).await;
    assert_eq!(
        other.notification("experimental.changed").await["params"],
        on
    );
    let (saved, warning) = Experimental::load(tmp.path());
    assert!(saved.now().mcp_servers && warning.is_none());

    add_lab(&mut c, port).await;
    let connected = sent(&seen);
    assert!(connected > 0, "the link was read");

    let off = switch(&mut c, false).await;
    assert_eq!(
        other.notification("experimental.changed").await["params"],
        off
    );
    assert!(!Experimental::load(tmp.path()).0.now().mcp_servers);
    // Saved as it was, on where it was, with its secret and the person's tools.
    let listed = c.call("mcp.list", json!({})).await;
    let link = &listed["result"]["links"][0];
    assert_eq!(link["id"], "lab", "{listed}");
    assert_eq!(link["on"], json!(["default"]));
    assert_eq!(link["secrets"]["token"], true);
    assert_eq!(link["tools"][0]["on"], true);
    // Not connected: its Test is refused, and the disconnect itself asks the server nothing
    // more (the fake speaks the era without a session to end).
    let check = c.call("mcp.check", json!({ "link": "lab" })).await;
    assert_eq!(check["error"]["code"], -32008, "{check}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(sent(&seen), connected, "no request while off");

    // On again: connected to at its first use, as after a start.
    switch(&mut c, true).await;
    assert_eq!(sent(&seen), connected, "turning it on connects nothing");
    let check = c.call("mcp.check", json!({ "link": "lab" })).await;
    assert_eq!(
        check["result"]["link"]["status"]["state"], "connected",
        "{check}"
    );
    assert!(sent(&seen) > connected, "read again");
}

/// Sends `text` in `conversation` and waits for the turn to give the person their turn back.
async fn turn(c: &mut Client, conversation: &str, topic: &str, seq: &mut u64, text: &str) {
    let send = json!({ "conversation": conversation, "text": text });
    let sent = c.call("conversation.send", send).await;
    assert!(sent.get("error").is_none(), "{sent}");
    c.patches_until(topic, seq, |op| sets_state(op, "your-turn"))
        .await;
}

#[tokio::test]
async fn a_turn_is_lent_a_links_tools_only_while_on_and_link_mcp_is_refused_while_off() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let (port, seen) = mcp_server().await;
    let mut c = client(server.port).await;
    switch(&mut c, true).await;
    add_lab(&mut c, port).await;
    let id = c.create().await;
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    let mut seq = 0;
    let lends = |r: &ModelRequest| r.tools.iter().any(|t| t.name == "lab__search");

    server.provider.push_text("One.");
    turn(&mut c, &id, &topic, &mut seq, "Hello.").await;
    let requests = server.provider.requests();
    assert!(requests.iter().any(lends), "lent while on");

    switch(&mut c, false).await;
    let (before, connected) = (requests.len(), sent(&seen));
    let propose = json!({ "url": "https://mcp.example.test/mcp", "name": "Example",
        "reason": "To search." });
    server
        .provider
        .push_tool_call("toolu_1", "papote__link_mcp", propose);
    server.provider.push_text("It is off.");
    turn(&mut c, &id, &topic, &mut seq, "Link the example server.").await;

    let requests = server.provider.requests();
    let later = &requests[before..];
    assert!(!later.iter().any(lends), "not lent while off");
    let results: Vec<Value> = later
        .iter()
        .flat_map(|r| r.messages.iter())
        .flat_map(|m| m.blocks.iter())
        .map(|b| serde_json::to_value(b).unwrap())
        .filter(|b| b["content"] == MCP_SERVERS_OFF)
        .collect();
    assert!(
        !results.is_empty(),
        "the call was refused in the feature's words"
    );
    assert!(results.iter().all(|b| b["isError"] == true), "{results:?}");
    assert_eq!(sent(&seen), connected, "no request while off");
    let listed = c.call("mcp.list", json!({})).await;
    let links = listed["result"]["links"].as_array().unwrap();
    assert_eq!(links.len(), 1, "no link was made: {listed}");
}
