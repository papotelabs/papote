//! The tools work in the calling conversation's working folder (a worktree under
//! `.papote/work/<slug>`), and the tab's handlers in the workspace folder.

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::{FakeClock, TempDir};
use crate::plugin::Wiki;

/// A workspace folder with `.papote/work/a`, as a Git worktree is.
fn server_in(dir: &TempDir) -> Server<Wiki> {
    std::fs::create_dir_all(dir.path().join(".papote/work/a")).unwrap();
    let wiki = Wiki::new(dir.path(), Box::new(FakeClock::default()), Box::new(papote_plugin_sdk::ids::new_uuid));
    Server::new(wiki)
}

fn request(server: &mut Server<Wiki>, method: &str, params: Value) -> Value {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    serde_json::from_str(&server.handle(&message).expect("an answer")).unwrap()
}

/// A tool call from a conversation working in `working` of the workspace `workspace` (host paths).
fn tool(server: &mut Server<Wiki>, name: &str, arguments: Value, working: Option<&str>, workspace: Option<&str>) -> Value {
    let mut meta = serde_json::Map::new();
    if let Some(working) = working {
        meta.insert("papote/workingFolder".into(), json!(working));
    }
    if let Some(workspace) = workspace {
        meta.insert("papote/workspaceFolder".into(), json!(workspace));
    }
    let answer = request(server, "tools/call", json!({ "name": name, "arguments": arguments, "_meta": meta }));
    answer["result"].clone()
}

fn data(result: &Value) -> Value {
    assert_ne!(result["isError"], true, "{result}");
    serde_json::from_str(result["content"][0]["text"].as_str().expect("a text")).expect("JSON")
}

fn refusal(result: &Value) -> String {
    assert_eq!(result["isError"], true, "{result}");
    result["content"][0]["text"].as_str().expect("a text").to_owned()
}

const WS: &str = "/host/ws";
const WORK: &str = "/host/ws/.papote/work/a";

#[test]
fn a_worktree_call_writes_its_index_and_pages_in_the_worktree() {
    let dir = TempDir::new();
    let mut server = server_in(&dir);

    let created = data(&tool(
        &mut server,
        "create",
        json!({ "name": "Idea", "description": "d", "markdown": "# Idea" }),
        Some(WORK),
        Some(WS),
    ));

    let work = dir.path().join(".papote/work/a/.papote");
    assert!(work.join("wiki.json").is_file());
    assert!(work.join("wiki/idea.md").is_file());
    assert!(!dir.path().join(".papote/wiki.json").exists());
    assert!(!dir.path().join(".papote/wiki").exists());
    assert_eq!(created["page"], ".papote/wiki/idea.md", "relative to the working folder: {created}");
}

#[test]
fn a_folder_setting_that_falls_back_to_the_default_is_the_worktrees_too() {
    let dir = TempDir::new();
    let mut server = server_in(&dir);
    let settings = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": { "folder": " " } } });
    assert!(server.handle(&settings.to_string()).is_none(), "a notification is not answered");

    data(&tool(
        &mut server,
        "create",
        json!({ "name": "Idea", "description": "d" }),
        Some(WORK),
        Some(WS),
    ));

    assert!(dir.path().join(".papote/work/a/.papote/wiki/idea.md").is_file());
}

#[test]
fn list_update_and_delete_work_in_the_worktree() {
    let dir = TempDir::new();
    let mut server = server_in(&dir);
    let call = |server: &mut Server<Wiki>, name: &str, arguments: Value| tool(server, name, arguments, Some(WORK), Some(WS));
    assert_eq!(
        data(&call(&mut server, "list", json!({})))["docs"],
        json!([]),
        "a worktree without a wiki lists nothing"
    );

    let id = data(&call(&mut server, "create", json!({ "name": "A", "description": "d" })))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    call(&mut server, "update", json!({ "id": id, "description": "changed" }));
    let listed = data(&call(&mut server, "list", json!({})));
    assert_eq!(listed["docs"][0]["description"], "changed", "{listed}");
    assert_eq!(
        data(&tool(&mut server, "list", json!({}), None, None))["docs"],
        json!([]),
        "the workspace's wiki is apart"
    );

    data(&call(&mut server, "delete", json!({ "id": id })));
    assert_eq!(data(&call(&mut server, "list", json!({})))["docs"], json!([]));
}

#[test]
fn the_workspace_folder_is_used_without_meta_or_when_it_is_the_working_folder() {
    let dir = TempDir::new();
    let mut server = server_in(&dir);

    data(&tool(&mut server, "create", json!({ "name": "One", "description": "d" }), None, None));
    data(&tool(&mut server, "create", json!({ "name": "Two", "description": "d" }), Some(WS), Some(WS)));
    data(&tool(
        &mut server,
        "create",
        json!({ "name": "Three", "description": "d" }),
        Some("/host/ws/"),
        Some(WS),
    ));

    let index: Value = serde_json::from_slice(&std::fs::read(dir.path().join(".papote/wiki.json")).unwrap()).unwrap();
    assert_eq!(index["docs"].as_array().unwrap().len(), 3);
    assert!(!dir.path().join(".papote/work/a/.papote").exists());
}

#[test]
fn windows_paths_are_placed_too() {
    let dir = TempDir::new();
    let mut server = server_in(&dir);

    data(&tool(
        &mut server,
        "create",
        json!({ "name": "W", "description": "d" }),
        Some(r"c:/WS/.papote\work\a"),
        Some(r"C:\ws"),
    ));
    data(&tool(
        &mut server,
        "create",
        json!({ "name": "X", "description": "d" }),
        Some(r"C:\ws"),
        Some(r"C:\ws"),
    ));

    assert!(dir.path().join(".papote/work/a/.papote/wiki.json").is_file());
    assert!(dir.path().join(".papote/wiki.json").is_file());
}

#[test]
fn the_tabs_handlers_see_the_workspaces_wiki_only() {
    let dir = TempDir::new();
    let mut server = server_in(&dir);
    data(&tool(
        &mut server,
        "create",
        json!({ "name": "In worktree", "description": "d" }),
        Some(WORK),
        Some(WS),
    ));
    data(&tool(&mut server, "create", json!({ "name": "In workspace", "description": "d" }), None, None));

    let listing = request(&mut server, "list", json!({}))["result"].clone();

    let docs = listing["docs"].as_array().expect("docs");
    assert_eq!(docs.len(), 1, "{listing}");
    assert_eq!(docs[0]["name"], "In workspace");
    assert_eq!(listing["file"], ".papote/wiki.json");
}

#[test]
fn a_call_that_cannot_be_placed_is_refused_and_writes_nothing() {
    let dir = TempDir::new();
    let mut server = server_in(&dir);
    let args = json!({ "name": "No", "description": "d" });
    let mut refused = |working: Option<&str>, workspace: Option<&str>| refusal(&tool(&mut server, "create", args.clone(), working, workspace));

    assert!(refused(Some("/elsewhere/a"), Some(WS)).contains("not inside the workspace folder"));
    assert!(refused(Some(WORK), None).contains("workspace folder"));
    assert!(refused(Some("/host/ws/.papote/work/gone"), Some(WS)).contains("removed"));
    assert!(refused(Some("/host/ws/.papote/work/../.."), Some(WS)).contains(".."));
    assert!(refused(Some("/host/ws/other"), Some(WS)).contains("outside .papote"));
    assert!(refused(Some(r"D:\ws\.papote\work\a"), Some(r"C:\ws")).contains("not inside"));

    assert!(!dir.path().join(".papote/wiki.json").exists());
    assert!(!dir.path().join(".papote/work/a/.papote").exists());
}

#[cfg(unix)]
#[test]
fn a_link_in_the_path_is_refused() {
    let dir = TempDir::new();
    let mut server = server_in(&dir);
    let outside = TempDir::new();
    std::os::unix::fs::symlink(outside.path(), dir.path().join(".papote/work/link")).unwrap();

    let result = tool(&mut server, "list", json!({}), Some("/host/ws/.papote/work/link"), Some(WS));

    assert!(refusal(&result).contains("link"));
}
