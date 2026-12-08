//! `plan` against hostile contributors: no backend, entries that do not read, out-of-range
//! priorities, a `for` of the wrong shape, ids that are no plugin's, and an owner that lends to
//! its own slot. Each such entry is skipped with why, or passed by, and the call goes on.

use super::*;
use crate::plugin::manifest::parse;
use serde_json::json;

fn manifest(id: &str, extra: Value) -> Manifest {
    let mut m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    parse(&m.to_string()).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn with_backend(id: &str, entries: Value) -> Manifest {
    manifest(
        id,
        json!({ "backend": { "kind": "wasm", "component": "b.wasm" },
                "contribute": { "files.diagnostics": entries } }),
    )
}

fn offer(kind: &str, by: Option<&str>) -> OfferEntry {
    let mut v = json!({ "kind": kind, "accepts": "data", "context": { "language": "string" } });
    if let Some(by) = by {
        v["by"] = json!(by);
    }
    serde_json::from_value(v).unwrap()
}

fn nothing(_: &str) -> bool {
    false
}

fn run(
    kind: &str,
    by: Option<(&str, &str)>,
    live: bool,
    plugins: &[&Manifest],
) -> (Vec<Planned>, Vec<Skipped>) {
    let settings = Map::new();
    let added: Vec<Contributor<'_>> = plugins
        .iter()
        .map(|m| Contributor {
            manifest: m,
            settings: &settings,
            workspace_has: &nothing,
        })
        .collect();
    let args: Map<String, Value> = by
        .map(|(k, v)| [(k.to_owned(), json!(v))].into_iter().collect())
        .unwrap_or_default();
    let owner = PluginId::parse("files").unwrap();
    plan(
        &owner,
        "files.diagnostics",
        &offer(kind, by.map(|(k, _)| k)),
        &args,
        live,
        &added,
    )
}

#[test]
fn hostile_entries_are_skipped_with_why_and_the_rest_planned() {
    let messy = with_backend(
        "messy",
        json!([
            { "handler": "good", "priority": 3 },
            { "handler": "huge", "priority": 9_999_999_999i64 },
            { "handler": "words", "priority": "high" },
            { "priority": 1 },
            { "handler": "tools/call" },
            { "handler": "badfor", "for": { "language": "rust" } },
            { "handler": "filewhen", "when": { "file": "**/*.rs" } }
        ]),
    );
    let lazy = manifest(
        "lazy",
        json!({ "contribute": { "files.diagnostics": [{ "handler": "h" }] } }),
    );
    let (planned, skipped) = run("many", None, false, &[&messy, &lazy]);
    let handlers: Vec<&str> = planned.iter().map(|p| p.handler.as_str()).collect();
    assert_eq!(handlers, ["good"]);
    assert_eq!(planned[0].priority, 3);
    let why: Vec<(&str, &str)> = skipped
        .iter()
        .map(|s| (s.contribution.as_str(), s.message.as_str()))
        .collect();
    assert_eq!(why.len(), 7, "{why:?}");
    // A priority that is no i32 is refused, as a view slot refuses it.
    assert_eq!(why[0], ("huge", "`priority` must be an integer"), "{why:?}");
    assert_eq!(
        why[1],
        ("words", "`priority` must be an integer"),
        "{why:?}"
    );
    assert!(
        why[2] == ("#3", "has no `handler`: a data slot calls one"),
        "{why:?}"
    );
    assert_eq!(why[3].0, "tools/call");
    assert!(why[4].1.contains("`for` must map"), "{why:?}");
    assert!(why[5].1.contains("`when.file`"), "{why:?}");
    assert!(why[6].1.contains("lazy has no backend"), "{why:?}");
}

#[test]
fn the_owner_lending_to_its_own_slot_is_never_called() {
    let owner = with_backend("files", json!([{ "handler": "mine" }]));
    let other = with_backend("other", json!([{ "handler": "theirs" }]));
    let (planned, skipped) = run("many", None, false, &[&owner, &other]);
    assert_eq!(planned.len(), 1);
    assert_eq!(planned[0].plugin.as_str(), "other");
    assert!(skipped.is_empty());
}

#[test]
fn live_and_by_pass_entries_by_without_a_word() {
    let p = with_backend(
        "p",
        json!([
            { "handler": "still", "for": { "language": ["go"] } },
            { "handler": "rust", "for": { "language": ["rust"] }, "live": true },
            { "handler": "any", "live": "yes" }
        ]),
    );
    let (planned, skipped) = run("many", Some(("language", "rust")), true, &[&p]);
    let handlers: Vec<&str> = planned.iter().map(|p| p.handler.as_str()).collect();
    assert_eq!(handlers, ["rust"], "`live` must be true, not truthy");
    assert!(skipped.is_empty());
}

#[test]
fn chain_ids_that_are_no_plugin_are_ignored_and_one_takes_the_first() {
    let a = with_backend(
        "a",
        json!([{ "handler": "h", "after": ["b", "../x", 7, "B"], "priority": 5 }]),
    );
    let b = with_backend("b", json!([{ "handler": "h", "priority": 1 }]));
    let (chain, _) = run("chain", None, false, &[&a, &b]);
    let order: Vec<&str> = chain.iter().map(|p| p.plugin.as_str()).collect();
    assert_eq!(order, ["b", "a"], "`after: b` wins over priority");
    let (one, _) = run("one", None, false, &[&b, &a]);
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].plugin.as_str(), "a", "the highest priority");
}
