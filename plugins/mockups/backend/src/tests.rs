//! The store, the checks, the tools and the handlers, run natively on a temporary workspace.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::{Value, json};

use crate::check::{UI_TAGS, check};
use crate::names::{Kind, check_dir, check_name};
use crate::plugin::Mockups;
use crate::store::{Store, StoreError, starter};
use crate::tools;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A workspace with its `.papote/mockups` (the runner creates it at start), removed when dropped.
struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("papote-mockups-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".papote/mockups")).unwrap();
        Self(dir)
    }

    fn store(&self) -> Store {
        Store::new(&self.0)
    }

    fn file(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const UI: &str =
    r#"{ "width": 400, "root": { "tag": "stack", "children": [ { "tag": "ui-button", "props": { "tone": "primary" }, "children": ["Save"] } ] } }"#;

#[test]
fn names_are_held_to_what_every_file_system_takes() {
    assert_eq!(check_name("  Sign in ", "x").unwrap(), "Sign in");
    for bad in ["", "a/b", "a:b", ".hidden", "~folder", "dots.", "a\u{7}"] {
        assert!(check_name(bad, "the name").is_err(), "{bad:?}");
    }
    assert_eq!(check_dir("/auth\\forms/").unwrap(), "auth/forms");
    assert_eq!(check_dir("").unwrap(), "");
    assert!(check_dir("a/../b").is_err());
    assert_eq!(Kind::of_file("Sign in.ui.json"), Some((Kind::Ui, "Sign in")));
    assert_eq!(Kind::of_file("x.salt"), Some((Kind::Wireframe, "x")));
    assert_eq!(Kind::of_file(".html"), None);
    assert_eq!(Kind::of_file("notes.md"), None);
}

#[test]
fn a_mockup_is_written_found_listed_moved_and_deleted() {
    let ws = Workspace::new();
    let store = ws.store();
    let written = store.write("Sign in", "auth", Kind::Html, "<p>hi</p>", false).unwrap();
    assert!(written.created);
    assert_eq!(written.mockup.path(), ".papote/mockups/auth/Sign in.html");
    assert!(ws.file(".papote/mockups/auth/Sign in.html").is_file());

    // Found by id in any case, by path, by link.
    for reference in ["auth/Sign in", "AUTH/sign IN", ".papote/mockups/auth/Sign in.html", "auth/Sign in.html", "mockup:auth/Sign in"] {
        assert_eq!(store.find(reference).unwrap().id(), "auth/Sign in", "{reference}");
    }
    assert!(matches!(store.find("auth/Nope"), Err(StoreError::NotFound(_))));
    assert_eq!(store.read(&store.find("auth/Sign in").unwrap()).unwrap(), "<p>hi</p>");

    // A name is taken whatever its kind and case, unless replaced.
    assert!(matches!(store.write("sign in", "auth", Kind::Ui, UI, false), Err(StoreError::Taken(_))));
    let replaced = store.write("sign in", "auth", Kind::Html, "<p>new</p>", true).unwrap();
    assert!(!replaced.created);
    assert_eq!(replaced.mockup.name, "Sign in", "the name keeps its case");
    let other_kind = store.write("Sign in", "auth", Kind::Ui, UI, true).unwrap();
    assert_eq!(other_kind.mockup.kind, Kind::Ui);
    assert!(!ws.file(".papote/mockups/auth/Sign in.html").exists(), "the old kind's file goes");

    store.write("Home", "", Kind::Wireframe, "{\n  [OK]\n}", false).unwrap();
    let ids: Vec<String> = store.list().unwrap().iter().map(|m| m.id()).collect();
    assert_eq!(ids, ["auth/Sign in", "Home"]);

    let moved = store.rename("auth/Sign in", Some("Log in"), Some("account")).unwrap();
    assert_eq!(moved.path(), ".papote/mockups/account/Log in.ui.json");
    assert!(!ws.file(".papote/mockups/auth").exists(), "an emptied folder goes");
    store.rename("Home", None, Some("account")).unwrap();
    assert!(matches!(store.rename("account/Home", Some("Log in"), None), Err(StoreError::Taken(_))));

    store.delete("account/Log in").unwrap();
    store.delete("account/Home").unwrap();
    assert!(store.list().unwrap().is_empty());
    assert!(ws.file(".papote/mockups").is_dir(), "the mockups' folder stays");
}

#[test]
fn ui_mockups_are_checked_as_the_frame_reads_them() {
    assert!(check(Kind::Ui, UI).unwrap().is_empty());
    let refused = [
        ("not json", "JSON"),
        (r#"{ "root": { "tag": "ui-dialog" } }"#, "is not a component"),
        (r#"{ "tag": "ui-tab", "props": { "label": "A" } }"#, "stands only in ui-tabs"),
        (r#"{ "tag": "ui-tabs", "children": [{ "tag": "ui-text" }] }"#, "holds only ui-tab"),
        (r#"{ "tag": "ui-button", "children": [{ "tag": "ui-checkbox", "children": ["x"] }] }"#, "holds no children"),
        (r#"{ "width": "wide", "root": { "tag": "ui-stack" } }"#, "width"),
    ];
    for (source, needle) in refused {
        let why = check(Kind::Ui, source).unwrap_err();
        assert!(why.contains(needle), "{source}: {why}");
    }
    assert_eq!(UI_TAGS.len(), 34);
    assert!(check(Kind::Html, " ").is_err());
    let notes = check(Kind::Html, "<script>x()</script><img src=a.png>").unwrap();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(check(Kind::Wireframe, "<div>").unwrap()[0].contains("HTML"));
}

#[test]
fn starters_pass_their_own_checks() {
    for kind in Kind::ALL {
        let text = starter(kind, "A {name} <with> \"marks\"");
        check(kind, &text).unwrap_or_else(|e| panic!("{kind}: {e}"));
    }
}

fn tool(plugin: &mut Mockups, name: &str, arguments: Value) -> Result<papote_plugin_sdk::ToolResult, String> {
    let mut out = Outbox::default();
    plugin.call_tool(ToolCall { name, arguments: &arguments, meta: &Value::Null }, &mut out)
}

#[test]
fn the_tools_write_show_and_refuse_with_reasons() {
    let ws = Workspace::new();
    let mut plugin = Mockups { store: ws.store() };
    let names: Vec<String> = tools::tools().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect();
    assert_eq!(names, ["list", "read", "write", "show", "move", "delete"]);

    let written = tool(&mut plugin, "write", json!({ "name": "Settings", "dir": "app", "kind": "ui", "source": UI })).unwrap();
    let value: Value = serde_json::from_str(&written.text).unwrap();
    assert_eq!(value["id"], "app/Settings");
    assert_eq!(value["fence"], "mockup-ui");
    let card = written.card.expect("a card shows the mockup");
    assert_eq!(card.kind, "mockup");
    assert_eq!(card.data["source"], UI);

    let again = tool(&mut plugin, "write", json!({ "name": "Settings", "dir": "app", "kind": "ui", "source": UI }));
    assert!(again.unwrap_err().contains("replace: true"));
    let bad = tool(&mut plugin, "write", json!({ "name": "X", "kind": "ui", "source": "{" }));
    assert!(bad.unwrap_err().contains("not written"));
    let kind = tool(&mut plugin, "write", json!({ "name": "X", "kind": "svg", "source": "x" }));
    assert!(kind.unwrap_err().contains("ui, wireframe or html"));

    let read: Value = serde_json::from_str(&tool(&mut plugin, "read", json!({ "id": "app/settings" })).unwrap().text).unwrap();
    assert_eq!(read["source"], UI);
    assert!(tool(&mut plugin, "show", json!({ "id": "app/Settings" })).unwrap().card.is_some());
    let listed: Value = serde_json::from_str(&tool(&mut plugin, "list", json!({})).unwrap().text).unwrap();
    assert_eq!(listed["mockups"][0]["path"], ".papote/mockups/app/Settings.ui.json");
    tool(&mut plugin, "delete", json!({ "id": "app/Settings" })).unwrap();
}

#[test]
fn handlers_serve_the_tab_links_and_ctrl_k() {
    let ws = Workspace::new();
    let mut plugin = Mockups { store: ws.store() };
    let mut out = Outbox::default();
    let made = plugin.handle("create", &json!({ "name": "Sign in", "dir": "auth", "kind": "wireframe" }), &mut out).unwrap();
    assert_eq!(made["id"], "auth/Sign in");
    let got = plugin.handle("get", &json!({ "id": "auth/Sign in" }), &mut out).unwrap();
    assert!(got["source"].as_str().unwrap().starts_with('{'));

    let links = plugin.handle("resolveLink", &json!({ "workspace": "dev", "links": ["mockup:auth/Sign%20in", "mockup:nope", "wiki:x"] }), &mut out).unwrap();
    assert_eq!(links["results"][0]["route"], "/w/dev/mockups/auth/Sign%20in");
    assert_eq!(links["results"][1]["error"], "not-found");
    assert_eq!(links["results"][2]["error"], "invalid");

    let found = plugin.handle("search.palette", &json!({ "query": "sign", "seq": 3 }), &mut out).unwrap();
    assert_eq!(found["seq"], 3);
    assert_eq!(found["results"][0]["target"], "mockup:auth/Sign%20in");

    let route = plugin.handle("newMockup", &json!({ "workspace": "dev" }), &mut out).unwrap();
    assert_eq!(route["route"], "/w/dev/mockups?new=1");
    assert!(plugin.handle("nope", &json!({}), &mut out).is_err());
}

#[test]
fn ctrl_k_keeps_the_best_within_the_limit_counts_the_rest_and_says_folder_and_kind() {
    let ws = Workspace::new();
    let store = ws.store();
    // "sign" is in all four ids; two names start with it.
    for (name, dir, kind) in
        [("Old sign in", "auth", Kind::Wireframe), ("Design notes", "", Kind::Ui), ("Sign in", "auth/forms", Kind::Ui), ("Sign out", "", Kind::Html)]
    {
        store.write(name, dir, kind, &starter(kind, name), false).unwrap();
    }
    let mut plugin = Mockups { store };
    let mut out = Outbox::default();
    let mut ask = |query: &str, limit: Value| plugin.handle("search.palette", &json!({ "query": query, "seq": 1, "limit": limit }), &mut out).unwrap();
    let rows = |answer: &Value| answer["results"].as_array().unwrap().clone();

    let two = ask("SIGN", json!(2));
    let mut best: Vec<(String, f64)> = rows(&two).iter().map(|r| (r["title"].as_str().unwrap().to_owned(), r["score"].as_f64().unwrap())).collect();
    best.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(best, [("Sign in".to_owned(), 0.9), ("Sign out".to_owned(), 0.9)]);
    assert_eq!(two["more"], 2);

    let all = ask("sign", json!(100));
    assert_eq!((rows(&all).len(), all["more"].clone()), (4, json!(0)));
    let detail = |title: &str| rows(&all).iter().find(|r| r["title"] == title).map(|r| r["detail"].clone()).unwrap();
    assert_eq!(detail("Sign in"), "auth/forms · Papote UI");
    assert_eq!(detail("Old sign in"), "auth · Wireframe");
    assert_eq!(detail("Sign out"), "HTML");

    let under = ask("sign", json!(0));
    assert_eq!((rows(&under).len(), under["more"].clone()), (1, json!(3)), "under 1 is 1");
    let over = ask("sign", json!(1000));
    assert_eq!((rows(&over).len(), over["more"].clone()), (4, json!(0)), "over 100 is 100");
    let narrowed = ask("sign auth", json!(8));
    assert_eq!((rows(&narrowed).len(), narrowed["more"].clone()), (2, json!(0)));
}

#[test]
fn a_workspace_without_a_folder_has_no_mockups() {
    let dir = std::env::temp_dir().join(format!("papote-mockups-none-{}", std::process::id()));
    let mut plugin = Mockups::new(dir.to_str().unwrap());
    let mut out = Outbox::default();
    assert_eq!(plugin.handle("list", &json!({}), &mut out).unwrap()["state"], "no-folder");
    assert!(tool(&mut plugin, "list", json!({})).unwrap_err().contains("no folder"));
}

#[test]
fn the_folder_is_the_granted_mockups_folder_or_an_older_grants_papote() {
    let dir = std::env::temp_dir().join(format!("papote-mockups-grant-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".papote/mockups")).unwrap();
    assert!(Store::new(&dir).has_folder(), "the grant ${{workspace}}/.papote/mockups");
    std::fs::remove_dir(dir.join(".papote/mockups")).unwrap();
    assert!(Store::new(&dir).has_folder(), "a recorded grant of all of ${{workspace}}/.papote");
    std::fs::remove_dir(dir.join(".papote")).unwrap();
    assert!(!Store::new(&dir).has_folder());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_mockup_listed_down_to_the_deepest_folder_can_be_opened() {
    let ws = Workspace::new();
    let store = ws.store();
    let deepest = (1..=crate::names::MAX_DEPTH).map(|n| format!("d{n}")).collect::<Vec<_>>().join("/");
    store.write("Deep", &deepest, Kind::Ui, UI, false).unwrap();
    // One folder deeper than an id may name, made outside Papote.
    let too_deep = ws.file(&format!(".papote/mockups/{deepest}/d9"));
    std::fs::create_dir_all(&too_deep).unwrap();
    std::fs::write(too_deep.join("Lost.ui.json"), UI).unwrap();
    let listed = store.list().unwrap();
    assert_eq!(listed.iter().map(|m| m.id()).collect::<Vec<_>>(), [format!("{deepest}/Deep")]);
    for mockup in listed {
        assert_eq!(store.find(&mockup.id()).unwrap(), mockup);
    }
}

#[test]
fn a_name_ending_like_a_mockup_file_is_refused_and_an_older_one_is_found_by_its_id() {
    let ws = Workspace::new();
    let store = ws.store();
    for name in ["Home.html", "Home.HTML", "Plan.salt", "Tree.ui.json"] {
        let why = store.write(name, "", Kind::Ui, UI, false).err().unwrap().to_string();
        assert!(why.contains("extension"), "{name}: {why}");
    }
    assert!(store.write("Home", "", Kind::Ui, UI, false).is_ok());
    assert!(store.rename("Home", Some("Home.salt"), None).is_err());
    // Written before such names were refused: the ui mockup `Home.html`, beside the html one `Page`.
    std::fs::write(ws.file(".papote/mockups/Home.html.ui.json"), UI).unwrap();
    std::fs::write(ws.file(".papote/mockups/Page.html"), "<p>x</p>").unwrap();
    let found = store.find("Home.html").unwrap();
    assert_eq!((found.name.as_str(), found.kind), ("Home.html", Kind::Ui));
    assert_eq!(store.find("Page.html").unwrap().kind, Kind::Html);
    assert_eq!(store.find(".papote/mockups/Home.html.ui.json").unwrap().name, "Home.html");
}

#[test]
fn links_to_a_mockup_are_encoded_wherever_they_are_given() {
    let ws = Workspace::new();
    let mut plugin = Mockups { store: ws.store() };
    let mut out = Outbox::default();
    plugin.handle("create", &json!({ "name": "Plugin details (B)", "dir": "my settings", "kind": "ui" }), &mut out).unwrap();
    let read: Value = serde_json::from_str(&tool(&mut plugin, "read", json!({ "id": "my settings/Plugin details (B)" })).unwrap().text).unwrap();
    assert_eq!(read["link"], "mockup:my%20settings/Plugin%20details%20%28B%29");
    let found = plugin.handle("search.palette", &json!({ "query": "details", "seq": 1 }), &mut out).unwrap();
    assert_eq!(found["results"][0]["target"], read["link"]);
    let link = read["link"].as_str().unwrap();
    let resolved = plugin.handle("resolveLink", &json!({ "workspace": "dev", "links": [link] }), &mut out).unwrap();
    assert_eq!(resolved["results"][0]["title"], "Plugin details (B)");
}

#[test]
fn a_refused_kind_says_its_reason_as_every_refusal_does() {
    let ws = Workspace::new();
    let mut plugin = Mockups { store: ws.store() };
    let refused = plugin.handle("create", &json!({ "name": "X", "kind": "svg" }), &mut Outbox::default()).unwrap_err();
    assert_eq!(refused.data, Some(json!({ "reason": "invalid" })));
}

/// The `ui` shapes the frame's `parseUi` and this check must read alike (test/ui-cases.json, read by
/// test/uiCases.test.ts too): `check` is the column `check`.
#[test]
fn the_check_reads_the_shared_ui_cases_as_the_table_says() {
    let cases: Value = serde_json::from_str(include_str!("../../test/ui-cases.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let source = case["source"].as_str().unwrap();
        let passed = check(Kind::Ui, source).is_ok();
        assert_eq!(passed, case["check"].as_bool().unwrap(), "{}: {source}", case["name"]);
    }
}
