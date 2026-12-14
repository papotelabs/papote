//! Over the socket: `general.get` / `general.set` ("New workspaces go in", Settings › General)
//! and `papote.create_workspace` from a conversation outside any workspace: a new folder under
//! that setting, an existing folder opened, a clone refused when git is missing; each moving
//! the conversation into the workspace made, or leaving it where it was.

use crate::common;

use common::*;
use papote_server::workspace_folders::GitSearch;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// A server whose git is looked for on `git`.
async fn server(git: GitSearch) -> Server {
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.git = git;
    start_stores_bare(stores, papote_plugin_host::Catalog::default()).await
}

fn text(p: &Path) -> String {
    p.display().to_string()
}

/// Sets "New workspaces go in" to `root`; answers the view.
async fn set_root(c: &mut Client, root: &Path) -> Value {
    let set = c
        .call("general.set", json!({ "newWorkspacesFolder": text(root) }))
        .await;
    set["result"].clone()
}

/// Runs one `papote.create_workspace` call with `input` in a new conversation outside any
/// workspace; answers the conversation's id and the call's result block.
async fn create_through_the_tool(c: &mut Client, s: &Server, input: Value) -> (String, Value) {
    let created = c.call("conversation.create", json!({})).await;
    let id = created["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    s.provider
        .push_tool_call("toolu_1", "papote__create_workspace", input);
    s.provider.push_text("Done.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Set me up." }),
    )
    .await;
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    let request = s.provider.requests().pop().unwrap();
    let result = &request.messages.last().unwrap().blocks[0];
    (id, serde_json::to_value(result).unwrap())
}

async fn header(c: &mut Client, id: &str) -> Value {
    let snap = c
        .call("sub", json!({ "topic": format!("conversation/{id}") }))
        .await;
    snap["result"]["snapshot"]["conversation"].clone()
}

async fn workspace(c: &mut Client, slug: &str) -> Option<Value> {
    let list = c.call("workspace.list", json!({})).await;
    list["result"]["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["slug"] == slug)
        .cloned()
}

#[tokio::test]
async fn the_new_workspaces_folder_is_read_set_checked_and_announced() {
    let s = server(GitSearch::default()).await;
    let mut c = Client::connect(s.port).await;
    c.hello().await;
    let got = c.call("general.get", json!({})).await;
    // `Stores::sqlite` knows no home folder: no default; and it has the auto title off.
    assert_eq!(
        got["result"],
        json!({
            "newWorkspacesFolder": null,
            "defaultNewWorkspacesFolder": null,
            "autoTitle": false,
            "autoTitleModel": { "kind": "tier", "tier": "fast" },
            "automationConcurrency": 2,
            "automationRunsKept": 5,
        })
    );
    // The limits of automated runs: set within their ranges, refused out of them.
    let limits = json!({ "automationConcurrency": 4, "automationRunsKept": 50 });
    let set = c.call("general.set", limits).await;
    assert_eq!(set["result"]["automationConcurrency"], 4, "{set}");
    assert_eq!(set["result"]["automationRunsKept"], 50, "{set}");
    c.notification("general.changed").await;
    for bad in [
        json!({ "automationConcurrency": 9 }),
        json!({ "automationRunsKept": 0 }),
    ] {
        let r = c.call("general.set", bad.clone()).await;
        assert_eq!(r["error"]["code"], -32602, "{bad}: {r}");
    }

    let tmp = tempfile::tempdir().unwrap();
    let view = set_root(&mut c, tmp.path()).await;
    assert_eq!(view["newWorkspacesFolder"], text(tmp.path()));
    let changed = c.notification("general.changed").await;
    assert_eq!(changed["params"], view);
    let got = c.call("general.get", json!({})).await;
    assert_eq!(got["result"], view);

    let file = tmp.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    for bad in [
        json!("relative/x"),
        json!("  "),
        json!(r"\\host\share"),
        json!(text(&file)),
        // Under a file: it could never be made a folder.
        json!(text(&file.join("sub").join("deeper"))),
    ] {
        let r = c
            .call("general.set", json!({ "newWorkspacesFolder": bad }))
            .await;
        assert_eq!(r["error"]["code"], -32602, "{bad}: {r}");
    }
    let r = c.call("general.set", json!({ "folder": "x" })).await;
    assert_eq!(r["error"]["code"], -32602, "{r}");

    let reset = c
        .call("general.set", json!({ "newWorkspacesFolder": null }))
        .await;
    assert_eq!(reset["result"]["newWorkspacesFolder"], Value::Null);
}

#[tokio::test]
async fn a_new_workspace_gets_a_folder_under_the_setting_and_the_conversation() {
    let s = server(GitSearch::default()).await;
    let mut c = Client::connect(s.port).await;
    c.hello().await;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Papote");
    set_root(&mut c, &root).await;

    let (id, result) = create_through_the_tool(
        &mut c,
        &s,
        json!({ "name": "Diet plan", "folder": { "kind": "new" } }),
    )
    .await;
    let folder = root.join("diet-plan");
    assert_eq!(result["isError"], false, "{result}");
    let content = result["content"].as_str().unwrap();
    assert!(content.contains("slug diet-plan"), "{content}");
    assert!(content.contains(&text(&folder)), "{content}");
    assert!(folder.is_dir());
    let ws = workspace(&mut c, "diet-plan").await.unwrap();
    assert_eq!(ws["name"], "Diet plan");
    assert_eq!(ws["folder"], text(&folder));
    assert_eq!(header(&mut c, &id).await["workspace"], "diet-plan");

    // The same name again: the next slug, and its own folder.
    let (_, result) = create_through_the_tool(
        &mut c,
        &s,
        json!({ "name": "Diet plan", "folder": { "kind": "new" } }),
    )
    .await;
    assert_eq!(result["isError"], false, "{result}");
    assert!(root.join("diet-plan-2").is_dir());
}

#[tokio::test]
async fn an_existing_folder_is_opened_and_a_full_one_is_never_taken_as_new() {
    let s = server(GitSearch::default()).await;
    let mut c = Client::connect(s.port).await;
    c.hello().await;
    let tmp = tempfile::tempdir().unwrap();
    let mine = tmp.path().join("site");
    std::fs::create_dir(&mine).unwrap();
    std::fs::write(mine.join("index.html"), "<p>hi</p>").unwrap();

    let (id, result) = create_through_the_tool(
        &mut c,
        &s,
        json!({ "name": "Site", "folder": { "kind": "open", "path": text(&mine) } }),
    )
    .await;
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(
        workspace(&mut c, "site").await.unwrap()["folder"],
        text(&mine)
    );
    assert_eq!(header(&mut c, &id).await["workspace"], "site");

    let (id, result) = create_through_the_tool(
        &mut c,
        &s,
        json!({ "name": "Other", "folder": { "kind": "new", "path": text(&mine) } }),
    )
    .await;
    assert_eq!(result["isError"], true, "{result}");
    assert!(
        result["content"].as_str().unwrap().contains("not empty"),
        "{result}"
    );
    assert!(workspace(&mut c, "other").await.is_none());
    assert_eq!(header(&mut c, &id).await["workspace"], Value::Null);
    assert!(mine.join("index.html").is_file());
}

#[tokio::test]
async fn a_clone_without_git_says_git_is_missing_and_makes_nothing() {
    let s = server(GitSearch::Path(std::ffi::OsString::new())).await;
    let mut c = Client::connect(s.port).await;
    c.hello().await;
    let tmp = tempfile::tempdir().unwrap();
    set_root(&mut c, tmp.path()).await;

    let (id, result) = create_through_the_tool(
        &mut c,
        &s,
        json!({ "name": "Repo", "folder": { "kind": "clone", "url": "https://example.com/r.git" } }),
    )
    .await;
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(
        result["content"],
        papote_core::create_workspace::GIT_MISSING,
        "{result}"
    );
    assert!(workspace(&mut c, "repo").await.is_none());
    assert!(!tmp.path().join("repo").exists());
    assert_eq!(header(&mut c, &id).await["workspace"], Value::Null);
}
