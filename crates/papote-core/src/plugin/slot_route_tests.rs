//! A handler's `route`: written as the address the shell follows, refused when it leaves the
//! plugin's tabs or breaks `navigate`'s rules.

use super::*;
use crate::plugin::manifest::parse;
use serde_json::json;

fn files() -> Manifest {
    let m = json!({ "id": "files", "name": "Files", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "contribute": {
            "shell.tab": [
                { "id": "files", "title": "Files", "view": "views/tab.js" },
                { "id": "history", "title": "History", "view": "views/history.js" } ],
            "shell.pane": [
                { "id": "explorer", "title": "Explorer", "bar": "tab:files", "view": "views/explorer.js" },
                { "id": "log", "title": "Log", "bar": "tab:history", "view": "views/log.js" },
                { "id": "pages", "title": "Pages", "bar": "tab:wiki", "view": "views/pages.js" },
                { "id": "notes", "title": "Notes", "bar": "right", "view": "views/notes.js" } ] } });
    parse(&m.to_string()).unwrap()
}

fn dev() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn route(answer: Value) -> Result<Option<String>, String> {
    route_of(&answer, &dev(), &files())
}

#[test]
fn no_route_is_none() {
    assert_eq!(route(json!({})), Ok(None));
    assert_eq!(route(json!({ "route": null })), Ok(None));
    assert_eq!(route(json!(null)), Ok(None));
    assert_eq!(route(json!([1, 2])), Ok(None));
}

#[test]
fn the_tab_root_with_a_hint() {
    let r = route(json!({ "route": { "tab": "files", "query": { "search": "foo bar" } } }));
    assert_eq!(r, Ok(Some("/w/dev/files?search=foo%20bar".into())));
}

#[test]
fn segments_and_values_are_encoded_and_keys_sorted() {
    let r = route(json!({ "route": { "tab": "files",
        "path": ["server", "a/b c", "é.rs"], "query": { "quick": "1", "line": "16-17" } } }));
    assert_eq!(
        r,
        Ok(Some(
            "/w/dev/files/server/a%2Fb%20c/%C3%A9.rs?line=16-17&quick=1".into()
        ))
    );
}

#[test]
fn bad_routes_are_refused() {
    let cases = [
        (json!({ "tab": "wiki" }), "not one of the plugin's tabs"),
        (json!({ "tab": "Files" }), "not one of the plugin's tabs"),
        (json!({ "tab": "files", "path": [".."] }), "'..'"),
        (json!({ "tab": "files", "path": [""] }), "empty"),
        (json!({ "tab": "files", "path": ["a\u{0}"] }), "control"),
        (
            json!({ "tab": "files", "query": { "c": "x" } }),
            "the shell's own",
        ),
        (
            json!({ "tab": "files", "query": { "plugin": "x" } }),
            "the shell's own",
        ),
        (
            json!({ "tab": "files", "query": { "a b": "x" } }),
            "query key",
        ),
        (
            json!({ "tab": "files", "query": { "k": "\u{202E}x" } }),
            "control",
        ),
        (json!({ "tab": "files", "query": { "k": 1 } }), "`route`"),
        (json!({ "tab": "files", "hash": "x" }), "`route`"),
        (json!("/w/dev/files"), "`route`"),
        (json!({ "path": ["a"] }), "`route`"),
    ];
    for (raw, why) in cases {
        let err = route(json!({ "route": raw.clone() })).unwrap_err();
        assert!(err.contains(why), "{raw}: {err}");
    }
}

#[test]
fn a_pane_of_the_tab_is_named_as_the_shell_names_it() {
    let r = route(json!({ "route": { "tab": "files", "pane": "explorer" } }));
    assert_eq!(r, Ok(Some("/w/dev/files?pane=files%3Aexplorer".into())));
    let r = route(
        json!({ "route": { "tab": "history", "path": ["a b"], "pane": "log",
        "query": { "at": "HEAD", "line": "3" } } }),
    );
    assert_eq!(
        r,
        Ok(Some(
            "/w/dev/history/a%20b?pane=files%3Alog&at=HEAD&line=3".into()
        ))
    );
    // `null` is no pane, as an absent key.
    let r = route(json!({ "route": { "tab": "files", "pane": null } }));
    assert_eq!(r, Ok(Some("/w/dev/files".into())));
}

#[test]
fn a_pane_out_of_the_tab_is_refused() {
    let cases = [
        (json!({ "tab": "files", "pane": "nope" }), "not one of"),
        // The bare id only: the core writes the plugin's.
        (
            json!({ "tab": "files", "pane": "files:explorer" }),
            "not one of the plugin's panes",
        ),
        (
            json!({ "tab": "files", "pane": "log" }),
            "not in the tab \"files\"",
        ),
        // Its own pane lent to another plugin's tab is not in its own tab either.
        (
            json!({ "tab": "files", "pane": "pages" }),
            "on the bar \"tab:wiki\"",
        ),
        (
            json!({ "tab": "files", "pane": "notes" }),
            "on the bar \"right\"",
        ),
        (json!({ "tab": "files", "pane": 1 }), "`route`"),
        (
            json!({ "tab": "files", "query": { "pane": "files:explorer" } }),
            "the shell's own",
        ),
        (
            json!({ "tab": "files", "pane": "explorer", "query": { "pane": "x" } }),
            "the shell's own",
        ),
    ];
    for (raw, why) in cases {
        let err = route(json!({ "route": raw.clone() })).unwrap_err();
        assert!(err.contains(why), "{raw}: {err}");
    }
}

#[test]
fn limits_are_the_navigate_limits() {
    let long = "x".repeat(MAX_SEGMENT + 1);
    assert!(route(json!({ "route": { "tab": "files", "path": [long] } })).is_err());
    let many: Vec<String> = (0..=MAX_SEGMENTS).map(|i| i.to_string()).collect();
    assert!(route(json!({ "route": { "tab": "files", "path": many } })).is_err());
    let keys: serde_json::Map<String, Value> = (0..=MAX_QUERY_KEYS)
        .map(|i| (format!("k{i}"), json!("v")))
        .collect();
    assert!(route(json!({ "route": { "tab": "files", "query": keys } })).is_err());
    let value = "v".repeat(MAX_QUERY_VALUE + 1);
    assert!(route(json!({ "route": { "tab": "files", "query": { "k": value } } })).is_err());
    let ok: Vec<String> = (0..MAX_SEGMENTS).map(|i| i.to_string()).collect();
    assert!(route(json!({ "route": { "tab": "files", "path": ok } })).is_ok());
}

#[test]
fn bounds_count_characters_and_encoded_dots_stay_text() {
    let wide = "é".repeat(MAX_SEGMENT);
    assert!(route(json!({ "route": { "tab": "files", "path": [wide] } })).is_ok());
    assert!(route(json!({ "route": { "tab": "files", "path": ["."] } })).is_err());
    let key = "k".repeat(MAX_QUERY_KEY);
    assert!(route(json!({ "route": { "tab": "files", "query": { key: "v" } } })).is_ok());
    let long_key = "k".repeat(MAX_QUERY_KEY + 1);
    assert!(route(json!({ "route": { "tab": "files", "query": { long_key: "v" } } })).is_err());
    assert!(route(json!({ "route": { "tab": "files", "query": { "clé": "v" } } })).is_err());
    // An encoded `..` is a name, encoded again: it cannot climb out of the tab.
    let r = route(json!({ "route": { "tab": "files", "path": ["%2E%2E", "x"] } }));
    assert_eq!(r, Ok(Some("/w/dev/files/%252E%252E/x".into())));
}
