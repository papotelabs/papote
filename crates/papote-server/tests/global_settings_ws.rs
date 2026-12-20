//! Over the WebSocket: an agent's `papote.set_global_settings` changes Papote's own settings
//! as Settings does. Once the person confirms the gate's card, the flag is saved to
//! `experimental.json` and every window hears `experimental.changed`, Settings › General is
//! patched and told with `general.changed`, and the tier is the one `providers.tiers` answers;
//! `papote.get_global_settings` then reads them back.

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use papote_server::experimental::Experimental;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// A server whose flags are `data`'s `experimental.json` (none yet: the defaults).
async fn papote(data: &Path) -> Server {
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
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

/// The card set last in `patches`.
fn card_of(patches: &[Value]) -> Value {
    patches
        .iter()
        .flat_map(|p| p["ops"].as_array().cloned().unwrap_or_default())
        .rfind(|op| op["path"][0] == "cards")
        .unwrap()["value"]
        .clone()
}

/// The last tool result the model was sent.
fn last_result(server: &Server) -> Value {
    let request = server.provider.requests().pop().unwrap();
    serde_json::to_value(&request.messages.last().unwrap().blocks[0]).unwrap()
}

#[tokio::test]
async fn a_confirmed_change_is_saved_and_told_to_every_window_as_settings_tells_it() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let mut c = client(server.port).await;
    let mut other = client(server.port).await;

    // The provider and a model of it, as the tools name them.
    let choices = c.call("conversation.choices", json!({})).await;
    let provider = choices["result"]["providers"][0]["id"].as_str().unwrap();
    let model = choices["result"]["providers"][0]["models"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{choices}"));
    let folder = tmp.path().join("workspaces");
    let folder = folder.to_string_lossy().into_owned();
    let folder = folder.as_str();

    let id = c.create().await;
    // Only most important, the default, lets a settings change through: a level that asks.
    let choice = json!({ "conversation": id, "choice": { "approvalMode": "ask-large" } });
    c.call("conversation.choose", choice).await;
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    let change = json!({
        "experimental": { "mcpServers": true },
        "providers": { "tiers": [ { "provider": provider, "tier": "best", "model": model } ] },
        "general": { "newWorkspacesFolder": folder }
    });
    server
        .provider
        .push_tool_call("toolu_1", "papote__set_global_settings", change);
    server.provider.push_text("Set.");
    let send = json!({ "conversation": id, "text": "Turn MCP servers on." });
    assert!(
        c.call("conversation.send", send)
            .await
            .get("error")
            .is_none()
    );

    let mut seq = 0;
    let waiting = c
        .patches_until(&topic, &mut seq, |op| sets_state(op, "needs-you"))
        .await;
    let card = card_of(&waiting);
    assert_eq!(card["kind"], "confirmation", "{card}");
    assert_eq!(card["data"]["tool"], "papote.set_global_settings");
    assert_eq!(card["data"]["why"], "outside-workspace");
    // Nothing before the answer.
    let flags = c.call("experimental.get", json!({})).await;
    assert_eq!(flags["result"]["mcpServers"], false, "{flags}");

    let answer = json!({ "card": card["id"],
        "answer": { "kind": "confirmation", "choice": "confirm" } });
    let answered = c.call("card.answer", answer).await;
    assert!(answered["result"]["resumed"].is_string(), "{answered}");
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    // Every window hears of each, the one that did not ask included.
    let told = other.notification("experimental.changed").await;
    assert_eq!(told["params"]["mcpServers"], true, "{told}");
    let told = other.notification("general.changed").await;
    assert_eq!(told["params"]["newWorkspacesFolder"], folder, "{told}");
    // Saved where Settings saves them.
    let (saved, warning) = Experimental::load(tmp.path());
    assert!(saved.now().mcp_servers && warning.is_none());
    let general = c.call("general.get", json!({})).await;
    assert_eq!(
        general["result"]["newWorkspacesFolder"], folder,
        "{general}"
    );
    let tiers = c.call("providers.tiers", json!({})).await;
    let best = &tiers["result"]["providers"][0]["tiers"][2];
    assert_eq!(best["tier"], "best", "{tiers}");
    assert_eq!(best["saved"], model, "{tiers}");
    assert_eq!(best["model"], model, "{tiers}");

    let result = last_result(&server);
    assert_eq!(result["isError"], false, "{result}");
    let text = result["content"].as_str().unwrap();
    assert!(
        text.starts_with("Papote's settings changed: experimental.mcpServers off → on, "),
        "{text}"
    );

    // Read back by the agent.
    server
        .provider
        .push_tool_call("toolu_2", "papote__get_global_settings", json!({}));
    server.provider.push_text("Read.");
    let send = json!({ "conversation": id, "text": "What is on?" });
    assert!(
        c.call("conversation.send", send)
            .await
            .get("error")
            .is_none()
    );
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    let result = last_result(&server);
    assert_eq!(result["isError"], false, "{result}");
    let read: Value = serde_json::from_str(result["content"].as_str().unwrap()).unwrap();
    assert_eq!(read["experimental"]["mcpServers"], true, "{read}");
    assert_eq!(read["general"]["newWorkspacesFolder"], folder);
    assert_eq!(
        read["providers"]["list"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == provider)
            .map(|p| p["tiers"]["best"].clone()),
        Some(json!({ "model": model, "from": "own" })),
        "{read}"
    );
}

#[tokio::test]
async fn a_folder_the_server_would_refuse_never_reaches_a_card() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let mut c = client(server.port).await;
    let file = tmp.path().join("a-file");
    std::fs::write(&file, "x").unwrap();

    let id = c.create().await;
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    let change = json!({ "general": { "newWorkspacesFolder": file.to_string_lossy() } });
    server
        .provider
        .push_tool_call("toolu_1", "papote__set_global_settings", change);
    server.provider.push_text("Cannot.");
    let send = json!({ "conversation": id, "text": "Put new workspaces there." });
    assert!(
        c.call("conversation.send", send)
            .await
            .get("error")
            .is_none()
    );
    let mut seq = 0;
    // Straight back to the person: no card waited.
    let patches = c
        .patches_until(&topic, &mut seq, |op| {
            sets_state(op, "your-turn") || sets_state(op, "needs-you")
        })
        .await;
    let mut ops = patches.iter().flat_map(|p| p["ops"].as_array().unwrap());
    assert!(!ops.any(|op| sets_state(op, "needs-you")));
    let result = last_result(&server);
    assert_eq!(result["isError"], true, "{result}");
    assert!(
        result["content"].as_str().unwrap().contains("is a file"),
        "{result}"
    );
}
