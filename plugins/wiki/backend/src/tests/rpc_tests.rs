//! The protocol: the tab's handlers, `resolveLink`,
//! the Ctrl K provider, the settings, the notifications after a write, and a workspace without a
//! folder.

use serde_json::{Value, json};

use super::{FakeClock, TempDir};
use crate::plugin::{NO_FOLDER, Wiki};
use papote_plugin_sdk::Server;

struct Harness {
    server: Server<Wiki>,
    dir: TempDir,
}

impl Harness {
    fn new() -> Self {
        let dir = TempDir::new();
        std::fs::create_dir_all(dir.path().join(".papote")).unwrap();
        Self::in_dir(dir)
    }

    fn in_dir(dir: TempDir) -> Self {
        let wiki = Wiki::new(dir.path(), Box::new(FakeClock::default()), Box::new(papote_plugin_sdk::ids::new_uuid));
        let mut server = Server::new(wiki);
        server.handle(&json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": {}, "settings": {} } }).to_string());
        Self { server, dir }
    }
    /// The whole answer to a request.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
        serde_json::from_str(&self.server.handle(&message).expect("an answer")).unwrap()
    }

    /// The answer's `result`, or `Err((message, reason))`.
    fn ask(&mut self, method: &str, params: Value) -> Result<Value, (String, String)> {
        let answer = self.request(method, params);
        match answer.get("error") {
            Some(error) => Err((
                error["message"].as_str().unwrap_or_default().to_owned(),
                error["data"]["reason"].as_str().unwrap_or_default().to_owned(),
            )),
            None => Ok(answer["result"].clone()),
        }
    }

    fn create(&mut self, body: Value) -> String {
        self.ask("create", body).expect("created")["id"].as_str().expect("an id").to_owned()
    }

    fn sent(&mut self) -> Vec<Value> {
        self.server
            .outbox()
            .take()
            .into_iter()
            .map(|note| serde_json::from_str(&note).unwrap())
            .collect()
    }
}

#[test]
fn a_workspace_without_an_index_lists_none_and_where_it_will_be() {
    let mut harness = Harness::new();

    let listing = harness.ask("list", json!({})).unwrap();

    assert_eq!(
        listing,
        json!({ "state": "ok", "folder": ".papote/wiki", "file": ".papote/wiki.json", "docs": [], "orphans": [], "problems": [], "rewriteLinks": true })
    );
}

#[test]
fn a_listing_says_whether_a_rename_rewrites_links() {
    let mut harness = Harness::new();
    harness.server.handle(
        &json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": {}, "settings": { "rewriteLinks": false } } }).to_string(),
    );

    assert_eq!(harness.ask("list", json!({})).unwrap()["rewriteLinks"], false);
}

#[test]
fn a_listing_reports_the_entries_it_skips() {
    let mut harness = Harness::new();
    let index = harness.dir.path().join(".papote/wiki.json");
    std::fs::write(&index, r#"{"docs":[{"id":"a","name":"Good"},{"id":"b","name":"Bad","page":"../x.md"}]}"#).unwrap();

    let listing = harness.ask("list", json!({})).unwrap();

    assert_eq!(listing["docs"].as_array().unwrap().len(), 1);
    assert!(listing["problems"][0].as_str().unwrap().contains("\"Bad\""), "{listing}");
}

#[test]
fn a_doc_is_created_read_edited_and_deleted() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Git tab", "description": "Shows the branch." }));

    let edited = harness
        .ask(
            "update",
            json!({ "id": id, "name": "Git page", "dir": "tabs/", "sources": [{ "kind": "file", "path": "src/git.rs" }], "documentation": "# Git" }),
        )
        .unwrap();
    let listing = harness.ask("list", json!({})).unwrap();
    let doc = harness.ask("get", json!({ "id": id })).unwrap();

    assert_eq!(edited, doc);
    assert_eq!(
        listing["docs"],
        json!([{ "id": id, "name": "Git page", "description": "Shows the branch.", "dir": "tabs", "sources": [{ "kind": "file", "path": "src/git.rs" }], "page": ".papote/wiki/tabs/git-page.md", "written": true }])
    );
    assert_eq!(doc["documentation"], "# Git");
    assert_eq!(harness.ask("delete", json!({ "id": id })).unwrap(), json!({ "deleted": id }));
    assert_eq!(harness.ask("list", json!({})).unwrap()["docs"], json!([]));
}

#[test]
fn a_write_tells_the_views_and_the_links() {
    let mut harness = Harness::new();
    harness.ask("list", json!({})).unwrap();
    assert_eq!(harness.sent(), [] as [Value; 0], "a read tells no one");

    harness.create(json!({ "name": "Git tab" }));

    assert_eq!(
        harness.sent(),
        [
            json!({ "jsonrpc": "2.0", "method": "view.event", "params": { "name": "changed", "data": {} } }),
            json!({ "jsonrpc": "2.0", "method": "linksChanged", "params": { "schemes": ["wiki"] } }),
        ]
    );
}

#[test]
fn a_search_lists_the_pages_that_hold_the_text_and_refuses_a_blank_one() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Git tab", "documentation": "Shows the current Branch." }));
    harness.create(json!({ "name": "Overview" }));

    let found = harness.ask("search", json!({ "q": "branch " })).unwrap();
    let none = harness.ask("search", json!({ "q": "zzz" })).unwrap();
    let blank = harness.ask("search", json!({ "q": " " }));

    assert_eq!(found["total"], 1);
    assert_eq!(found["hits"][0]["id"], json!(id));
    assert_eq!(found["hits"][0]["field"], "text");
    assert_eq!(found["hits"][0]["excerpt"], "Shows the current Branch.");
    assert_eq!(none, json!({ "query": "zzz", "total": 0, "hits": [] }));
    assert_eq!(blank, Err(("the search needs a non-empty q".to_owned(), "invalid".to_owned())));
}

#[test]
fn an_unknown_doc_or_method_is_refused_with_its_reason() {
    let mut harness = Harness::new();

    assert_eq!(
        harness.ask("get", json!({ "id": "nope" })),
        Err(("no doc has id nope".to_owned(), "not-found".to_owned()))
    );
    assert_eq!(harness.ask("nothing", json!({})).expect_err("no method").0, "no method nothing");
}

#[test]
fn details_breaking_a_rule_are_invalid() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Git tab" }));

    assert_eq!(
        harness.ask("create", json!({ "name": "  " })),
        Err(("doc name must not be empty".to_owned(), "invalid".to_owned()))
    );
    for (method, body) in [
        ("create", json!({ "name": "n".repeat(201) })),
        ("update", json!({ "id": id, "dir": "a/../b" })),
        ("update", json!({ "id": id, "sources": [{ "kind": "file", "path": "/etc/passwd" }] })),
        ("update", json!({ "id": id, "documentaton": "typo" })),
        ("create", json!({})),
        ("create", json!({ "name": "GIT TAB" })),
    ] {
        assert_eq!(harness.ask(method, body.clone()).expect_err("refused").1, "invalid", "{body}");
    }
}

#[test]
fn the_settings_rename_and_move_a_page_and_carry_the_links() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Git tab", "documentation": "# Git tab\n\nText." }));
    let other = harness.create(json!({ "name": "Overview", "documentation": "See [[Git tab]] and [[Git tab#Text]]." }));

    let edited = harness
        .ask(
            "update",
            json!({ "id": id, "name": "Branch tab", "description": "The branch.", "dir": "tabs/git" }),
        )
        .unwrap();
    let linking = harness.ask("get", json!({ "id": other })).unwrap();

    assert_eq!(edited["page"], ".papote/wiki/tabs/git/branch-tab.md");
    assert_eq!(edited["documentation"], "# Git tab\n\nText.");
    assert!(!harness.dir.path().join(".papote/wiki/git-tab.md").exists());
    assert_eq!(linking["documentation"], "See [[Branch tab]] and [[Branch tab#Text]].");
}

#[test]
fn an_unlisted_page_is_listed_apart_adopted_or_deleted() {
    let mut harness = Harness::new();
    let pages = harness.dir.path().join(".papote").join("wiki");
    std::fs::create_dir_all(pages.join("system")).unwrap();
    std::fs::write(pages.join("system").join("models.md"), "# Local models\n").unwrap();
    std::fs::write(pages.join("stale.md"), "old").unwrap();

    let listing = harness.ask("list", json!({})).unwrap();
    let adopted = harness.ask("adopt", json!({ "page": "wiki/system/models.md" })).unwrap();
    let deleted = harness.ask("deleteOrphan", json!({ "page": "wiki/stale.md" })).unwrap();
    let again = harness.ask("deleteOrphan", json!({ "page": "wiki/stale.md" }));

    assert_eq!(
        listing["orphans"][0],
        json!({ "page": ".papote/wiki/stale.md", "path": "wiki/stale.md", "title": "stale" })
    );
    assert_eq!((adopted["name"].clone(), adopted["dir"].clone()), (json!("Local models"), json!("system")));
    assert_eq!(deleted, json!({ "deleted": "wiki/stale.md" }));
    assert_eq!(again.expect_err("gone").1, "invalid");
}

#[test]
fn wiki_links_resolve_by_id_or_name_with_a_heading() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Runner" }));

    let answer = harness
        .ask(
            "resolveLink",
            json!({ "workspace": "dev", "links": ["wiki:runner#restarts", format!("wiki:{id}"), "wiki:Backlinks", "file:x", "wiki:"] }),
        )
        .unwrap();

    assert_eq!(
        answer["results"],
        json!([
            { "route": format!("/w/dev/wiki/{id}/restarts"), "target": { "heading": "restarts" }, "title": "Runner › restarts", "icon": "file-text" },
            { "route": format!("/w/dev/wiki/{id}"), "title": "Runner", "icon": "file-text" },
            { "error": "not-found", "message": "No page called Backlinks." },
            { "error": "invalid", "message": "Not a wiki: link." },
            { "error": "invalid", "message": "A wiki: link names a page." },
        ])
    );
}

/// The tab looks for the anchor the shell gives the heading, not for its words.
#[test]
fn a_link_to_a_multi_word_heading_names_its_anchor() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Runner" }));

    let answer = harness
        .ask(
            "resolveLink",
            json!({ "workspace": "dev", "links": ["wiki:Runner#The Restart Button!", "wiki:Runner#Über  Ça_va-bien"] }),
        )
        .unwrap();

    assert_eq!(answer["results"][0]["route"], format!("/w/dev/wiki/{id}/the-restart-button"));
    assert_eq!(answer["results"][0]["target"], json!({ "heading": "the-restart-button" }));
    assert_eq!(answer["results"][0]["title"], "Runner › The Restart Button!");
    assert_eq!(answer["results"][1]["target"], json!({ "heading": "über--ça_va-bien" }));
}

#[test]
fn a_heading_anchor_is_cut_at_200_units() {
    assert_eq!(crate::links::heading_slug(&"a".repeat(300)).len(), 200);
}

#[test]
fn ctrl_k_does_not_wait_for_the_write_lock() {
    let mut harness = Harness::new();
    harness.create(json!({ "name": "Runner" }));
    std::fs::write(harness.dir.path().join(".papote/wiki.lock"), "held").unwrap();

    let answer = harness.ask("search.palette", json!({ "workspace": "dev", "query": "run", "seq": 1 })).unwrap();

    assert_eq!(answer["results"][0]["title"], "Runner");
}

#[test]
fn ctrl_k_answers_nothing_while_an_entry_waits_for_its_id() {
    let mut harness = Harness::new();
    std::fs::write(harness.dir.path().join(".papote/wiki.json"), r#"{"docs":[{"name":"Runner","description":""}]}"#).unwrap();

    let answer = harness.ask("search.palette", json!({ "workspace": "dev", "query": "run", "seq": 1 })).unwrap();

    assert_eq!(answer["results"], json!([]));
}

#[test]
fn ctrl_k_finds_pages_by_name_first() {
    let mut harness = Harness::new();
    let runner = harness.create(json!({ "name": "Runner", "dir": "tools" }));
    harness.create(json!({ "name": "Overview", "description": "How to run it." }));

    let answer = harness
        .ask(
            "search.palette",
            json!({ "workspace": "dev", "query": "run", "seq": 7, "limit": 8, "context": {} }),
        )
        .unwrap();
    let empty = harness
        .ask("search.palette", json!({ "workspace": "dev", "query": " ", "seq": 8, "limit": 8 }))
        .unwrap();

    assert_eq!(answer["seq"], 7);
    assert_eq!(
        answer["results"][0],
        json!({ "id": runner, "group": "Wiki", "title": "Runner", "detail": "tools", "icon": "file-text", "target": format!("wiki:{runner}"), "score": 0.9 })
    );
    assert_eq!(answer["results"][1]["title"], "Overview");
    assert_eq!(empty, json!({ "seq": 8, "results": [] }));
}

#[test]
fn the_new_page_command_opens_the_form() {
    let mut harness = Harness::new();

    assert_eq!(
        harness.ask("newPage", json!({ "workspace": "dev", "command": "new", "context": {} })).unwrap(),
        json!({ "route": "/w/dev/wiki?new=1" })
    );
}

#[test]
fn the_edit_page_menu_item_answers_the_route_of_the_pages_file() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Git tab", "dir": "tools" }));
    let page = harness.ask("get", json!({ "id": id })).unwrap()["page"].as_str().unwrap().to_owned();
    let expected: Vec<String> = page.split('/').map(crate::links::encoded).collect();
    harness.sent();

    let answer = harness
        .ask(
            "menu.run",
            json!({ "workspace": "dev", "plugin": "wiki", "item": "edit-page", "place": "wiki.page", "context": { "id": id } }),
        )
        .unwrap();

    assert_eq!(answer, json!({ "route": format!("/w/dev/files/{}?view=text", expected.join("/")) }));
    assert!(answer["route"].as_str().unwrap().starts_with("/w/dev/files/%2Epapote/"), "{answer}");
    assert_eq!(harness.sent(), [] as [Value; 0], "nothing was written");
}

#[test]
fn the_settings_and_delete_menu_items_tell_the_views() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Git tab" }));
    harness.sent();

    for (item, action) in [("page-settings", "settings"), ("delete-page", "delete")] {
        let answer = harness
            .ask(
                "menu.run",
                json!({ "workspace": "dev", "plugin": "wiki", "item": item, "place": "wiki.page", "context": { "id": id } }),
            )
            .unwrap();

        assert_eq!(answer, json!({}));
        assert_eq!(
            harness.sent(),
            [json!({ "jsonrpc": "2.0", "method": "view.event", "params": { "name": "action", "data": { "action": action, "id": id } } })]
        );
    }
}

#[test]
fn the_folder_menu_items_answer_the_route_of_the_folders_listing() {
    let mut harness = Harness::new();
    harness.sent();

    for (item, suffix) in [("open-folder", ""), ("new-page-here", "?new=1")] {
        let nested = harness
            .ask(
                "menu.run",
                json!({ "workspace": "dev", "item": item, "place": "wiki.page", "context": { "folder": "tools/git" } }),
            )
            .unwrap();
        let odd = harness
            .ask(
                "menu.run",
                json!({ "workspace": "dev", "item": item, "place": "wiki.page", "context": { "folder": "my docs/é" } }),
            )
            .unwrap();

        assert_eq!(nested, json!({ "route": format!("/w/dev/wiki/~folder/tools/git{suffix}") }));
        assert_eq!(odd, json!({ "route": format!("/w/dev/wiki/~folder/my%20docs/%C3%A9{suffix}") }));
    }
    assert_eq!(harness.sent(), [] as [Value; 0], "nothing was written");
}

#[test]
fn a_folder_menu_item_without_its_folder_is_refused() {
    let mut harness = Harness::new();
    harness.sent();

    for item in ["open-folder", "new-page-here"] {
        for context in [json!({}), json!({ "folder": "" })] {
            let answer = harness.ask("menu.run", json!({ "workspace": "dev", "item": item, "context": context }));

            assert_eq!(answer, Err(("the menu came without the folder".to_owned(), "invalid".to_owned())));
        }
    }
    assert_eq!(harness.sent(), [] as [Value; 0]);
}

#[test]
fn a_menu_item_that_is_none_or_a_page_that_is_gone_is_refused() {
    let mut harness = Harness::new();
    let id = harness.create(json!({ "name": "Git tab" }));
    harness.sent();

    let item = harness.ask("menu.run", json!({ "item": "rename", "context": { "id": id } }));
    let page = harness.ask("menu.run", json!({ "item": "edit-page", "context": { "id": "nope" } }));

    assert_eq!(item, Err(("no menu item rename".to_owned(), "invalid".to_owned())));
    assert_eq!(page.unwrap_err().1, "not-found");
    assert_eq!(harness.sent(), [] as [Value; 0]);
}

#[test]
fn the_folder_setting_points_the_wiki_elsewhere_and_tells_the_views() {
    let mut harness = Harness::new();
    let message = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": {}, "settings": { "folder": ".papote/docs", "searchMaxResults": 1 } } });

    assert_eq!(harness.server.handle(&message.to_string()), None);
    harness.create(json!({ "name": "Git tab" }));

    assert!(harness.dir.path().join(".papote/docs.json").exists());
    assert_eq!(harness.server.plugin.search_max, 1);
    assert_eq!(harness.sent()[0]["params"]["name"], "changed");
}

#[test]
fn settings_come_with_initialize_or_are_asked_for() {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join(".papote")).unwrap();
    let wiki = Wiki::new(dir.path(), Box::new(FakeClock::default()), Box::new(papote_plugin_sdk::ids::new_uuid));
    let mut server = Server::new(wiki).with_settings(|| Ok(r#"{"rewriteLinks":false}"#.to_owned()));

    server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }).to_string());

    assert!(!server.plugin.store.rewrite_links);
}

#[test]
fn without_a_workspace_folder_every_call_says_so() {
    let mut harness = Harness::in_dir(TempDir::new());

    let listing = harness.ask("list", json!({})).unwrap();
    let create = harness.ask("create", json!({ "name": "x" }));
    let links = harness.ask("resolveLink", json!({ "workspace": "dev", "links": ["wiki:x"] })).unwrap();
    let tool = harness.request("tools/call", json!({ "name": "list", "arguments": {} }))["result"].clone();

    assert_eq!(listing, json!({ "state": "no-folder" }));
    assert_eq!(create, Err((NO_FOLDER.to_owned(), "unavailable".to_owned())));
    assert_eq!(links, json!({ "results": [{ "error": "unavailable" }] }));
    assert_eq!(tool, json!({ "content": [{ "type": "text", "text": NO_FOLDER }], "isError": true }));
}

#[test]
fn a_tool_call_answers_json_text_or_an_error_result() {
    let mut harness = Harness::new();

    let created = harness.request(
        "tools/call",
        json!({ "name": "create", "arguments": { "name": "Git tab", "description": "", "markdown": "" } }),
    )["result"]
        .clone();
    let refused = harness.request("tools/call", json!({ "name": "delete", "arguments": { "id": "nope" } }))["result"].clone();

    let text: Value = serde_json::from_str(created["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text["page"], ".papote/wiki/git-tab.md");
    assert_eq!(
        refused,
        json!({ "content": [{ "type": "text", "text": "no doc has id nope" }], "isError": true })
    );
}
