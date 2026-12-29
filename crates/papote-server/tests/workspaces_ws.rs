//! `workspace.create`, `workspace.rename` and `workspace.delete` over the socket: their
//! results, their refusals and codes, and the `workspaces` topic that keeps every window's
//! list fresh.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::fakes::Script;
use papote_core::provider::ProviderEvent;
use serde_json::{Value, json};

/// The next patch of `topic`, skipping others.
async fn patch_of(c: &mut Client, topic: &str) -> Value {
    loop {
        let p = c.patch().await;
        if p["topic"] == topic {
            return p;
        }
    }
}

#[tokio::test]
async fn create_rename_and_delete_are_published_on_the_workspaces_topic() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let snap = c.resub("workspaces").await;
    assert!(
        snap["snapshot"]["workspaces"]["default"].is_object(),
        "{snap}"
    );

    let created = c
        .call("workspace.create", json!({ "name": "  Mon Café " }))
        .await;
    let ws = &created["result"]["workspace"];
    assert_eq!(ws["slug"], "mon-cafe", "{created}");
    assert_eq!(ws["name"], "Mon Café");
    assert_eq!(ws["folder"], Value::Null);
    let p = patch_of(&mut c, "workspaces").await;
    assert_eq!(p["ops"][0]["path"], json!(["workspaces", "mon-cafe"]));
    let mut entry = ws.clone();
    entry["plugins"] = json!([]);
    assert_eq!(
        p["ops"][0]["value"], entry,
        "the entry: the record and its plugins"
    );

    let again = c
        .call("workspace.create", json!({ "name": "Mon cafe" }))
        .await;
    assert_eq!(
        again["result"]["workspace"]["slug"], "mon-cafe-2",
        "{again}"
    );
    patch_of(&mut c, "workspaces").await;

    let renamed = c
        .call(
            "workspace.rename",
            json!({ "workspace": "mon-cafe", "name": "Bistro" }),
        )
        .await;
    assert_eq!(
        renamed["result"]["workspace"]["slug"], "mon-cafe",
        "{renamed}"
    );
    assert_eq!(renamed["result"]["workspace"]["name"], "Bistro");
    let p = patch_of(&mut c, "workspaces").await;
    assert_eq!(p["ops"][0]["value"]["name"], "Bistro");

    let deleted = c
        .call("workspace.delete", json!({ "workspace": "mon-cafe" }))
        .await;
    assert_eq!(deleted["result"], json!({}), "{deleted}");
    let p = patch_of(&mut c, "workspaces").await;
    assert_eq!(p["ops"][0]["path"], json!(["workspaces", "mon-cafe"]));
    assert_eq!(p["ops"][0]["value"], Value::Null);

    let listed = c.call("workspace.list", json!({})).await;
    let slugs: Vec<_> = listed["result"]["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["slug"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(slugs, ["default", "mon-cafe-2"]);
}

#[tokio::test]
async fn bad_names_folders_and_workspaces_are_refused_with_their_codes() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let empty = c.call("workspace.create", json!({ "name": "   " })).await;
    assert_eq!(empty["error"]["code"], -32602, "{empty}");
    let relative = c
        .call(
            "workspace.create",
            json!({ "name": "X", "folder": "relative/path" }),
        )
        .await;
    assert_eq!(relative["error"]["code"], -32602, "{relative}");
    let missing = c.call("workspace.create", json!({})).await;
    assert_eq!(missing["error"]["code"], -32602, "{missing}");
    let extra = c
        .call("workspace.create", json!({ "name": "X", "slug": "x" }))
        .await;
    assert_eq!(extra["error"]["code"], -32602, "unknown fields: {extra}");

    let blank = c
        .call(
            "workspace.rename",
            json!({ "workspace": "default", "name": "" }),
        )
        .await;
    assert_eq!(blank["error"]["code"], -32602, "{blank}");
    for (method, params) in [
        (
            "workspace.rename",
            json!({ "workspace": "nope", "name": "Y" }),
        ),
        ("workspace.delete", json!({ "workspace": "nope" })),
    ] {
        let r = c.call(method, params).await;
        assert_eq!(r["error"]["code"], -32001, "{method}: {r}");
        assert_eq!(r["error"]["data"]["reason"], "unknown-workspace");
    }
    let listed = c.call("workspace.list", json!({})).await;
    assert_eq!(listed["result"]["workspaces"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_refused_create_names_the_field_at_fault() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    let gone = tmp.path().join("gone").to_string_lossy().into_owned();
    let file = file.to_string_lossy().into_owned();
    let network = "Network paths are not accepted: choose a folder on this computer.";
    for (params, field, message) in [
        (
            json!({ "name": "  " }),
            "name",
            "Give the workspace a name.",
        ),
        (
            json!({ "name": "", "folder": "relative/path" }),
            "name",
            "Give the workspace a name.",
        ),
        (
            json!({ "name": "X", "folder": gone }),
            "folder",
            "There is no folder at this path.",
        ),
        (
            json!({ "name": "X", "folder": file }),
            "folder",
            "This path is a file, not a folder.",
        ),
        (
            json!({ "name": "X", "folder": "relative/path" }),
            "folder",
            "Give the folder's full path.",
        ),
        (
            json!({ "name": "X", "folder": r"\\host\share" }),
            "folder",
            network,
        ),
        (
            json!({ "name": "X", "folder": "//host/share" }),
            "folder",
            network,
        ),
    ] {
        let r = c.call("workspace.create", params.clone()).await;
        assert_eq!(r["error"]["code"], -32602, "{params}: {r}");
        assert_eq!(
            r["error"]["data"],
            json!({ "field": field }),
            "{params}: {r}"
        );
        assert_eq!(r["error"]["message"], message, "{params}: {r}");
    }
    // Malformed params name no field.
    for params in [
        json!({}),
        json!({ "name": 7 }),
        json!({ "name": "X", "slug": "x" }),
        json!({ "name": "X", "folder": 3 }),
    ] {
        let r = c.call("workspace.create", params.clone()).await;
        assert_eq!(r["error"]["code"], -32602, "{params}: {r}");
        assert!(r["error"].get("data").is_none(), "{params}: {r}");
    }
    let listed = c.call("workspace.list", json!({})).await;
    assert_eq!(listed["result"]["workspaces"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_name_with_no_latin_letters_still_gets_a_slug() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    // No name that is not blank is refused for its slug: it falls back to `workspace`.
    let created = c
        .call("workspace.create", json!({ "name": "日本語" }))
        .await;
    assert_eq!(
        created["result"]["workspace"]["slug"], "workspace",
        "{created}"
    );
}

#[tokio::test]
async fn create_takes_an_existing_absolute_folder() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_string_lossy().into_owned();
    let created = c
        .call(
            "workspace.create",
            json!({ "name": "Site", "folder": folder }),
        )
        .await;
    assert_eq!(
        created["result"]["workspace"]["folder"], folder,
        "{created}"
    );
}

#[tokio::test]
async fn delete_is_refused_while_a_turn_runs_then_moves_the_conversation_out() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    provider.push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
        "Hal".into(),
    ))]));
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Go" }),
    )
    .await;
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| op["value"]["text"] == "Hal")
        .await;

    let refused = c
        .call("workspace.delete", json!({ "workspace": "default" }))
        .await;
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    assert_eq!(
        refused["error"]["data"],
        json!({ "reason": "running", "conversations": [id] })
    );

    c.call("conversation.stop", json!({ "conversation": id }))
        .await;
    let idle = |op: &Value| sets_state(op, "your-turn");
    c.patches_until(&topic, &mut seq, idle).await;
    let deleted = c
        .call("workspace.delete", json!({ "workspace": "default" }))
        .await;
    assert_eq!(deleted["result"], json!({}), "{deleted}");
    let moved = patch_of(&mut c, &topic).await;
    assert_eq!(
        moved["ops"][0]["value"]["workspace"],
        Value::Null,
        "{moved}"
    );
    let gone = c.call("sub", json!({ "topic": "workspace/default" })).await;
    assert_eq!(gone["error"]["code"], -32001, "{gone}");
}
