//! Commands, menu items and search providers run by entry through the gateway, against the fake
//! host: the handler gets the slot's params, and a `route` comes back as a checked address.

use super::super::tests::{Setup, dev, setup_with};
use super::*;
use crate::fakes::block_on;
use serde_json::json;

/// Files, with its tab, a command of each kind, menu items of each kind and a search provider.
fn files() -> Value {
    json!({ "id": "files", "name": "Files", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "contribute": {
            "shell.tab": [{ "id": "files", "title": "Files", "view": "views/tab.js" }],
            "shell.pane": [{ "id": "changes", "title": "Changes", "bar": "tab:files",
                "view": "views/changes.js" }],
            "shell.command": [
                { "id": "quick-open", "title": "Go to file", "handler": "quickOpen" },
                { "id": "docs", "title": "Docs", "link": "/w/dev/files" } ],
            "shell.menu": [
                { "id": "search-here", "place": "pane:explorer/item", "title": "Search here",
                  "handler": "searchHere" },
                { "id": "see-diff", "place": "conversation/item", "title": "See diff",
                  "handler": "seeDiff" },
                { "id": "open", "place": "pane:explorer/item", "command": "quick-open" },
                { "id": "open-with", "place": "pane:explorer/item", "title": "Open with",
                  "submenu": "core:viewers" } ],
            "shell.search": [{ "id": "files", "title": "Files", "handler": "search" }] } })
}

fn setup(add: bool) -> Setup {
    let s = setup_with(vec![files()]);
    if add {
        s.plugins.set_digest("files", &"ab".repeat(32));
        let plan = block_on(s.gateway.add_plan(&dev(), "files")).unwrap();
        block_on(s.gateway.add(&dev(), "files", &plan)).unwrap();
    }
    s
}

fn context() -> Map<String, Value> {
    json!({ "route": "/w/dev" }).as_object().cloned().unwrap()
}

fn command(s: &Setup, id: &str) -> Result<SlotAnswer, GatewayError> {
    block_on(s.gateway.run_command(&dev(), "files", id, context()))
}

fn not_found(e: GatewayError) -> NotFoundReason {
    match e {
        GatewayError::Plugin(PluginError::NotFound { reason, .. }) => reason,
        other => panic!("not a not-found: {other:?}"),
    }
}

#[test]
fn a_command_calls_its_handler_and_answers_its_route() {
    let s = setup(true);
    let answer = json!({ "route": { "tab": "files", "query": { "quick": "1" } } });
    s.plugins.push_handler(Ok(answer.clone()));
    let got = command(&s, "quick-open").unwrap();
    assert_eq!(got.value, answer);
    assert_eq!(got.route.as_deref(), Some("/w/dev/files?quick=1"));
    let calls = s.plugins.handler_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "files");
    assert_eq!(calls[0].1, "quickOpen");
    assert_eq!(
        calls[0].2,
        json!({ "workspace": "dev", "command": "quick-open", "context": { "route": "/w/dev" } })
    );
}

#[test]
fn an_answer_without_route_has_none() {
    let s = setup(true);
    s.plugins.push_handler(Ok(json!({})));
    assert_eq!(command(&s, "quick-open").unwrap().route, None);
}

#[test]
fn a_route_out_of_the_plugins_tabs_fails_the_call() {
    let s = setup(true);
    s.plugins
        .push_handler(Ok(json!({ "route": { "tab": "settings" } })));
    match command(&s, "quick-open") {
        Err(GatewayError::Plugin(PluginError::Protocol(why))) => {
            assert!(why.contains("files answered a route"), "{why}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn unknown_link_and_unadded_commands_are_refused_before_any_call() {
    let s = setup(true);
    assert_eq!(
        not_found(command(&s, "nope").unwrap_err()),
        NotFoundReason::Undeclared
    );
    assert!(matches!(
        command(&s, "docs"),
        Err(GatewayError::Plugin(PluginError::Invalid(_)))
    ));
    let unadded = setup(false);
    assert_eq!(
        not_found(command(&unadded, "quick-open").unwrap_err()),
        NotFoundReason::NotAdded
    );
    let other = block_on(s.gateway.run_command(&dev(), "ghost", "x", Map::new()));
    assert_eq!(not_found(other.unwrap_err()), NotFoundReason::UnknownPlugin);
    let ws = WorkspaceSlug::parse("other").unwrap();
    let gone = block_on(
        s.gateway
            .run_command(&ws, "files", "quick-open", Map::new()),
    );
    assert_eq!(
        not_found(gone.unwrap_err()),
        NotFoundReason::UnknownWorkspace
    );
    assert!(s.plugins.handler_calls().is_empty());
}

#[test]
fn a_menu_item_calls_its_handler_with_place_and_item() {
    let s = setup(true);
    s.plugins.push_handler(Ok(
        json!({ "route": { "tab": "files", "query": { "search": "x", "in": "src" } } }),
    ));
    let got = block_on(s.gateway.run_menu_item(
        &dev(),
        "files",
        "search-here",
        "files.explorer",
        context(),
    ))
    .unwrap();
    assert_eq!(got.route.as_deref(), Some("/w/dev/files?in=src&search=x"));
    let calls = s.plugins.handler_calls();
    assert_eq!(calls[0].1, "searchHere");
    assert_eq!(
        calls[0].2,
        json!({ "workspace": "dev", "place": "files.explorer",
            "context": { "route": "/w/dev" }, "item": "search-here" })
    );
}

#[test]
fn a_conversations_menu_item_gets_its_facts_and_may_open_a_pane() {
    let s = setup(true);
    let facts = json!({ "conversation": "c_1", "title": "Fix the tree", "workPlace": "own",
        "folder": ".papote/work/fix-the-tree" });
    let run = |answer: Value| {
        s.plugins.push_handler(Ok(answer));
        block_on(s.gateway.run_menu_item(
            &dev(),
            "files",
            "see-diff",
            "conversation/item",
            facts.as_object().cloned().unwrap(),
        ))
    };
    let got = run(json!({ "route": { "tab": "files", "pane": "changes",
        "query": { "diff": "c_1" } } }))
    .unwrap();
    assert_eq!(
        got.route.as_deref(),
        Some("/w/dev/files?pane=files%3Achanges&diff=c_1")
    );
    let calls = s.plugins.handler_calls();
    assert_eq!(calls[0].1, "seeDiff");
    assert_eq!(
        calls[0].2,
        json!({ "workspace": "dev", "place": "conversation/item", "context": facts,
            "item": "see-diff" })
    );
    // A pane that is not the plugin's fails the call: the shell never guesses.
    match run(json!({ "route": { "tab": "files", "pane": "explorer" } })) {
        Err(GatewayError::Plugin(PluginError::Protocol(why))) => {
            assert!(why.contains("not one of the plugin's panes"), "{why}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn command_and_submenu_items_are_not_run_as_menu_items() {
    let s = setup(true);
    for item in ["open", "open-with"] {
        let r = block_on(
            s.gateway
                .run_menu_item(&dev(), "files", item, "p", Map::new()),
        );
        assert!(
            matches!(r, Err(GatewayError::Plugin(PluginError::Invalid(_)))),
            "{item}"
        );
    }
    let r = block_on(
        s.gateway
            .run_menu_item(&dev(), "files", "nope", "p", Map::new()),
    );
    assert_eq!(not_found(r.unwrap_err()), NotFoundReason::Undeclared);
    assert!(s.plugins.handler_calls().is_empty());
}

fn query(locale: Option<&str>, limit: u32) -> SearchQuery {
    SearchQuery {
        query: "rest".into(),
        seq: 7,
        limit,
        context: context(),
        locale: locale.map(str::to_owned),
    }
}

#[test]
fn search_forwards_the_locale_to_the_provider() {
    let s = setup(true);
    s.plugins
        .push_handler(Ok(json!({ "seq": 7, "results": [] })));
    s.plugins
        .push_handler(Ok(json!({ "seq": 7, "results": [] })));
    let got = block_on(
        s.gateway
            .search(&dev(), "files", "files", query(Some("fr-CA"), 8)),
    )
    .unwrap();
    assert_eq!(got, json!({ "seq": 7, "results": [] }));
    block_on(s.gateway.search(&dev(), "files", "files", query(None, 8))).unwrap();
    let calls = s.plugins.handler_calls();
    assert_eq!(calls[0].1, "search");
    assert_eq!(
        calls[0].2,
        json!({ "workspace": "dev", "query": "rest", "seq": 7, "limit": 8,
            "context": { "route": "/w/dev" }, "locale": "fr-CA" })
    );
    assert!(calls[1].2.get("locale").is_none(), "{}", calls[1].2);
}

#[test]
fn search_refuses_a_bad_locale_limit_or_provider() {
    let s = setup(true);
    for q in [
        query(Some("français"), 8),
        query(Some("e"), 8),
        query(None, 0),
        query(None, 51),
    ] {
        let r = block_on(s.gateway.search(&dev(), "files", "files", q.clone()));
        assert!(
            matches!(r, Err(GatewayError::Plugin(PluginError::Invalid(_)))),
            "{q:?}"
        );
    }
    let r = block_on(s.gateway.search(&dev(), "files", "nope", query(None, 8)));
    assert_eq!(not_found(r.unwrap_err()), NotFoundReason::Undeclared);
    assert!(s.plugins.handler_calls().is_empty());
}

#[test]
fn locale_shapes() {
    for ok in ["en", "fr-CA", "zh-Hant-TW", "es-419", "de-CH-1996"] {
        assert_eq!(check_locale(ok), Ok(()), "{ok}");
    }
    for bad in ["", "e", "en_US", "en-", "-en", "fr-toolongsubtag", "e1"] {
        assert!(check_locale(bad).is_err(), "{bad}");
    }
}
