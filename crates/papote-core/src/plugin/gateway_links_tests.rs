//! `link.resolve` through the gateway, against the fake host: links reach the owner added to the
//! workspace, one call per owner, and every answer is checked before the shell sees it.

use super::tests::{Setup, dev, setup_with};
use super::*;
use crate::fakes::block_on;
use crate::plugin::links::{LinkErrorCode, LinkFailure, LinkResult, LinkTarget, ResolvedLink};
use crate::plugin::refusal::PluginRef;
use serde_json::{Value, json};

/// A plugin with a tab `id` that opens the links of `scheme`.
fn owner(id: &str, scheme: &str) -> Value {
    json!({ "id": id, "name": format!("The {id}"), "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "contribute": {
            "shell.tab": [{ "id": id, "title": id, "view": "views/tab.js" }],
            "shell.link": [{ "scheme": scheme, "handler": "resolveLinks" }] } })
}

/// Files (`file:`) and Wiki (`wiki:`) found; `added` of them added to `dev`.
fn setup(added: &[&str]) -> Setup {
    let s = setup_with(vec![owner("files", "file"), owner("wiki", "wiki")]);
    for id in added {
        s.plugins.set_digest(id, &"ab".repeat(32));
        let plan = block_on(s.gateway.add_plan(&dev(), id)).unwrap();
        block_on(s.gateway.add(&dev(), id, &plan)).unwrap();
    }
    s
}

fn resolve(s: &Setup, links: &[&str]) -> Vec<LinkResult> {
    let links = links.iter().map(|l| (*l).to_owned()).collect();
    block_on(s.gateway.resolve_links(&dev(), links)).unwrap()
}

fn failure(result: &LinkResult) -> &LinkFailure {
    match result {
        LinkResult::Failed(f) => f,
        LinkResult::Resolved(r) => panic!("resolved: {r:?}"),
    }
}

#[test]
fn each_owner_is_called_once_and_results_keep_the_order_asked() {
    let s = setup(&["files", "wiki"]);
    s.plugins.answer_handler(
        "files",
        Ok(json!({ "results": [
            { "route": "/w/dev/files/src/main.rs?line=16-17", "target": { "lines": "16-17" },
              "title": "main.rs:16-17", "icon": "file-code" },
            { "error": "not-found", "message": "No file gone.rs." } ] })),
    );
    s.plugins.answer_handler(
        "wiki",
        Ok(
            json!({ "results": [{ "route": "/w/dev/wiki/Runner#restarts",
            "target": { "heading": "restarts" }, "title": "Runner › restarts" }] }),
        ),
    );
    let results = resolve(
        &s,
        &[
            "file:src/main.rs#16-17",
            "wiki:Runner#restarts",
            "file:gone.rs",
        ],
    );
    assert_eq!(
        results[0],
        LinkResult::Resolved(ResolvedLink {
            plugin: "files".into(),
            route: "/w/dev/files/src/main.rs?line=16-17".into(),
            target: Some(LinkTarget::Lines {
                lines: "16-17".into()
            }),
            title: "main.rs:16-17".into(),
            icon: Some("file-code".into()),
        })
    );
    assert!(matches!(&results[1], LinkResult::Resolved(r) if r.plugin == "wiki"));
    let gone = failure(&results[2]);
    assert_eq!(gone.error, LinkErrorCode::NotFound);
    assert_eq!(gone.message.as_deref(), Some("No file gone.rs."));
    assert_eq!(gone.plugin.as_deref(), Some("files"));
    let mut calls = s.plugins.handler_calls();
    calls.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0].1, "resolveLinks");
    assert_eq!(
        calls[0].2,
        json!({ "workspace": "dev", "links": ["file:src/main.rs#16-17", "file:gone.rs"] })
    );
    assert_eq!(calls[1].2["links"], json!(["wiki:Runner#restarts"]));
}

#[test]
fn a_scheme_nobody_added_owns_names_the_plugins_that_would() {
    let s = setup(&["wiki"]);
    let results = resolve(&s, &["file:a.rs", "run:42"]);
    let file = failure(&results[0]);
    assert_eq!(file.error, LinkErrorCode::NoOwner);
    assert_eq!(file.scheme.as_deref(), Some("file"));
    assert_eq!(
        file.offered_by,
        [PluginRef {
            id: "files".into(),
            name: Some("The files".into())
        }]
    );
    assert!(failure(&results[1]).offered_by.is_empty());
    assert!(s.plugins.handler_calls().is_empty());
    assert_eq!(
        serde_json::to_value(&results[1]).unwrap(),
        json!({ "error": "no-owner", "scheme": "run", "offeredBy": [] })
    );
}

#[test]
fn malformed_and_core_links_are_invalid_without_a_call() {
    let s = setup(&["files"]);
    let long = format!("file:{}", "a".repeat(crate::plugin::links::MAX_LINK_LEN));
    let results = resolve(
        &s,
        &[
            "no scheme",
            "File:x",
            "conversation:c_1",
            "file:a\nb",
            &long,
        ],
    );
    for r in &results {
        assert_eq!(failure(r).error, LinkErrorCode::Invalid, "{r:?}");
    }
    assert!(s.plugins.handler_calls().is_empty());
}

#[test]
fn a_failed_call_or_a_wrong_count_makes_the_whole_batch_unavailable() {
    let s = setup(&["files"]);
    s.plugins
        .answer_handler("files", Err(PluginError::Timeout("resolveLinks".into())));
    for r in resolve(&s, &["file:a", "file:b"]) {
        let f = failure(&r);
        assert_eq!(f.error, LinkErrorCode::Unavailable);
        assert!(f.message.as_deref().unwrap().contains("timed out"), "{f:?}");
    }
    s.plugins
        .answer_handler("files", Ok(json!({ "results": [{ "error": "invalid" }] })));
    for r in resolve(&s, &["file:a", "file:b"]) {
        let f = failure(&r);
        assert!(
            f.message.as_deref().unwrap().contains("1 results for 2"),
            "{f:?}"
        );
    }
}

#[test]
fn an_answer_outside_the_rules_is_refused_link_by_link() {
    let s = setup(&["files", "wiki"]);
    let bad = [
        json!({ "route": "/w/dev/wiki/Runner", "title": "another plugin's tab" }),
        json!({ "route": "/w/other/files/a", "title": "another workspace" }),
        json!({ "route": "https://example.com", "title": "outside" }),
        json!({ "route": "/w/dev/files/../settings", "title": "dot-dot" }),
        json!({ "route": "/w/dev/filesx/a", "title": "a longer segment" }),
        json!({ "route": "/w/dev/files/a" }),
        json!({ "route": "/w/dev/files/a", "title": "  " }),
        json!({ "route": "/w/dev/files/a", "title": "t", "target": { "lines": "9-2" } }),
        json!({ "route": "/w/dev/files/a", "title": "t", "icon": "icons/a.svg" }),
    ];
    let n = bad.len();
    s.plugins
        .answer_handler("files", Ok(json!({ "results": bad.to_vec() })));
    let links: Vec<String> = (0..n).map(|i| format!("file:{i}")).collect();
    let links: Vec<&str> = links.iter().map(String::as_str).collect();
    for (i, r) in resolve(&s, &links).iter().enumerate() {
        let f = failure(r);
        assert_eq!(f.error, LinkErrorCode::Unavailable, "{i}: {f:?}");
        assert!(
            f.message.as_deref().unwrap().contains("cannot open"),
            "{i}: {f:?}"
        );
    }
    s.plugins.answer_handler(
        "files",
        Ok(json!({ "results": [
            { "route": "/w/dev/files", "title": "root" },
            { "route": "/w/dev/files?search=x", "title": "query" },
            { "error": "teapot" } ] })),
    );
    let ok = resolve(&s, &["file:", "file:?", "file:t"]);
    assert!(matches!(ok[0], LinkResult::Resolved(_)), "{ok:?}");
    assert!(matches!(ok[1], LinkResult::Resolved(_)), "{ok:?}");
    assert_eq!(failure(&ok[2]).error, LinkErrorCode::Unavailable);
}

#[test]
fn each_scheme_goes_to_its_own_handler() {
    let mut two = owner("files", "file");
    two["contribute"]["shell.link"] = json!([
        { "scheme": "file", "handler": "resolveFiles" },
        { "scheme": "dir", "handler": "resolveDirs" } ]);
    let s = setup_with(vec![two]);
    s.plugins.set_digest("files", &"ab".repeat(32));
    let plan = block_on(s.gateway.add_plan(&dev(), "files")).unwrap();
    block_on(s.gateway.add(&dev(), "files", &plan)).unwrap();
    s.plugins.answer_handler(
        "files",
        Ok(json!({ "results": [{ "error": "not-found" }] })),
    );
    resolve(&s, &["file:a", "dir:b"]);
    let mut handlers: Vec<(String, Value)> = s
        .plugins
        .handler_calls()
        .into_iter()
        .map(|(_, h, args)| (h, args["links"].clone()))
        .collect();
    handlers.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        handlers,
        [
            ("resolveDirs".to_owned(), json!(["dir:b"])),
            ("resolveFiles".to_owned(), json!(["file:a"])),
        ]
    );
}

#[test]
fn the_first_plugin_added_owns_a_scheme_two_open() {
    let s = setup_with(vec![owner("files", "file"), owner("other", "file")]);
    for id in ["other", "files"] {
        s.plugins.set_digest(id, &"ab".repeat(32));
        let plan = block_on(s.gateway.add_plan(&dev(), id)).unwrap();
        block_on(s.gateway.add(&dev(), id, &plan)).unwrap();
    }
    s.plugins.answer_handler(
        "other",
        Ok(json!({ "results": [{ "error": "not-found" }] })),
    );
    let results = resolve(&s, &["file:a"]);
    assert_eq!(failure(&results[0]).plugin.as_deref(), Some("other"));
}

#[test]
fn too_many_links_or_an_unknown_workspace_are_refused() {
    let s = setup(&["files"]);
    let many = vec!["file:a".to_owned(); crate::plugin::links::MAX_LINKS + 1];
    let err = block_on(s.gateway.resolve_links(&dev(), many)).unwrap_err();
    assert!(
        matches!(err, GatewayError::Plugin(PluginError::Invalid(_))),
        "{err:?}"
    );
    let ghost = WorkspaceSlug::parse("ghost").unwrap();
    let err = block_on(s.gateway.resolve_links(&ghost, vec![])).unwrap_err();
    assert!(
        matches!(err, GatewayError::Plugin(PluginError::NotFound { .. })),
        "{err:?}"
    );
}
