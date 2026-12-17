//! Over the WebSocket: an agent's `papote.set_security_settings` changes the security
//! settings as Settings does. The card waits even where the level would let a setting change
//! through; once the person confirms it, the workspace's level is the one `settings.levels`
//! answers, its Always deny list the one `settings.alwaysDeny` answers, the size the one
//! `settings.riskSizes` lists, and the secret's value is gone, every window told on the topic
//! `secrets` as after `secrets.clear`. `papote.get_security_settings` then reads them back,
//! without any value.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::sync::Arc;

const VALUE: &str = "ghp_VALUE_NEVER_ELSEWHERE";

fn catalog(dir: &std::path::Path) -> Catalog {
    let plugin = dir.join("plugins/vaulty");
    std::fs::create_dir_all(&plugin).unwrap();
    let m = json!({ "id": "vaulty", "name": "Vaulty", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "token", "label": "Token", "description": "To call the API." } ] },
        "settings": { "token": { "type": "secret", "title": "Token" } } });
    std::fs::write(plugin.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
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
async fn a_confirmed_change_is_saved_where_settings_saves_it_and_told_as_settings_tells_it() {
    let tmp = tempfile::tempdir().unwrap();
    let server =
        start_with_secrets(catalog(tmp.path()), Arc::new(MemorySecretStore::new(true))).await;
    let mut c = client(server.port).await;
    let set = json!({ "plugin": "vaulty", "id": "token", "value": VALUE });
    let page = c.call("secrets.set", set).await;
    assert_eq!(page["result"]["secrets"][0]["set"], true, "{page}");
    // Another window, on Settings › Secrets.
    let mut other = client(server.port).await;
    let kept = other.resub("secrets").await;
    assert_eq!(kept["snapshot"]["set"], json!({ "vaulty": ["token"] }));

    let id = c.create().await;
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    let change = json!({
        "approvalLevels": {
            "levels": [ { "id": "never", "everythingElse": "ask",
                "rules": [ { "item": "program:cargo", "state": "allow" } ] } ],
            "alwaysDeny": ["program:docker"] },
        "riskSizes": { "rows": [ { "item": "program:bash", "size": "small" } ] },
        "secrets": { "remove": [ { "plugin": "vaulty", "id": "token" } ] }
    });
    server
        .provider
        .push_tool_call("toolu_1", "papote__set_security_settings", change);
    server.provider.push_text("Set.");
    let send = json!({ "conversation": id, "text": "Make Never ask ask, and drop the token." });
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
    assert_eq!(card["data"]["tool"], "papote.set_security_settings");
    assert_eq!(card["data"]["why"], "grants-reach");
    let details = card["data"]["details"].as_str().unwrap();
    for line in [
        "**Approval level Never ask (`never`), in this workspace only**",
        "- **Narrows**: Everything else: allow → ask",
        "- **Narrows**: `program:docker`: always denied, with no card, whatever the level says",
        "- **Widens**: `program:bash`: large → small",
        "**Secret `secret:vaulty/token` (Token) of Vaulty**",
    ] {
        assert!(details.contains(line), "{line}: {details}");
    }
    // Nothing before the answer.
    let here = json!({ "scope": { "workspace": "default" } });
    let levels = c.call("settings.levels", here.clone()).await;
    assert_eq!(
        levels["result"]["levels"][3]["everythingElse"], "allow",
        "{levels}"
    );
    let listed = c.call("secrets.list", json!({ "plugin": "vaulty" })).await;
    assert_eq!(listed["result"]["secrets"][0]["set"], true, "{listed}");

    let answer = json!({ "card": card["id"],
        "answer": { "kind": "confirmation", "choice": "confirm" } });
    let answered = c.call("card.answer", answer).await;
    assert!(answered["result"]["resumed"].is_string(), "{answered}");
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    // Read by the methods the Settings pages read: the workspace's, not the template's.
    let levels = c.call("settings.levels", here.clone()).await;
    let never = &levels["result"]["levels"][3];
    assert_eq!(never["id"], "never", "{levels}");
    assert_eq!(never["everythingElse"], "ask", "{levels}");
    assert_eq!(
        never["rules"][0],
        json!({ "item": "program:cargo", "state": "allow" }),
        "{levels}"
    );
    let template = c
        .call("settings.levels", json!({ "scope": "template" }))
        .await;
    assert_eq!(
        template["result"]["levels"][3]["everythingElse"], "allow",
        "{template}"
    );
    let denied = c.call("settings.alwaysDeny", here).await;
    assert_eq!(
        denied["result"]["items"],
        json!(["program:docker"]),
        "{denied}"
    );
    let sizes = c.call("settings.riskSizes", json!({})).await;
    let rows = sizes["result"]["rows"].as_array().unwrap();
    let bash = rows.iter().find(|r| r["item"] == "program:bash");
    assert_eq!(bash.unwrap()["size"], "small", "{sizes}");
    let listed = c.call("secrets.list", json!({ "plugin": "vaulty" })).await;
    assert_eq!(listed["result"]["secrets"][0]["set"], false, "{listed}");
    // The window that did not ask hears of the secret, as after `secrets.clear`.
    let told = other.patch().await;
    assert_eq!(told["topic"], "secrets", "{told}");
    assert_eq!(told["ops"][1]["path"], json!(["set"]));
    assert_eq!(told["ops"][1]["value"], json!({}), "{told}");

    let result = last_result(&server);
    assert_eq!(result["isError"], false, "{result}");
    let text = result["content"].as_str().unwrap();
    assert!(
        text.starts_with("Security settings changed, confirmed by the person. "),
        "{text}"
    );

    // Read back by the agent: names and states, never the value.
    server
        .provider
        .push_tool_call("toolu_2", "papote__get_security_settings", json!({}));
    server.provider.push_text("Read.");
    let send = json!({ "conversation": id, "text": "What is set?" });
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
    let text = result["content"].as_str().unwrap();
    let read: Value = serde_json::from_str(text).unwrap();
    assert_eq!(
        read["approvalLevels"]["levels"][3]["everythingElse"], "ask",
        "{read}"
    );
    assert_eq!(
        read["approvalLevels"]["alwaysDeny"],
        json!(["program:docker"])
    );
    assert_eq!(
        read["secrets"]["plugins"],
        json!([ { "plugin": "vaulty", "name": "Vaulty", "secrets": [
            { "id": "token", "label": "Token", "set": false } ] } ])
    );
    let everything = format!("{:?}", server.provider.requests());
    assert!(!everything.contains(VALUE));
}
