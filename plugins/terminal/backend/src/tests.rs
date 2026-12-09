//! The handlers against a stand-in core, through the SDK's `Server` as Papote would call them.

use crate::core::Core;
use crate::layout::{FILE, Layout, MAX_TABS, Tab};
use crate::plugin::{CALLS, Terminal, params_of};
use crate::status;
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

/// What the stand-in core was asked, and what it answers by method.
#[derive(Default)]
pub(crate) struct Script {
    pub(crate) asked: Vec<(String, Value)>,
    pub(crate) sessions: Vec<Value>,
    pub(crate) refuse: Option<String>,
    /// The last session number given; the next `create` is `t_<next + 1>`.
    pub(crate) next: usize,
}

#[derive(Clone, Default)]
pub(crate) struct FakeCore(pub(crate) Rc<RefCell<Script>>);

impl Core for FakeCore {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        let mut s = self.0.borrow_mut();
        s.asked.push((method.to_owned(), serde_json::from_str(params).unwrap()));
        if let Some(why) = &s.refuse {
            return Err(why.clone());
        }
        let p: Value = serde_json::from_str(params).unwrap();
        let answer = match method {
            "terminal.list_profiles" => {
                json!({ "profiles": [{ "id": "pwsh", "name": "PowerShell 7", "icon": "terminal", "source": "detected", "default": true }], "chosenMissing": false })
            }
            "terminal.list_sessions" => json!({ "sessions": s.sessions }),
            "terminal.create" => {
                s.next += 1;
                let id = format!("t_{}", s.next);
                // A custom profile's session reports its id as its profile, as the core's does.
                let profile = p["profile"].as_str().or(p["custom"]["id"].as_str()).unwrap_or("pwsh");
                let row = json!({ "session": id, "name": p["name"], "profile": profile, "cwd": "C:\\work", "state": "running" });
                s.sessions.push(row);
                json!({ "session": id, "name": p["name"], "profile": profile, "cwd": "C:\\work", "link": format!("terminal:{id}") })
            }
            "terminal.close" => {
                s.sessions.retain(|r| r["session"] != p["session"]);
                json!({ "ended": true, "exitCode": 0 })
            }
            "terminal.rename" => {
                let name = p["name"].as_str().map(str::trim).filter(|n| !n.is_empty());
                if name.is_some_and(|n| n.chars().count() > 60) {
                    return Err("terminal.rename: the name is at most 60 characters".into());
                }
                json!({ "name": name })
            }
            "terminal.share" => json!({ "share": p["share"] }),
            "terminal.hold" => json!({ "held": true }),
            "terminal.release" => json!({ "held": false }),
            other => return Err(format!("no method {other}")),
        };
        Ok(answer.to_string())
    }
}

/// A fresh data folder for one test.
pub(crate) fn data_folder() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("papote-terminal-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(crate) struct Rig {
    pub(crate) server: Server<Terminal>,
    pub(crate) core: FakeCore,
    pub(crate) data: PathBuf,
}

impl Rig {
    pub(crate) fn new() -> Rig {
        Rig::in_folder(data_folder())
    }

    pub(crate) fn in_folder(data: PathBuf) -> Rig {
        let core = FakeCore::default();
        let server = Server::new(Terminal::new(Box::new(core.clone()), &data));
        Rig { server, core, data }
    }

    /// Sends handler `method` with `params`: the result, or the error object.
    pub(crate) fn call(&mut self, method: &str, params: Value) -> Result<Value, Value> {
        let message = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
        let answer: Value = serde_json::from_str(&self.server.handle(&message.to_string()).unwrap()).unwrap();
        assert_eq!(answer["id"], 7);
        match answer.get("error") {
            Some(e) => Err(e.clone()),
            None => Ok(answer["result"].clone()),
        }
    }

    pub(crate) fn asked(&self) -> Vec<(String, Value)> {
        self.core.0.borrow().asked.clone()
    }

    /// The `status.changed` values sent since the last look.
    fn statuses(&mut self) -> Vec<Value> {
        self.server
            .outbox()
            .take()
            .iter()
            .map(|m| serde_json::from_str::<Value>(m).unwrap())
            .filter(|m| m["method"] == "status.changed")
            .map(|m| {
                assert_eq!(m["params"]["id"], status::ITEM);
                m["params"]["value"].clone()
            })
            .collect()
    }
}

#[test]
fn every_handler_forwards_to_its_core_method_with_v1() {
    let mut rig = Rig::new();
    rig.call("list_profiles", json!({ "refresh": true })).unwrap();
    rig.call("list_sessions", json!({})).unwrap();
    rig.call("share", json!({ "session": "t_1", "share": "read" })).unwrap();
    rig.call("hold", json!({ "session": "t_1" })).unwrap();
    rig.call("release", json!({ "session": "t_1" })).unwrap();
    assert_eq!(
        rig.asked(),
        [
            ("terminal.list_profiles".into(), json!({ "v": 1, "refresh": true })),
            ("terminal.list_sessions".into(), json!({ "v": 1 })),
            ("terminal.share".into(), json!({ "v": 1, "session": "t_1", "share": "read" })),
            ("terminal.hold".into(), json!({ "v": 1, "session": "t_1" })),
            ("terminal.release".into(), json!({ "v": 1, "session": "t_1" })),
        ]
    );
}

#[test]
fn the_hosts_meta_is_not_passed_on_to_the_core() {
    let mut rig = Rig::new();
    let meta = json!({ "papote/actsForPerson": true });
    rig.call("list_sessions", json!({ "_meta": meta })).unwrap();
    rig.call("close", json!({ "session": "t_1", "_meta": meta })).unwrap();
    assert_eq!(
        rig.asked(),
        [
            ("terminal.list_sessions".into(), json!({ "v": 1 })),
            ("terminal.close".into(), json!({ "v": 1, "session": "t_1" })),
        ]
    );
}

#[test]
fn an_unknown_param_and_the_owner_are_refused_before_the_core_is_asked() {
    let mut rig = Rig::new();
    for (handler, params) in [
        ("create", json!({ "owner": { "kind": "person" } })),
        ("close", json!({ "session": "t_1", "kill": true })),
        ("list_sessions", json!({ "v": 2 })),
        ("hold", json!("t_1")),
    ] {
        let e = rig.call(handler, params).unwrap_err();
        assert_eq!(e["code"], -32602, "{handler}: {e}");
    }
    assert!(rig.asked().is_empty());
    assert_eq!(rig.call("terminal.create", json!({})).unwrap_err()["code"], -32601);
    assert_eq!(rig.call("write", json!({ "session": "t_1", "text": "ls" })).unwrap_err()["code"], -32601, "no typing through a handler");
}

#[test]
fn null_params_are_left_out_and_absent_params_are_fine() {
    let call = CALLS.iter().find(|c| c.handler == "create").unwrap();
    assert_eq!(params_of(call, &json!({ "name": null, "profile": "cmd" })).unwrap(), json!({ "v": 1, "profile": "cmd" }));
    assert_eq!(params_of(call, &Value::Null).unwrap(), json!({ "v": 1 }));
}

#[test]
fn a_refusal_of_the_core_is_the_handlers_error_with_its_words() {
    let mut rig = Rig::new();
    rig.core.0.borrow_mut().refuse = Some("the person has turned off agents opening terminals".into());
    let e = rig.call("create", json!({})).unwrap_err();
    assert_eq!(e["code"], -32000);
    assert!(e["message"].as_str().unwrap().contains("turned off"), "{e}");
    assert!(rig.server.plugin.layout().tabs().is_empty());
}

#[test]
fn create_and_close_keep_the_layout_in_the_data_folder() {
    let mut rig = Rig::new();
    let made = rig.call("create", json!({ "profile": "cmd", "name": "dev server" })).unwrap();
    assert_eq!(made["session"], "t_1");
    rig.call("create", json!({})).unwrap();
    let layout = rig.call("layout", json!({})).unwrap();
    assert_eq!(
        layout,
        json!({ "tabs": [
            { "session": "t_1", "profile": "cmd", "name": "dev server", "cwd": "C:\\work" },
            { "session": "t_2", "profile": "pwsh", "name": null, "cwd": "C:\\work" },
        ] })
    );

    // A new plugin process, as after Reload or a server restart, reads the same layout.
    let again = Layout::open(&rig.data);
    assert_eq!(again.tabs().len(), 2);
    assert_eq!(again.tabs()[0].name.as_deref(), Some("dev server"));

    rig.call("close", json!({ "session": "t_1" })).unwrap();
    assert_eq!(Layout::open(&rig.data).tabs().iter().map(|t| t.session.as_str()).collect::<Vec<_>>(), ["t_2"]);
    let saved = std::fs::read_to_string(rig.data.join(FILE)).unwrap();
    assert!(!saved.contains("link") && saved.contains("\"version\":1"), "only what a Restart needs: {saved}");
}

pub(crate) fn sessions_of(layout: &Layout) -> Vec<&str> {
    layout.tabs().iter().map(|t| t.session.as_str()).collect()
}

#[test]
fn order_puts_the_tabs_in_the_strips_order_and_keeps_it_across_a_restart() {
    let mut rig = Rig::new();
    for _ in 0..3 {
        rig.call("create", json!({})).unwrap();
    }
    let answer = rig.call("order", json!({ "sessions": ["t_3", "t_1", "t_2"] })).unwrap();
    assert_eq!(answer["tabs"].as_array().unwrap().iter().map(|t| t["session"].as_str().unwrap()).collect::<Vec<_>>(), ["t_3", "t_1", "t_2"]);
    assert!(rig.asked().iter().all(|(m, _)| m == "terminal.create"), "order is the plugin's own: the core is not asked");
    // A new plugin process (Reload, a server restart) reads the same order.
    assert_eq!(sessions_of(&Layout::open(&rig.data)), ["t_3", "t_1", "t_2"]);
    // A session created after goes at the end.
    rig.call("create", json!({})).unwrap();
    assert_eq!(sessions_of(rig.server.plugin.layout()), ["t_3", "t_1", "t_2", "t_4"]);
}

#[test]
fn order_ignores_unknown_ids_and_leaves_the_tabs_it_does_not_name_in_place() {
    let mut rig = Rig::new();
    for _ in 0..4 {
        rig.call("create", json!({})).unwrap();
    }
    // `t_9` has no tab (an agent's, or closed meanwhile); `t_2` is not named: it keeps its place.
    rig.call("order", json!({ "sessions": ["t_9", "t_4", "t_3", "t_1"] })).unwrap();
    assert_eq!(sessions_of(rig.server.plugin.layout()), ["t_4", "t_2", "t_3", "t_1"]);
}

#[test]
fn order_refuses_anything_but_a_list_of_ids() {
    let mut rig = Rig::new();
    rig.call("create", json!({})).unwrap();
    for params in [json!({}), json!({ "sessions": "t_1" }), json!({ "sessions": [1] }), json!({ "sessions": [""] }), json!({ "sessions": [], "x": 1 })] {
        assert_eq!(rig.call("order", params.clone()).unwrap_err()["code"], -32602, "{params}");
    }
    let many: Vec<String> = (0..300).map(|i| format!("t_{i}")).collect();
    assert_eq!(rig.call("order", json!({ "sessions": many })).unwrap_err()["code"], -32602);
    assert_eq!(sessions_of(rig.server.plugin.layout()), ["t_1"]);
}

impl Rig {
    /// The core's push `terminal.sessions_changed`, a notification: nothing is answered.
    fn push(&mut self, running: u64, ended: u64) {
        let message = json!({ "jsonrpc": "2.0", "method": "terminal.sessions_changed", "params": { "v": 1, "running": running, "ended": ended } });
        assert!(self.server.handle(&message.to_string()).is_none());
    }
}

#[test]
fn the_status_item_shows_the_cores_count() {
    let mut rig = Rig::new();
    let before = rig.call("status", json!({ "workspace": "dev", "id": "sessions" })).unwrap();
    assert_eq!(before["text"], "Terminals", "unknown until the core's first push");
    assert_eq!(before["link"], "/w/dev/terminal");

    rig.push(0, 0);
    let first = rig.statuses();
    assert_eq!(first.len(), 1, "the first 0/0 is told too");
    assert_eq!(first[0]["text"], "No terminal running");
    rig.push(0, 0);
    assert!(rig.statuses().is_empty(), "told once per change");

    rig.push(1, 0);
    assert_eq!(rig.statuses().last().unwrap()["text"], "1 terminal running");
    rig.push(2, 1);
    assert_eq!(
        rig.statuses(),
        [
            json!({ "text": "2 terminals running", "icon": "terminal", "tooltip": "Sessions running in this workspace, yours and the agents'.", "link": "/w/dev/terminal" })
        ]
    );
    rig.push(2, 3);
    assert!(rig.statuses().is_empty(), "an ended count alone changes nothing shown");
    assert_eq!(rig.call("status", json!({ "workspace": "dev", "id": "sessions" })).unwrap()["text"], "2 terminals running");

    // Create, list and close no longer touch the count; a malformed push is ignored.
    rig.call("create", json!({})).unwrap();
    rig.call("list_sessions", json!({})).unwrap();
    rig.call("close", json!({ "session": "t_1" })).unwrap();
    rig.server.handle(&json!({ "jsonrpc": "2.0", "method": "terminal.sessions_changed", "params": { "v": 1 } }).to_string());
    assert!(rig.statuses().is_empty());
}

#[test]
fn the_views_hear_the_sessions_change() {
    let mut rig = Rig::new();
    rig.push(1, 2);
    let events: Vec<Value> = rig
        .server
        .outbox()
        .take()
        .iter()
        .map(|m| serde_json::from_str::<Value>(m).unwrap())
        .filter(|m| m["method"] == "view.event" && m["params"]["name"] == "sessions")
        .collect();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["params"]["data"], json!({ "running": 1, "ended": 2 }));
}

#[test]
fn rename_relays_the_params_and_the_answer() {
    let mut rig = Rig::new();
    assert_eq!(rig.call("rename", json!({ "session": "t_1", "name": "build" })).unwrap(), json!({ "name": "build" }));
    assert_eq!(rig.call("rename", json!({ "session": "t_1", "name": null })).unwrap(), json!({ "name": null }));
    assert_eq!(
        rig.asked(),
        [("terminal.rename".into(), json!({ "v": 1, "session": "t_1", "name": "build" })), ("terminal.rename".into(), json!({ "v": 1, "session": "t_1" })),],
        "a null name is left out, which the core reads as the automatic name"
    );
    assert_eq!(rig.call("rename", json!({ "session": "t_1", "owner": "x" })).unwrap_err()["code"], -32602);
}

#[test]
fn rename_passes_the_cores_refusal_on_with_its_words() {
    let mut rig = Rig::new();
    let e = rig.call("rename", json!({ "session": "t_1", "name": "x".repeat(61) })).unwrap_err();
    assert_eq!(e["code"], -32000, "the runner gives the plugin the core's words, not its code");
    assert!(e["message"].as_str().unwrap().contains("at most 60"), "{e}");
}

#[test]
fn list_sessions_updates_the_tabs_it_knows_and_adds_none() {
    let mut rig = Rig::new();
    rig.call("create", json!({ "name": "a" })).unwrap();
    {
        let mut s = rig.core.0.borrow_mut();
        s.sessions[0]["name"] = json!("renamed");
        s.sessions.push(json!({ "session": "t_9", "name": null, "profile": "cmd", "cwd": "C:\\", "state": "running" }));
    }
    rig.call("list_sessions", json!({})).unwrap();
    let tabs = rig.server.plugin.layout().tabs().to_vec();
    assert_eq!(tabs.len(), 1, "an agent's session gets no tab here");
    assert_eq!(tabs[0].name.as_deref(), Some("renamed"));
    assert_eq!(Layout::open(&rig.data).tabs()[0].name.as_deref(), Some("renamed"));
}

#[test]
fn new_terminal_routes_to_the_tab_which_creates_the_session() {
    let mut rig = Rig::new();
    let route = rig.call("newTerminal", json!({ "workspace": "dev" })).unwrap()["route"].as_str().unwrap().to_owned();
    let token = route.strip_prefix("/w/dev/terminal?new=").expect("the tab's route with a token");
    assert!(token.len() >= 16 && token.bytes().all(|b| b.is_ascii_hexdigit()), "{token}");
    assert!(rig.asked().is_empty(), "a command names no view: the core would refuse it");
    assert_eq!(rig.call("newTerminal", json!({ "workspace": "../x" })).unwrap_err()["code"], -32602);
    // The tab starts a session only for a token the command gave, once.
    assert_eq!(rig.call("take_new", json!({ "token": token })).unwrap(), json!({ "start": true }));
    assert_eq!(rig.call("take_new", json!({ "token": token })).unwrap(), json!({ "start": false }));
    assert_eq!(rig.call("take_new", json!({ "token": "1" })).unwrap(), json!({ "start": false }), "a link's new=1 starts nothing");
    assert_eq!(rig.call("take_new", json!({ "token": token, "x": 1 })).unwrap_err()["code"], -32602);
}

#[test]
fn a_broken_or_hostile_layout_file_starts_empty_or_skips_entries() {
    let data = data_folder();
    std::fs::write(data.join(FILE), "{ not json").unwrap();
    assert!(Layout::open(&data).tabs().is_empty());
    std::fs::write(data.join(FILE), json!({ "version": 2, "tabs": [] }).to_string()).unwrap();
    assert!(Layout::open(&data).tabs().is_empty());

    let good = json!({ "session": "t_1", "profile": "cmd", "cwd": "C:\\" });
    let tabs = json!([good, good, { "session": "t_2" }, { "session": "", "profile": "cmd", "cwd": "C:\\" },
        { "session": "x".repeat(5000), "profile": "cmd", "cwd": "C:\\" }, 42,
        { "session": "t_3", "profile": "cmd", "cwd": "C:\\", "name": "n".repeat(200) }]);
    std::fs::write(data.join(FILE), json!({ "version": 1, "tabs": tabs }).to_string()).unwrap();
    let layout = Layout::open(&data);
    assert_eq!(layout.tabs().iter().map(|t| t.session.as_str()).collect::<Vec<_>>(), ["t_1", "t_3"]);
    assert_eq!(layout.tabs()[1].name.as_ref().unwrap().chars().count(), 60);

    let many: Vec<Value> = (0..100).map(|i| json!({ "session": format!("t_{i}"), "profile": "cmd", "cwd": "C:\\" })).collect();
    std::fs::write(data.join(FILE), json!({ "version": 1, "tabs": many }).to_string()).unwrap();
    let layout = Layout::open(&data);
    assert_eq!(layout.tabs().len(), MAX_TABS);
    assert_eq!(layout.tabs()[0].session, "t_36", "the newest are kept");
}

#[test]
fn the_layout_keeps_at_most_max_tabs() {
    let data = data_folder();
    let mut layout = Layout::open(&data);
    for i in 0..(MAX_TABS + 3) {
        layout.add(tab(&format!("t_{i}")));
    }
    assert_eq!(layout.tabs().len(), MAX_TABS);
    // Each was just created, so runs: none is dropped for a newer one.
    assert_eq!(layout.tabs()[0].session, "t_0");
    // Read again (no session listed yet), the oldest makes room.
    let mut layout = Layout::open(&data);
    assert!(layout.add(tab("t_new")));
    assert_eq!(layout.tabs()[0].session, "t_1");
}

fn tab(session: &str) -> Tab {
    Tab { session: session.into(), profile: "cmd".into(), name: None, cwd: "C:\\".into(), conversation: None }
}

#[test]
fn a_full_layout_drops_the_oldest_ended_tab_never_a_running_one() {
    let data = data_folder();
    let mut layout = Layout::open(&data);
    for i in 0..MAX_TABS {
        layout.add(tab(&format!("t_{i}")));
    }
    // The core lists every session but t_5 (it ended with a server restart): t_5 makes room.
    let rows: Vec<Value> =
        (0..MAX_TABS).filter(|i| *i != 5).map(|i| json!({ "session": format!("t_{i}"), "profile": "cmd", "cwd": "C:\\", "state": "running" })).collect();
    layout.sync(&rows);
    assert!(layout.add(tab("t_new")));
    let kept: Vec<&str> = layout.tabs().iter().map(|t| t.session.as_str()).collect();
    assert_eq!(kept.len(), MAX_TABS);
    assert_eq!(kept[0], "t_0", "the oldest runs: it stays");
    assert!(!kept.contains(&"t_5") && kept.contains(&"t_new"));
    // Every tab's session runs: the new one is not kept rather than a running one dropped.
    assert!(!layout.add(tab("t_more")));
    assert!(layout.find("t_more").is_none() && layout.find("t_0").is_some());
    layout.replace("t_absent", tab("t_more2"));
    assert!(layout.find("t_more2").is_none() && layout.tabs().len() == MAX_TABS);
}

#[test]
fn a_status_route_never_carries_an_odd_workspace() {
    assert_eq!(status::route("my-ws_2").as_deref(), Some("/w/my-ws_2/terminal"));
    for bad in ["", "a/b", "a?b", "../x", "a b"] {
        assert_eq!(status::route(bad), None, "{bad}");
    }
    assert!(status::value(Some(3), Some("a/b")).get("link").is_none());
}

/// The settings as Papote sends them after `initialize`.
fn settings_changed(settings: Value) -> String {
    json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": [], "settings": settings } }).to_string()
}

/// The `look` view events sent since the last look.
fn look_events(rig: &mut Rig) -> Vec<Value> {
    rig.server
        .outbox()
        .take()
        .iter()
        .map(|m| serde_json::from_str::<Value>(m).unwrap())
        .filter(|m| m["method"] == "view.event" && m["params"]["name"] == "look")
        .map(|m| m["params"]["data"].clone())
        .collect()
}

#[test]
fn the_look_is_the_widgets_props_from_the_settings() {
    let mut rig = Rig::new();
    assert_eq!(rig.call("look", json!({})).unwrap(), json!({}));
    let settings = json!({
        "fontSize": 15, "fontFamily": "", "cursorStyle": "bar", "cursorBlink": false, "scrollbackLines": 2000,
        "bell": "off", "copyOnSelect": true, "warnMultilinePaste": false, "screenReader": true, "maxSessions": 16,
        "closeOnExit": "clean",
    });
    assert!(rig.server.handle(&settings_changed(settings.clone())).is_none());
    let look = json!({
        "fontSize": 15, "cursorStyle": "bar", "cursorBlink": false, "scrollback": 2000,
        "bell": "off", "copyOnSelect": true, "warnMultilinePaste": false, "closeOnExit": "clean",
    });
    assert_eq!(look_events(&mut rig), vec![look.clone()]);
    assert_eq!(rig.call("look", json!({})).unwrap(), look);

    // The same settings again tell nobody; a value of the wrong type is left out.
    assert!(rig.server.handle(&settings_changed(settings)).is_none());
    assert!(look_events(&mut rig).is_empty());
    rig.server.handle(&settings_changed(json!({ "fontSize": "big", "fontFamily": "Cascadia Code" })));
    assert_eq!(look_events(&mut rig), vec![json!({ "fontFamily": "Cascadia Code" })]);
    assert!(rig.call("look", json!({ "x": 1 })).is_err());
}

#[test]
fn a_tab_menu_item_is_relayed_to_the_view() {
    let mut rig = Rig::new();
    let params = json!({ "workspace": "dev", "place": "terminal.tab", "context": { "session": "t_2" }, "item": "rename" });
    assert_eq!(rig.call("menu.run", params).unwrap(), json!({}));
    let events: Vec<Value> =
        rig.server.outbox().take().iter().map(|m| serde_json::from_str::<Value>(m).unwrap()).filter(|m| m["method"] == "view.event").collect();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["params"]["name"], "action");
    assert_eq!(events[0]["params"]["data"], json!({ "action": "rename", "session": "t_2" }));
    // The core is not asked: the view renames.
    assert!(rig.asked().is_empty());
    let refused = rig.call("menu.run", json!({ "context": { "session": "t_2" }, "item": "share" })).unwrap_err();
    assert_eq!(refused["code"], -32602);
}
