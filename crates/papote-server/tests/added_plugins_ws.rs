//! Adding and removing plugins per workspace over the WebSocket (wiki: Plugin system design,
//! Lifecycle; Backend design, As built in the MVP: the methods): `plugin.addPlan`, `plugin.add`,
//! `plugin.remove` and `plugin.list`, the `workspace/<slug>/plugins` topic's patches (with
//! `requiredBy`), `plugin.add` refused when its plan is not what it would add, the rules'
//! refusals as `-32002` with `ChangeRefusalData`, `-32001` with `NotFoundData`, hostile
//! params, and the list kept across a restart. The plugins are manifests without a backend: no Node needed.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

const TOPIC: &str = "workspace/default/plugins";

/// `files` (a tab), `git` requiring `files`, `fmt` declaring a conflict with `git`, `old`
/// requiring `files` 2, `lost` requiring a plugin not found, and a refused folder `broken`.
fn plugins(dir: &Path) -> Catalog {
    let write = |name: &str, manifest: Value| {
        std::fs::create_dir_all(dir.join(name)).unwrap();
        std::fs::write(dir.join(name).join("plugin.json"), manifest.to_string()).unwrap();
    };
    let base =
        |id: &str| json!({ "id": id, "name": id.to_uppercase(), "version": "1.2.0", "api": 1 });
    let mut files = base("files");
    files["contribute"] =
        json!({ "shell.tab": [{ "id": "tree", "title": "Files", "view": "dist/tree.js" }] });
    files["permissions"] = json!({ "files": { "read": ["${workspace}/src"] } });
    write("files", files);
    std::fs::create_dir_all(dir.join("files/dist")).unwrap();
    std::fs::write(dir.join("files/dist/tree.js"), "export default () => null;").unwrap();
    let mut git = base("git");
    git["requires"] = json!({ "files": "^1.0.0" });
    write("git", git);
    let mut fmt = base("fmt");
    fmt["contribute"] = json!({ "files.save.transform": [{ "id": "fmt", "conflicts": ["git"] }] });
    write("fmt", fmt);
    let mut old = base("old");
    old["requires"] = json!({ "files": "^2.0.0" });
    write("old", old);
    let mut lost = base("lost");
    lost["requires"] = json!({ "nowhere": "*" });
    write("lost", lost);
    write(
        "broken",
        json!({ "id": "broken", "name": "B", "version": "1.0.0", "api": 2 }),
    );
    let (catalog, warnings) = Catalog::load(&[dir.to_path_buf()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let refused: Vec<&String> = catalog
        .entries
        .iter()
        .filter_map(|e| e.manifest.as_ref().err())
        .collect();
    assert_eq!(refused.len(), 1, "only `broken` is refused: {refused:?}");
    catalog
}

fn ws(plugin: &str) -> Value {
    json!({ "workspace": "default", "plugin": plugin })
}

/// The ids added to `default`, from `plugin.list`.
async fn added(c: &mut Client) -> Vec<String> {
    let list = c
        .call("plugin.list", json!({ "workspace": "default" }))
        .await;
    let plugins = list["result"]["plugins"].as_object().unwrap();
    plugins
        .iter()
        .filter(|(_, v)| !v["added"].is_null())
        .map(|(k, _)| k.clone())
        .collect()
}

/// `plugin.add` of `plugin` with `plan`.
fn add_with(plugin: &str, plan: Value) -> Value {
    json!({ "workspace": "default", "plugin": plugin, "plan": plan })
}

/// Adds `plugin` as the shell does: `plugin.addPlan`, then `plugin.add` with that plan.
async fn add_shown(c: &mut Client, plugin: &str) -> Value {
    let plan = c.call("plugin.addPlan", ws(plugin)).await;
    let Some(plan) = plan["result"].get("plan") else {
        return plan;
    };
    c.call("plugin.add", add_with(plugin, plan.clone())).await
}

/// The `data.reason` of a `-32001` reply.
fn not_found(reply: &Value) -> &str {
    assert_eq!(reply["error"]["code"], -32001, "{reply}");
    reply["error"]["data"]["reason"].as_str().unwrap()
}

fn refusal(reply: &Value, reason: &str) -> Vec<String> {
    assert_eq!(reply["error"]["code"], -32002, "{reply}");
    assert_eq!(reply["error"]["data"]["reason"], reason, "{reply}");
    serde_json::from_value(reply["error"]["data"]["plugins"].clone()).unwrap()
}

#[tokio::test]
async fn add_and_remove_over_the_socket() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_bare(store, plugins(dir.path())).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    // A new workspace: everything found is listed, nothing is added or contributes.
    let sub = c.call("sub", json!({ "topic": TOPIC })).await;
    let mut seq = sub["result"]["seq"].as_u64().unwrap();
    let snap = &sub["result"]["snapshot"]["plugins"];
    for id in ["files", "git", "fmt"] {
        assert_eq!(snap[id]["added"], Value::Null, "{id}");
        assert_eq!(snap[id]["tabs"], json!([]), "{id}");
    }
    assert_eq!(snap["folder:broken"]["state"], "failed");
    assert!(added(&mut c).await.is_empty());

    // The plan: the requirement first, with what each is granted; nothing changes.
    let plan = c.call("plugin.addPlan", ws("git")).await;
    let planned = &plan["result"]["plan"]["plugins"];
    assert_eq!(planned[0]["id"], "files");
    assert_eq!(
        planned[0]["permissions"]["files"]["read"],
        json!(["${workspace}/src"]),
        "{plan}"
    );
    assert_eq!(planned[1]["id"], "git");
    assert!(added(&mut c).await.is_empty());

    // Adding git adds files with it; each view is set on the topic, with its grant.
    let add = c
        .call(
            "plugin.add",
            add_with("git", plan["result"]["plan"].clone()),
        )
        .await;
    assert_eq!(add["result"], json!({ "added": ["files", "git"] }), "{add}");
    let set_of = |id: &str| json!(["plugins", id]);
    let seen = c
        .patches_until(TOPIC, &mut seq, |op| op["path"] == set_of("git"))
        .await;
    let files_set = seen
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap().clone())
        .find(|op| op["path"] == set_of("files"))
        .expect("files is set on the topic");
    assert_eq!(files_set["value"]["added"]["version"], "1.2.0");
    assert_eq!(files_set["value"]["tabs"][0]["id"], "tree");
    // Before pressing Remove, the shell knows files is required.
    assert_eq!(
        files_set["value"]["requiredBy"],
        json!([{ "id": "git", "name": "GIT" }])
    );
    let mut now = added(&mut c).await;
    now.sort();
    assert_eq!(now, ["files", "git"]);

    // The rules, each refused with its reason and the plugins it names, by id and name.
    let again = c.call("plugin.addPlan", ws("git")).await;
    assert!(refusal(&again, "already-added").is_empty());
    assert_eq!(
        again["error"]["data"]["plugin"],
        json!({ "id": "git", "name": "GIT" })
    );
    let conflict = add_shown(&mut c, "fmt").await;
    assert_eq!(refusal(&conflict, "conflict"), ["fmt", "git"]);
    assert_eq!(conflict["error"]["data"]["plugin"]["name"], "FMT");
    assert_eq!(conflict["error"]["data"]["with"]["name"], "GIT");
    let required = c.call("plugin.remove", ws("files")).await;
    assert_eq!(refusal(&required, "required-by"), ["git"]);
    assert_eq!(
        required["error"]["data"],
        json!({ "reason": "required-by", "plugin": { "id": "files", "name": "FILES" },
                "by": [{ "id": "git", "name": "GIT" }], "plugins": ["git"] })
    );
    let old = add_shown(&mut c, "old").await;
    assert_eq!(refusal(&old, "requirement"), ["files"]);
    assert_eq!(
        old["error"]["data"],
        json!({ "reason": "requirement", "plugin": { "id": "old", "name": "OLD" },
                "requires": { "id": "files", "name": "FILES" }, "range": "^2.0.0",
                "cause": { "kind": "wrong-version", "found": "1.2.0", "wanted": "^2.0.0" },
                "plugins": ["files"] })
    );
    let lost = add_shown(&mut c, "lost").await;
    assert_eq!(refusal(&lost, "requirement"), ["nowhere"]);
    assert_eq!(
        lost["error"]["data"]["requires"],
        json!({ "id": "nowhere" })
    );
    assert_eq!(lost["error"]["data"]["cause"], json!({ "kind": "missing" }));

    // Removing, dependents first; the view leaves the added set.
    let removed = c.call("plugin.remove", ws("git")).await;
    assert_eq!(removed["result"], json!({}), "{removed}");
    let seen = c
        .patches_until(TOPIC, &mut seq, |op| op["path"] == set_of("git"))
        .await;
    let ops: Vec<Value> = seen
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap().clone())
        .collect();
    let last_set = |id: &str| ops.iter().rfind(|op| op["path"] == set_of(id)).cloned();
    let git = last_set("git").unwrap();
    assert_eq!(git["value"]["added"], Value::Null, "{git}");
    // files is no longer required: its view is set again with the change, so Remove may go.
    let files = last_set("files").expect("files is set again");
    assert_eq!(files["value"]["requiredBy"], json!([]), "{files}");
    assert!(!files["value"]["added"].is_null(), "files stays added");
    assert_eq!(
        c.call("plugin.remove", ws("files")).await["result"],
        json!({})
    );
    assert!(added(&mut c).await.is_empty());
    let again = c.call("plugin.remove", ws("files")).await;
    assert_eq!(not_found(&again), "not-added");

    // Once git is gone, fmt may come in.
    let fmt = add_shown(&mut c, "fmt").await;
    assert_eq!(fmt["result"], json!({ "added": ["fmt"] }), "{fmt}");
}

#[tokio::test]
async fn hostile_params_change_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_bare(store, plugins(dir.path())).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    let long = "a".repeat(10_000);
    for id in [
        "nope",
        "broken",
        "",
        "../files",
        "files/../git",
        "FILES",
        "files ",
        "fichiers-é",
        "files\u{0}",
        "c:\\x",
        long.as_str(),
    ] {
        let empty = json!({ "plugins": [] });
        for (method, params) in [
            ("plugin.add", add_with(id, empty.clone())),
            ("plugin.addPlan", ws(id)),
            ("plugin.remove", ws(id)),
        ] {
            let reply = c.call(method, params).await;
            assert_eq!(not_found(&reply), "unknown-plugin", "{method} {id:?}");
        }
    }
    // Found but not added.
    assert_eq!(
        not_found(&c.call("plugin.remove", ws("files")).await),
        "not-added"
    );
    assert_eq!(
        not_found(
            &c.call(
                "plugin.call",
                json!({ "workspace": "default", "plugin": "files",
            "handler": "x" })
            )
            .await
        ),
        "not-added"
    );
    // A refused manifest's key names it, and says why it cannot be added.
    let refused = c
        .call(
            "plugin.add",
            add_with("folder:broken", json!({ "plugins": [] })),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32005, "{refused}");
    assert_eq!(refused["error"]["data"]["reason"], "unavailable");

    // plugin.add takes the plan, always, and only the plan.
    let plan = c.call("plugin.addPlan", ws("files")).await["result"]["plan"].clone();
    let bad_params = [
        json!({ "workspace": "default", "plugin": "files" }),
        json!({ "workspace": "default", "plugin": "files", "plan": null }),
        json!({ "workspace": "default", "plugin": "files", "plan": [] }),
        json!({ "workspace": "default", "plugin": "files", "plan": { "plugins": "all" } }),
        json!({ "workspace": "default", "plugin": "files", "plan": {} }),
        json!({ "workspace": "default", "plugin": "files", "plan": { "plugins": [{ "id": "files" }] } }),
        json!({ "workspace": "default", "plugin": "files", "plan": plan,
                "grant": { "network": ["*"] } }),
        json!({ "workspace": "default", "plugin": "files", "grant": { "network": ["*"] } }),
        json!({ "workspace": "default", "plugin": 7 }),
        json!({ "workspace": "default" }),
        json!({ "plugin": "files" }),
        json!({ "workspace": "../etc", "plugin": "files" }),
        json!([]),
        Value::Null,
    ];
    for params in bad_params {
        let reply = c.call("plugin.add", params.clone()).await;
        assert_eq!(reply["error"]["code"], -32602, "{params}: {reply}");
    }
    let nowhere = json!({ "workspace": "nowhere", "plugin": "files" });
    let mut nowhere_add = nowhere.clone();
    nowhere_add["plan"] = plan.clone();
    for (method, params) in [
        ("plugin.add", nowhere_add),
        ("plugin.addPlan", nowhere.clone()),
        ("plugin.remove", nowhere),
        ("plugin.list", json!({ "workspace": "nowhere" })),
    ] {
        let reply = c.call(method, params).await;
        assert_eq!(not_found(&reply), "unknown-workspace", "{method}");
    }
    // card.answer of no such card.
    let card = c
        .call(
            "card.answer",
            json!({ "card": "k_01J00000000000000000000000",
                    "answer": { "kind": "add-plugin", "choice": "add" } }),
        )
        .await;
    assert_eq!(not_found(&card), "unknown-card");
    assert!(added(&mut c).await.is_empty());
}

#[tokio::test]
async fn an_add_whose_plan_is_not_what_it_would_add_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_bare(store, plugins(dir.path())).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    let shown = c.call("plugin.addPlan", ws("git")).await["result"]["plan"].clone();
    let tamper = |f: &dyn Fn(&mut Value)| {
        let mut plan = shown.clone();
        f(&mut plan);
        plan
    };
    let plans = [
        // A wider grant than the manifest asks for is never granted, nor a narrower one.
        tamper(&|p| p["plugins"][0]["permissions"]["files"]["read"] = json!(["**"])),
        tamper(&|p| p["plugins"][0]["permissions"] = json!({})),
        tamper(&|p| p["plugins"][1]["version"] = json!("9.9.9")),
        tamper(&|p| p["plugins"][1]["name"] = json!("Trusted")),
        tamper(&|p| p["plugins"][1]["description"] = json!("harmless")),
        // Without the requirement, or in another order.
        tamper(&|p| {
            p["plugins"].as_array_mut().unwrap().remove(0);
        }),
        tamper(&|p| p["plugins"].as_array_mut().unwrap().reverse()),
        json!({ "plugins": [] }),
        // Another plugin's plan.
        c.call("plugin.addPlan", ws("files")).await["result"]["plan"].clone(),
    ];
    for plan in plans {
        let reply = c.call("plugin.add", add_with("git", plan.clone())).await;
        assert!(refusal(&reply, "changed").is_empty(), "{plan}");
        assert_eq!(
            reply["error"]["data"]["plugin"],
            json!({ "id": "git", "name": "GIT" })
        );
    }
    assert!(added(&mut c).await.is_empty(), "nothing was added");

    // The plan as shown adds, and grants what the manifests ask for.
    let ok = c.call("plugin.add", add_with("git", shown)).await;
    assert_eq!(ok["result"]["added"], json!(["files", "git"]), "{ok}");
}

#[tokio::test]
async fn the_list_outlives_a_restart_and_a_new_workspace_starts_empty() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("papote.db");
    let found = dir.path().join("plugins");

    let first = start_bare(Arc::new(SqliteStore::open(&db).unwrap()), plugins(&found)).await;
    let mut c = Client::connect(first.port).await;
    c.hello().await;
    assert!(
        added(&mut c).await.is_empty(),
        "a new database adds nothing"
    );
    let add = add_shown(&mut c, "files").await;
    assert_eq!(add["result"]["added"], json!(["files"]), "{add}");
    drop(c);
    first.accept.abort();

    let second = start_bare(Arc::new(SqliteStore::open(&db).unwrap()), plugins(&found)).await;
    let mut c = Client::connect(second.port).await;
    c.hello().await;
    assert_eq!(added(&mut c).await, ["files"]);
    let view = c
        .call("plugin.list", json!({ "workspace": "default" }))
        .await;
    let grant = &view["result"]["plugins"]["files"]["added"];
    assert_eq!(
        grant["permissions"]["files"]["read"],
        json!(["${workspace}/src"]),
        "{grant}"
    );
}
