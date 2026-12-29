//! The protocol end to end, natively, on a temporary folder: the handlers, the version check,
//! the `changed` event, the tools and the file never written over when unreadable.

use crate::automate::Automations;
use crate::plugin::{Dashboard, Slots};
use crate::store::{FILE, Store};
use papote_plugin_sdk::Server;
use papote_plugin_sdk::ids::new_id;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct Lent;

impl Slots for Lent {
    fn list(&mut self, _slot: &str) -> Result<Value, String> {
        Ok(json!({
            "contributions": [{ "plugin": "runner", "id": "runs", "title": "Runs", "view": "p.js", "priority": 0, "entry": { "width": 2, "height": 3 } }],
            "unavailable": [], "errors": [],
            "plugins": [{ "id": "dashboard", "name": "Dashboard" }, { "id": "runner", "name": "Runner" }, { "id": "git", "name": "Git" }],
            "withheld": [{ "plugin": "git", "id": "branch", "reason": "when" }]
        }))
    }
}

/// The core's automations, faked: every request is kept in `calls`; while `down`, each is refused
/// as for a plugin without the grant. The agent `ghost` is refused until `ghost` is set (the agent
/// was added since).
#[derive(Clone, Default)]
pub(crate) struct Core {
    pub calls: Rc<RefCell<Vec<(String, Value)>>>,
    pub down: Rc<Cell<bool>>,
    pub ghost: Rc<Cell<bool>>,
}

impl Core {
    /// The lists sent with `automation.sync`, oldest first.
    pub fn synced(&self) -> Vec<Value> {
        let calls = self.calls.borrow();
        let sent = calls.iter().filter(|(m, _)| m == "automation.sync");
        sent.map(|(_, p)| p["automations"].clone()).collect()
    }
}

impl Automations for Core {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        self.calls.borrow_mut().push((method.to_owned(), params.clone()));
        if self.down.get() {
            return Err(format!("{method}: plugin dashboard is not granted automations"));
        }
        let state = |key: &Value| json!({ "key": key, "approved": false, "hash": "h" });
        Ok(match method {
            "automation.sync" => {
                let list = params["automations"].as_array().unwrap();
                let unknown = |a: &Value| a["agent"] == "ghost" && !self.ghost.get();
                let refused: Vec<Value> = list.iter().enumerate().filter(|(_, a)| unknown(a)).map(|(i, a)| json!({ "index": i, "key": a["key"], "code": -32602, "reason": "unknown-agent", "message": "the agent \"ghost\" is not in this workspace" })).collect();
                let states: Vec<Value> = list.iter().filter(|a| !unknown(a)).map(|a| state(&a["key"])).collect();
                if refused.is_empty() {
                    json!({ "states": states })
                } else {
                    json!({ "states": states, "refused": refused })
                }
            }
            "automation.state" => {
                json!({ "states": params["keys"].as_array().map_or_else(|| vec![state(&json!("p_all"))], |keys| keys.iter().map(state).collect()) })
            }
            "automation.stop" => json!({ "stopped": true }),
            other => panic!("the backend sent the core {other}"),
        })
    }
}

/// A Note panel as the file holds it, on its own row.
pub(crate) fn note(id: &str, row: u32, config: Value) -> Value {
    json!({ "id": id, "plugin": "dashboard", "panel": "note", "title": format!("Note {id}"), "width": 2, "height": "fit", "column": 1, "row": row, "config": config })
}

/// An automation as a Note's config holds it.
pub(crate) fn automation(prompt: &str) -> Value {
    json!({ "prompt": prompt, "agent": "assistant", "trigger": { "kind": "daily", "at": "07:30" } })
}

/// Writes `dashboards.json` with one dashboard, `d_first`, of `panels`, as a pull would.
pub(crate) fn write_file(dir: &Path, panels: Value) {
    let book = json!({ "version": 1, "dashboards": [{ "id": "d_first", "name": "Dashboard", "icon": "house", "panels": panels }] });
    std::fs::write(dir.join(FILE), serde_json::to_string_pretty(&book).unwrap()).unwrap();
}

/// A server as [`plugin`], talking to `core`.
pub(crate) fn plugin_with(dir: &PathBuf, core: &Core) -> P {
    let dashboard = Dashboard::new(Store::new(dir), Box::new(Lent)).with_automations(Box::new(core.clone()));
    Server::new(dashboard).with_settings(|| Ok("{}".into()))
}

/// Sends a notification.
pub(crate) fn tell(p: &mut P, method: &str, params: Value) {
    let msg = json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string();
    assert!(p.handle(&msg).is_none());
}

/// The `view.event`s queued, `(name, data)`, taken.
pub(crate) fn events(p: &mut P) -> Vec<(String, Value)> {
    let sent = p.outbox().take();
    let notes = sent.iter().map(|m| serde_json::from_str::<Value>(m).unwrap());
    notes
        .map(|m| (m["params"]["name"].as_str().unwrap().to_owned(), m["params"]["data"].clone()))
        .collect()
}

/// A temporary folder, removed when the test ends.
pub(crate) struct Folder(PathBuf);

impl std::ops::Deref for Folder {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn folder() -> Folder {
    let dir = std::env::temp_dir().join(format!("papote-dashboard-{}", new_id("x")));
    std::fs::create_dir_all(&dir).unwrap();
    Folder(dir)
}

pub(crate) type P = Server<Dashboard>;

/// A server whose settings are known (the manifest's defaults), so no request asks for them.
fn plugin(dir: &PathBuf) -> P {
    Server::new(Dashboard::new(Store::new(dir), Box::new(Lent))).with_settings(|| Ok("{}".into()))
}

pub(crate) fn call(p: &mut P, method: &str, params: Value) -> Value {
    let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    let answer: Value = serde_json::from_str(&p.handle(&msg).unwrap()).unwrap();
    assert_eq!(answer["id"], 1);
    answer
}

pub(crate) fn tool(p: &mut P, name: &str, arguments: Value) -> (Value, bool) {
    let r = call(p, "tools/call", json!({ "name": name, "arguments": arguments }))["result"].clone();
    let text = r["content"][0]["text"].as_str().unwrap().to_owned();
    (serde_json::from_str(&text).unwrap_or(Value::String(text)), r["isError"] == true)
}

#[test]
fn a_new_workspace_reads_one_dashboard_and_writes_the_file_on_the_first_change() {
    let dir = folder();
    let mut p = plugin(&dir);
    let read = call(&mut p, "dashboards.read", json!({}))["result"].clone();
    assert_eq!(read["state"], "missing");
    assert_eq!(read["version"], "");
    assert_eq!(read["dashboards"][0]["name"], "Dashboard");
    assert_eq!(read["limits"]["maxPanels"], 12);
    assert!(!dir.join(FILE).exists());

    let mut d = read["dashboards"][0].clone();
    d["panels"] = json!([{ "id": "p_n", "plugin": "dashboard", "panel": "note", "title": "Note", "width": 2, "height": "fit", "column": 1, "row": 1, "config": { "text": "hi" } }]);
    let saved = call(&mut p, "dashboard.save", json!({ "version": "", "dashboard": d }))["result"].clone();
    let version = saved["version"].as_str().unwrap().to_owned();
    assert_eq!(version.len(), 12);
    let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
    // Pretty-printed (the keys' order may follow serde_json's `preserve_order`, so it is not asserted).
    assert!(text.starts_with("{\n  \"") && text.ends_with("}\n"), "pretty: {text}");
    assert!(serde_json::from_str::<Value>(&text).unwrap()["dashboards"].is_array());
    let event: Value = serde_json::from_str(p.outbox().messages().last().unwrap()).unwrap();
    assert_eq!(event["params"], json!({ "name": "changed", "data": { "version": version } }));

    // A save from a stale read is refused, not written.
    let stale = call(&mut p, "dashboard.save", json!({ "version": "", "dashboard": d }))["result"].clone();
    assert_eq!(stale["conflict"]["version"], version.as_str());
}

#[test]
fn todo_operations_need_no_version_and_tell_the_views() {
    let dir = folder();
    let mut p = plugin(&dir);
    let (added, err) = tool(&mut p, "add_panel", json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": "todos" }));
    assert!(!err, "{added}");
    assert_eq!(added["width"], 1);
    assert_eq!(added["height"], 3);
    let instance = added["id"].as_str().unwrap().to_owned();
    p.outbox().take();
    let item = call(&mut p, "todo.add", json!({ "instance": instance, "text": "Ship it" }))["result"].clone();
    assert_eq!(item["item"]["text"], "Ship it");
    assert_eq!(p.outbox().messages().len(), 1);
    let todo = item["item"]["id"].as_str().unwrap().to_owned();
    let set = call(&mut p, "todo.set", json!({ "instance": instance, "todo": todo, "done": true }))["result"].clone();
    assert_eq!(set["done"], true);
    let cleared = call(&mut p, "todo.clear-done", json!({ "instance": instance }))["result"].clone();
    assert_eq!(cleared["cleared"], 1);
    let bad = call(&mut p, "todo.add", json!({ "instance": instance }));
    assert_eq!(bad["error"]["code"], -32000);
}

#[test]
fn the_tools_list_create_add_a_lent_panel_move_and_refuse_a_stale_version() {
    let dir = folder();
    let mut p = plugin(&dir);
    let tools = call(&mut p, "tools/list", json!({}))["result"]["tools"].as_array().unwrap().len();
    assert_eq!(tools, 13);
    let (made, _) = tool(&mut p, "create_dashboard", json!({ "name": "Release", "icon": "house" }));
    let dash = made["id"].as_str().unwrap().to_owned();
    let (list, _) = tool(&mut p, "list_dashboards", json!({}));
    assert_eq!(list["dashboards"].as_array().unwrap().len(), 2);
    let (runs, err) = tool(&mut p, "add_panel", json!({ "dashboard": dash, "plugin": "runner", "panel": "runs" }));
    assert!(!err, "{runs}");
    assert_eq!((runs["width"].clone(), runs["height"].clone()), (json!(2), json!(3)));
    let (missing, err) = tool(&mut p, "add_panel", json!({ "dashboard": dash, "plugin": "git", "panel": "branch" }));
    assert!(
        err && missing.as_str().unwrap().contains("switched off in the Git plugin's settings"),
        "{missing}"
    );
    let (absent, err) = tool(&mut p, "add_panel", json!({ "dashboard": dash, "plugin": "github", "panel": "prs" }));
    assert!(err && absent.as_str().unwrap().contains("the github plugin is not added"), "{absent}");
    let (got, _) = tool(&mut p, "get_dashboard", json!({ "dashboard": dash }));
    let (stale, err) = tool(
        &mut p,
        "move_panel",
        json!({ "panel": runs["id"], "column": 3, "row": 1, "version": "000000000000" }),
    );
    assert!(err && stale.as_str().unwrap().contains("changed since you read them"));
    let (moved, err) = tool(
        &mut p,
        "move_panel",
        json!({ "panel": runs["id"], "column": 3, "row": 1, "version": got["version"] }),
    );
    assert!(!err, "{moved}");
    assert_eq!(moved["version"].as_str().unwrap().len(), 12);
    let (stale, err) = tool(
        &mut p,
        "rename_dashboard",
        json!({ "dashboard": dash, "name": "Ship", "version": "000000000000" }),
    );
    assert!(err && stale.as_str().unwrap().contains("changed since you read them"), "{stale}");
    let (stale, err) = tool(&mut p, "delete_dashboard", json!({ "dashboard": dash, "version": "000000000000" }));
    assert!(err && stale.as_str().unwrap().contains("changed since you read them"), "{stale}");
    let (renamed, err) = tool(
        &mut p,
        "rename_dashboard",
        json!({ "dashboard": dash, "name": "Ship", "version": moved["version"] }),
    );
    assert!(!err, "{renamed}");
    let now = renamed["version"].clone();
    assert_eq!(now.as_str().unwrap().len(), 12);
    let (deleted, err) = tool(&mut p, "delete_dashboard", json!({ "dashboard": dash, "version": now }));
    assert!(!err, "{deleted}");
    assert_eq!(deleted["deletedPanels"], 1);
}

#[test]
fn an_unreadable_file_is_said_and_never_written_over() {
    let dir = folder();
    let text = "{\n<<<<<<< HEAD\n\"version\": 1\n=======\n>>>>>>> theirs\n}";
    std::fs::write(dir.join(FILE), text).unwrap();
    let mut p = plugin(&dir);
    let read = call(&mut p, "dashboards.read", json!({}))["result"].clone();
    assert_eq!(read["state"], "unreadable");
    assert!(read["reason"].as_str().unwrap().contains("conflict markers (line 2)"));
    let (refused, err) = tool(&mut p, "create_dashboard", json!({ "name": "X" }));
    assert!(err && refused.as_str().unwrap().contains("Nothing is saved over it"));
    let todo = call(&mut p, "todo.add", json!({ "instance": "p_x", "text": "a" }));
    assert!(todo["error"]["message"].as_str().unwrap().contains("Could not read"));
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), text);
}

#[test]
fn a_move_that_would_push_a_panel_past_the_last_row_is_refused_and_the_file_stays_readable() {
    let dir = folder();
    let mut p = plugin(&dir);
    let (a, _) = tool(
        &mut p,
        "add_panel",
        json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": "note", "column": 1, "row": 1000, "width": 1, "height": 1 }),
    );
    let (b, err) = tool(
        &mut p,
        "add_panel",
        json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": "note", "column": 3, "row": 1, "width": 1, "height": 1 }),
    );
    assert!(!err, "{a} {b}");
    let before = std::fs::read_to_string(dir.join(FILE)).unwrap();
    let (refused, err) = tool(&mut p, "move_panel", json!({ "panel": b["id"], "column": 1, "row": 1000 }));
    assert!(err && refused.as_str().unwrap().contains("no room"), "{refused}");
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), before);
    let read = call(&mut p, "dashboards.read", json!({}))["result"].clone();
    assert_eq!(read["state"], "ok");
}

#[test]
fn a_change_the_reader_would_refuse_is_never_written() {
    let dir = folder();
    let mut p = plugin(&dir);
    tool(&mut p, "add_panel", json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": "note" }));
    let before = std::fs::read_to_string(dir.join(FILE)).unwrap();
    let mut out = papote_plugin_sdk::Outbox::default();
    let r = p.plugin.change(&mut out, None, |b, _| {
        b.dashboards[0].panels[0].row = 1001;
        Ok(())
    });
    assert!(matches!(r, Err(crate::plugin::Refused::Failed(ref w)) if w.contains("unreadable")), "{r:?}");
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), before);
}

#[test]
fn a_file_over_1_mib_is_read_as_unreadable() {
    let dir = folder();
    std::fs::write(dir.join(FILE), " ".repeat(crate::store::MAX_FILE as usize + 1)).unwrap();
    let mut p = plugin(&dir);
    let read = call(&mut p, "dashboards.read", json!({}))["result"].clone();
    assert_eq!(read["state"], "unreadable");
    assert!(read["reason"].as_str().unwrap().contains("larger than 1 MiB"), "{read}");
}

#[test]
fn a_save_that_would_pass_1_mib_is_refused_and_the_file_stays_readable() {
    let dir = folder();
    let mut p = plugin(&dir);
    let raise = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": { "maxConfigKB": 1024 } } });
    p.handle(&raise.to_string());
    let (note, err) = tool(&mut p, "add_panel", json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": "note" }));
    assert!(!err, "{note}");
    let before = std::fs::read_to_string(dir.join(FILE)).unwrap();
    let text = "x".repeat(1024 * 1024 - 100);
    let (refused, err) = tool(&mut p, "write_note", json!({ "panel": note["id"], "text": text }));
    assert!(err && refused.as_str().unwrap().contains("1 MiB"), "{refused}");
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), before);
    let read = call(&mut p, "dashboards.read", json!({}))["result"].clone();
    assert_eq!(read["state"], "ok");
}

#[test]
fn a_todo_list_over_a_lowered_limit_can_still_be_shrunk() {
    let dir = folder();
    let mut p = plugin(&dir);
    let (added, _) = tool(&mut p, "add_panel", json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": "todos" }));
    let instance = added["id"].as_str().unwrap().to_owned();
    let long = "x".repeat(900);
    let mut ids = Vec::new();
    for _ in 0..3 {
        let r = call(&mut p, "todo.add", json!({ "instance": instance, "text": long }))["result"].clone();
        ids.push(r["item"]["id"].as_str().unwrap().to_owned());
    }
    let lower = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": { "maxConfigKB": 1 } } });
    p.handle(&lower.to_string());
    let set = call(&mut p, "todo.set", json!({ "instance": instance, "todo": ids[0], "done": true }));
    assert_eq!(set["result"]["done"], true, "{set}");
    let cleared = call(&mut p, "todo.clear-done", json!({ "instance": instance }));
    assert_eq!(cleared["result"]["cleared"], 1, "{cleared}");
    let removed = call(&mut p, "todo.remove", json!({ "instance": instance, "todo": ids[1] }));
    assert!(removed["result"]["version"].is_string(), "{removed}");
    let grown = call(&mut p, "todo.add", json!({ "instance": instance, "text": long }));
    assert!(grown["error"]["message"].as_str().unwrap().starts_with("Not added: Too large"), "{grown}");
}

#[test]
fn a_change_with_an_old_version_is_refused_and_writes_nothing() {
    let dir = folder();
    let mut p = plugin(&dir);
    let d = call(&mut p, "dashboards.read", json!({}))["result"]["dashboards"][0].clone();
    let v1 = call(&mut p, "dashboard.save", json!({ "version": "", "dashboard": d }))["result"]["version"].clone();
    call(&mut p, "dashboard.create", json!({ "version": v1, "name": "Two" }));
    let after = std::fs::read_to_string(dir.join(FILE)).unwrap();
    for (method, params) in [
        ("dashboard.save", json!({ "version": v1, "dashboard": d })),
        ("dashboard.create", json!({ "version": v1, "name": "Three" })),
        ("dashboard.delete", json!({ "version": v1, "id": "d_first" })),
        ("dashboards.order", json!({ "version": v1, "ids": [] })),
    ] {
        let r = call(&mut p, method, params)["result"].clone();
        assert!(r["conflict"]["version"].is_string(), "{method}: {r}");
    }
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), after);
}

#[test]
fn an_order_with_an_id_that_is_not_text_is_refused_by_its_type() {
    let dir = folder();
    let mut p = plugin(&dir);
    let r = call(&mut p, "dashboards.order", json!({ "version": "", "ids": ["d_first", 3] }));
    assert_eq!(r["error"]["message"], "ids is a list of dashboard ids", "{r}");
}

#[test]
fn search_finds_the_first_dashboard_before_the_file_exists() {
    let dir = folder();
    let mut p = plugin(&dir);
    let found = call(&mut p, "search", json!({ "workspace": "dev", "query": "dash" }))["result"].clone();
    assert_eq!(found["results"][0]["title"], "Dashboard");
    assert!(!dir.join(FILE).exists());
}

#[test]
fn search_keeps_the_best_within_the_limit_counts_the_rest_and_says_the_panels() {
    let dir = folder();
    let mut p = plugin(&dir);
    for name in ["Old release", "Release 0.9", "Releases"] {
        tool(&mut p, "create_dashboard", json!({ "name": name }));
    }
    let (added, err) = tool(&mut p, "add_panel", json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": "todos" }));
    assert!(!err, "{added}");
    let mut ask = |query: &str, limit: Value| call(&mut p, "search", json!({ "workspace": "dev", "query": query, "seq": 1, "limit": limit }));
    let rows = |r: &Value| -> Vec<(String, f64)> {
        let list = r["result"]["results"].as_array().unwrap().iter();
        list.map(|x| (x["title"].as_str().unwrap().to_owned(), x["score"].as_f64().unwrap())).collect()
    };

    let two = ask("RELEASE", json!(2));
    assert_eq!(
        rows(&two),
        [("Release 0.9".to_owned(), 0.9), ("Releases".to_owned(), 0.9)],
        "a name that starts with the query is kept first"
    );
    assert_eq!(two["result"]["more"], 1);
    let all = ask("release", json!(100));
    assert_eq!((rows(&all).len(), all["result"]["more"].clone()), (3, json!(0)));
    assert_eq!(rows(&all)[2], ("Old release".to_owned(), 0.6));
    assert_eq!(all["result"]["results"][2]["detail"], "No panels");
    let first = ask("dash", json!(1));
    assert_eq!(
        (first["result"]["results"][0]["detail"].clone(), first["result"]["more"].clone()),
        (json!("1 panel"), json!(0))
    );
    assert_eq!(ask("  ", json!(8))["result"], json!({ "seq": 1, "results": [] }));
    for outside in [0, 101] {
        assert!(ask("release", json!(outside))["error"].is_object(), "a limit of {outside} is refused");
    }
}

#[test]
fn an_unknown_tool_is_refused_without_reading_the_file() {
    let dir = folder();
    std::fs::write(dir.join(FILE), "not json").unwrap();
    let mut p = plugin(&dir);
    let (r, err) = tool(&mut p, "no_such_tool", json!({}));
    assert!(err && r.as_str().unwrap().contains("Unknown tool no_such_tool"), "{r}");
}

#[test]
fn a_save_removes_the_temporary_files_a_killed_write_left() {
    let dir = folder();
    let stale = dir.join(".dashboards.json.w_dead.tmp");
    let other = dir.join("keep.txt");
    std::fs::write(&stale, "x").unwrap();
    std::fs::write(&other, "x").unwrap();
    let mut p = plugin(&dir);
    tool(&mut p, "create_dashboard", json!({ "name": "X" }));
    assert!(!stale.exists());
    assert!(other.exists() && dir.join(FILE).exists());
}

#[test]
fn slot_changed_and_settings_reach_the_views_and_search_finds_dashboards() {
    let dir = folder();
    let mut p = plugin(&dir);
    let note = |m: &str, params: Value| json!({ "jsonrpc": "2.0", "method": m, "params": params }).to_string();
    assert!(p.handle(&note("slot.changed", json!({ "slot": "dashboard.panel" }))).is_none());
    assert!(p.handle(&note("papote/settings.changed", json!({ "settings": { "maxPanels": 4 } }))).is_none());
    let names: Vec<String> = p
        .outbox()
        .messages()
        .iter()
        .map(|m| serde_json::from_str::<Value>(m).unwrap()["params"]["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["contributions", "limits"]);
    assert_eq!(p.plugin.limits.max_panels, 4);
    tool(&mut p, "create_dashboard", json!({ "name": "Release 0.9" }));
    let found = call(&mut p, "search", json!({ "workspace": "dev", "query": "rel", "seq": 3 }))["result"].clone();
    assert_eq!(found["seq"], 3);
    assert_eq!(found["results"][0]["title"], "Release 0.9");
    assert!(found["results"][0]["action"]["route"].as_str().unwrap().starts_with("/w/dev/dashboard/d_"));
}
