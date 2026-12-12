//! The secret store over the socket: the `secrets.*` methods and their refusals, the topic
//! `secrets` (names, never values), `papote.show_secret`'s **Show** and **Copy** through
//! `secrets.reveal` (the value to the pressing window only, the access in Activity without the
//! value), and a locked store answering "locked" with a notice offering **Unlock**. The store
//! is the core's in-memory one, on a computer without an OS vault (the file store has its own
//! tests); the plugin is a manifest without a backend.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::sync::Arc;

const VALUE: &str = "ghp_VALUE_NEVER_ELSEWHERE";
const PASSWORD: &str = "correct horse battery";

fn catalog(dir: &std::path::Path) -> Catalog {
    let plugin = dir.join("plugins/vaulty");
    std::fs::create_dir_all(&plugin).unwrap();
    let m = json!({ "id": "vaulty", "name": "Vaulty", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "token", "label": "Token", "description": "To call the API." },
            { "id": "spare", "label": "Spare", "description": "Never set." } ] },
        "settings": { "token": { "type": "secret", "title": "Token" } } });
    std::fs::write(plugin.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn reason(reply: &Value) -> &Value {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    &reply["error"]["data"]["reason"]
}

#[tokio::test]
async fn the_store_is_set_up_used_and_locked_over_the_socket() {
    let tmp = tempfile::tempdir().unwrap();
    let server =
        start_with_secrets(catalog(tmp.path()), Arc::new(MemorySecretStore::new(false))).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let topic = c.resub("secrets").await;
    let snapshot = &topic["snapshot"];
    assert_eq!(snapshot["status"]["mode"], "password", "{topic}");
    assert_eq!(snapshot["status"]["locked"], true);
    assert_eq!(snapshot["status"]["created"], false);

    let set = json!({ "plugin": "vaulty", "id": "token", "value": VALUE });
    assert_eq!(
        *reason(&c.call("secrets.set", set.clone()).await),
        "noPassword"
    );
    let weak = c
        .call("secrets.setPassword", json!({ "password": "short" }))
        .await;
    assert_eq!(*reason(&weak), "weakPassword");
    let made = c
        .call("secrets.setPassword", json!({ "password": PASSWORD }))
        .await;
    assert_eq!(made["result"]["locked"], false, "{made}");
    let patch = c.patch().await;
    assert_eq!(patch["topic"], "secrets");
    assert_eq!(patch["ops"][0]["path"], json!(["status"]));

    let page = c.call("secrets.set", set).await;
    let secrets = &page["result"]["secrets"];
    assert_eq!(
        secrets[0],
        json!({ "id": "token", "label": "Token",
        "description": "To call the API.", "set": true }),
        "{page}"
    );
    assert_eq!(secrets[1]["set"], false);
    let undeclared = json!({ "plugin": "vaulty", "id": "other", "value": "x" });
    assert_eq!(
        c.call("secrets.set", undeclared).await["error"]["code"],
        -32602
    );
    let unknown = c.call("secrets.list", json!({ "plugin": "nope" })).await;
    assert_eq!(unknown["error"]["code"], -32001);
    assert_eq!(unknown["error"]["data"]["reason"], "unknown-plugin");
    // The secret is not a setting of the file: `plugin.settings.set` never takes it.
    let as_setting = json!({ "workspace": "default", "plugin": "vaulty", "key": "token",
        "value": VALUE });
    let refused = c.call("plugin.settings.set", as_setting).await;
    assert!(refused["error"].is_object(), "{refused}");
    let topic = c.resub("secrets").await;
    assert_eq!(topic["snapshot"]["set"], json!({ "vaulty": ["token"] }));

    // The Assistant shows it: a card with the reference; Show and Copy read it on the press.
    let conv = c.create().await;
    let conv_topic = format!("conversation/{conv}");
    c.resub(&conv_topic).await;
    c.resub("workspace/default").await;
    server.provider.push_tool_call(
        "toolu_1",
        "papote__show_secret",
        json!({ "label": "Vaulty token", "secret": "secret:vaulty/token" }),
    );
    server.provider.push_text("Shown.");
    c.call(
        "conversation.send",
        json!({ "conversation": conv, "text": "Show it." }),
    )
    .await;
    let mut seq = 0;
    let turn = c
        .patches_until(&conv_topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    let card = turn
        .iter()
        .flat_map(|p| p["ops"].as_array().cloned().unwrap_or_default())
        .find(|op| op["path"][0] == "cards")
        .unwrap()["value"]
        .clone();
    assert_eq!(card["kind"], "secret");
    let shown = c
        .call(
            "secrets.reveal",
            json!({ "card": card["id"], "action": "show" }),
        )
        .await;
    assert_eq!(shown["result"]["value"], VALUE, "{shown}");
    let copied = c
        .call(
            "secrets.reveal",
            json!({ "card": card["id"], "action": "copy" }),
        )
        .await;
    assert_eq!(copied["result"]["value"], VALUE);
    let fresh = c.resub(&conv_topic).await;
    let outcome = &fresh["snapshot"]["cards"][card["id"].as_str().unwrap()]["outcome"];
    assert_eq!(*outcome, json!({ "shown": true, "copied": true }));
    let activity = c.resub("workspace/default/activity").await;
    let entries = activity["snapshot"]["entries"].as_array().unwrap();
    let reads: Vec<_> = entries
        .iter()
        .filter(|e| e["interface"] == "secrets" && e["plugin"] == "vaulty")
        .map(|e| (e["target"].clone(), e["reason"].clone()))
        .collect();
    assert_eq!(
        reads,
        vec![
            (json!("token"), json!("shown to the person")),
            (json!("token"), json!("copied by the person")),
        ]
    );

    // Locked: the press and the tool say so, and the workspace is told to offer Unlock.
    assert_eq!(
        c.call("secrets.lock", json!({})).await["result"]["locked"],
        true
    );
    let locked = c
        .call(
            "secrets.reveal",
            json!({ "card": card["id"], "action": "show" }),
        )
        .await;
    assert_eq!(*reason(&locked), "locked");
    let page = c.call("secrets.list", json!({ "plugin": "vaulty" })).await;
    assert_eq!(page["result"]["secrets"][0]["set"], Value::Null);
    server.provider.push_tool_call(
        "toolu_2",
        "papote__show_secret",
        json!({ "label": "Vaulty token", "secret": "secret:vaulty/token" }),
    );
    server.provider.push_text("Locked.");
    c.call(
        "conversation.send",
        json!({ "conversation": conv, "text": "Again." }),
    )
    .await;
    let notice = c.notification("notice").await;
    assert_eq!(notice["params"]["secretStoreLocked"], true, "{notice}");
    assert_eq!(notice["params"]["workspace"], "default");
    // Kept in the bell too, with its action, so a reload still offers Unlock.
    let kept = loop {
        let entry = c.notification("notification").await;
        if entry["params"]["kind"] == "notice" {
            break entry;
        }
    };
    assert_eq!(kept["params"]["secretStoreLocked"], true, "{kept}");
    let wrong = c
        .call("secrets.unlock", json!({ "password": "not it at all" }))
        .await;
    assert_eq!(*reason(&wrong), "wrongPassword");
    let unlocked = c
        .call("secrets.unlock", json!({ "password": PASSWORD }))
        .await;
    assert_eq!(unlocked["result"]["locked"], false);

    // Nowhere but in the two answers: not in the topics, Activity or anything kept.
    let everything = format!(
        "{} {} {} {:?}",
        c.resub("secrets").await,
        c.resub(&conv_topic).await,
        c.resub("workspace/default/activity").await,
        c.notes
    );
    assert!(!everything.contains(VALUE));
}
