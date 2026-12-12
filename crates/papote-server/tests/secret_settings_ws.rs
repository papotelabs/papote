//! A plugin's secret setting shown to the person from its settings page: `secrets.revealSetting
//! { workspace, plugin, id }` answers `{ value }` to the pressing window only, gated as a
//! `secret` card's press (the plugin added to the workspace, its grant declaring the id, a
//! value set, the store open), and logs the access in Activity as "shown in Settings", never
//! the value. The secret id is camelCase, as the setting's key is. The store is the core's
//! in-memory one; the plugin is a manifest without a backend.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::sync::Arc;

const VALUE: &str = "ghp_SETTING_VALUE_NEVER_ELSEWHERE";
const PASSWORD: &str = "correct horse battery";

fn catalog(dir: &std::path::Path) -> Catalog {
    let plugin = dir.join("plugins/keeper");
    std::fs::create_dir_all(&plugin).unwrap();
    let m = json!({ "id": "keeper", "name": "Keeper", "version": "1.0.0", "api": 1,
        "permissions": [
            { "item": "secret:githubToken", "label": "GitHub token", "why": "To call the API." },
            { "item": "secret:spare", "label": "Spare", "why": "Never set." } ],
        "settings": { "githubToken": { "type": "secret", "title": "GitHub token" } } });
    std::fs::write(plugin.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

fn reason(reply: &Value) -> &Value {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    &reply["error"]["data"]["reason"]
}

fn ask(plugin: &str, id: &str) -> Value {
    json!({ "workspace": "default", "plugin": plugin, "id": id })
}

#[tokio::test]
async fn a_secret_setting_is_shown_to_the_person_and_the_access_logged() {
    let tmp = tempfile::tempdir().unwrap();
    let server =
        start_with_secrets(catalog(tmp.path()), Arc::new(MemorySecretStore::new(false))).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let made = c
        .call("secrets.setPassword", json!({ "password": PASSWORD }))
        .await;
    assert_eq!(made["result"]["locked"], false, "{made}");
    let set = json!({ "plugin": "keeper", "id": "githubToken", "value": VALUE });
    let page = c.call("secrets.set", set).await;
    assert_eq!(page["result"]["secrets"][0]["id"], "githubToken", "{page}");
    assert_eq!(page["result"]["secrets"][0]["set"], true, "{page}");

    let shown = c
        .call("secrets.revealSetting", ask("keeper", "githubToken"))
        .await;
    assert_eq!(shown["result"], json!({ "value": VALUE }), "{shown}");

    // Declared but never set; not declared; another case; unknown and malformed plugins: no
    // value, and nothing logged.
    for (plugin, id) in [
        ("keeper", "spare"),
        ("keeper", "other"),
        ("keeper", "githubtoken"),
        ("nope", "githubToken"),
        ("Not An Id", "githubToken"),
    ] {
        let r = c.call("secrets.revealSetting", ask(plugin, id)).await;
        assert_eq!(*reason(&r), "unavailable", "{plugin}/{id}: {r}");
    }
    let elsewhere = json!({ "workspace": "elsewhere", "plugin": "keeper", "id": "githubToken" });
    let r = c.call("secrets.revealSetting", elsewhere).await;
    assert!(r["error"].is_object(), "not added there: {r}");
    let bad = json!({ "workspace": "default", "plugin": "keeper" });
    assert_eq!(
        c.call("secrets.revealSetting", bad).await["error"]["code"],
        -32602
    );

    let activity = c.resub("workspace/default/activity").await;
    let entries = activity["snapshot"]["entries"].as_array().unwrap();
    let reads: Vec<_> = entries
        .iter()
        .filter(|e| e["interface"] == "secrets" && e["plugin"] == "keeper")
        .map(|e| {
            (
                e["target"].clone(),
                e["outcome"].clone(),
                e["reason"].clone(),
            )
        })
        .collect();
    assert_eq!(
        reads,
        vec![(
            json!("githubToken"),
            json!("allowed"),
            json!("shown in Settings")
        )]
    );

    // Locked: said so, for the shell's usual Unlock.
    let locked = c.call("secrets.lock", json!({})).await;
    assert_eq!(locked["result"]["locked"], true, "{locked}");
    let r = c
        .call("secrets.revealSetting", ask("keeper", "githubToken"))
        .await;
    assert_eq!(*reason(&r), "locked", "{r}");

    // Nowhere but in the one answer.
    let everything = format!(
        "{} {} {:?}",
        c.resub("secrets").await,
        c.resub("workspace/default/activity").await,
        c.notes
    );
    assert!(!everything.contains(VALUE));
}
