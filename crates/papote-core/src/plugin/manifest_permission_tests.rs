//! `plugin.json`'s permissions: `confirm`, the list of items with their sizes, the older object
//! form, `programs`, what adding a plugin grants, and the `papote` range. The rest of the
//! manifest's readings and refusals: `manifest_tests`.

use super::manifest::{ManifestError, parse};
use super::manifest_tests::{invalid_text, valid, with};
use serde_json::{Value, json};

#[test]
fn confirm_marks_the_four_reasons_and_refuses_others() {
    use super::manifest::ConfirmReason;
    let m = with(|v| {
        v["tools"] = json!(["push", "drop", "share", "write_note"]);
        v["confirm"] = json!({ "push": "outside-workspace", "drop": "hard-to-undo",
            "share": "grants-reach", "write_note": "changes-workspace" });
    })
    .unwrap();
    let marks: Vec<(&str, ConfirmReason)> =
        m.confirm.iter().map(|(t, r)| (t.as_str(), *r)).collect();
    assert_eq!(
        marks,
        [
            ("drop", ConfirmReason::HardToUndo),
            ("push", ConfirmReason::OutsideWorkspace),
            ("share", ConfirmReason::GrantsReach),
            ("write_note", ConfirmReason::ChangesWorkspace)
        ]
    );
    assert!(with(|v| v["confirm"] = json!({ "roll_dice": "reversible" })).is_err());
}

/// The wiki's example: a list of items with versions and an optional one, tools with sizes.
fn items_manifest(
    edit: impl FnOnce(&mut Value),
) -> Result<super::manifest::Manifest, ManifestError> {
    let mut v = valid();
    v["backend"] = json!({ "kind": "native", "run": ["git", "main.ts"] });
    v["permissions"] = json!([
        "capability:run",
        "capability:run.person",
        "files.write:${workspace}/.papote/runner",
        { "item": "program:git", "version": ">=2.40", "why": "Reads and writes your repository" },
        { "item": "program:cargo", "optional": true }
    ]);
    v["tools"] =
        json!({ "push": { "size": "large" }, "commit": { "size": "medium" }, "status": {} });
    edit(&mut v);
    parse(&v.to_string())
}

#[test]
fn permissions_are_a_list_of_items_and_tools_carry_a_size() {
    use crate::permission_items::Size;
    let m = items_manifest(|_| {}).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let items: Vec<String> = m.requests.iter().map(|r| r.item.to_string()).collect();
    assert_eq!(
        items,
        [
            "capability:run",
            "capability:run.person",
            "files.write:${workspace}/.papote/runner",
            "program:git",
            "program:cargo"
        ]
    );
    assert_eq!(m.requests[3].version.as_deref(), Some(">=2.40"));
    assert!(m.requests[4].optional);
    // The block the sandbox reads is made from them.
    assert_eq!(m.permissions.programs.always, ["git>=2.40"]);
    assert_eq!(m.permissions.programs.detect, ["cargo"]);
    assert_eq!(m.permissions.files.write, ["${workspace}/.papote/runner"]);
    assert_eq!(m.permissions.host.len(), 2);
    assert_eq!(m.tools, ["commit", "push", "status"]);
    assert_eq!(m.tool_sizes.get("push"), Some(&Size::Large));
    assert_eq!(m.tool_sizes.get("commit"), Some(&Size::Medium));
    assert_eq!(m.tool_sizes.get("status"), None, "small says nothing");
    assert_eq!(m.confirm.len(), 2);
}

#[test]
fn the_reader_refuses_what_the_wiki_says_it_refuses() {
    let bad = |list: Value| invalid_text_with(|v| v["permissions"] = list);
    assert!(bad(json!(["bogus:x"])).contains("unknown kind"));
    assert!(bad(json!(["program:git", "program:git"])).contains("listed twice"));
    assert!(bad(json!(["secret:*"])).contains("glob is not allowed"));
    assert!(bad(json!(["capability:*"])).contains("glob is not allowed"));
    assert!(bad(json!(["files.write:${workspace}/../x"])).contains("`..`"));
    assert!(bad(json!(["capability:run.person"])).contains("needs capability:run"));
    assert!(bad(json!(["tool:git.push"])).contains("not something a plugin requests"));
    let tools = invalid_text_with(|v| v["tools"] = json!({ "x": { "size": "huge" } }));
    assert!(tools.contains("tools.x"), "{tools}");
}

fn invalid_text_with(edit: impl FnOnce(&mut Value)) -> String {
    match items_manifest(edit) {
        Err(ManifestError::Invalid(t)) => t,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn the_older_object_and_confirm_still_load_with_a_warning_each() {
    use crate::permission_items::Size;
    let m = with(|v| {
        v["tools"] = json!(["push", "write_note"]);
        v["confirm"] = json!({ "push": "outside-workspace", "write_note": "changes-workspace" });
    })
    .unwrap();
    // The object is a warning, and each tool of `confirm` another.
    assert_eq!(m.warnings.len(), 3, "{:?}", m.warnings);
    assert!(m.warnings.iter().any(|w| w.starts_with("permissions:")));
    assert!(m.warnings.iter().any(|w| w.starts_with("confirm.push:")));
    assert_eq!(m.tool_sizes.get("push"), Some(&Size::Large));
    assert_eq!(m.tool_sizes.get("write_note"), Some(&Size::Medium));
    // The requests are the object's, with the version and the program.
    let git = m
        .requests
        .iter()
        .find(|r| r.item.target() == "node")
        .unwrap();
    assert_eq!(git.version.as_deref(), Some(">=22.6"));
}

#[test]
fn the_programs_key_holds_homes_beside_a_list() {
    let m = items_manifest(|v| {
        v["programs"] = json!({ "homes": { "cargo": ["CARGO_HOME"] } });
    })
    .unwrap();
    assert_eq!(m.permissions.programs.homes_of("cargo").len(), 1);
    let text =
        invalid_text_with(|v| v["programs"] = json!({ "homes": { "ruby": ["CARGO_HOME"] } }));
    assert!(text.contains("programs.homes"), "{text}");
    // With the object form, homes belong inside it.
    let text = invalid_text(|v| v["programs"] = json!({ "homes": {} }));
    assert!(text.contains("programs"), "{text}");
}

#[test]
fn adding_a_plugin_grants_the_items_it_requests() {
    use crate::plugin::added::PluginGrant;
    use crate::time::Timestamp;
    let m = items_manifest(|v| {
        v["permissions"]
            .as_array_mut()
            .unwrap()
            .push(json!("network:https://*.docker.io"));
    })
    .unwrap();
    let grant = PluginGrant::of(&m, Timestamp(0));
    let granted: Vec<String> = grant
        .granted_items()
        .iter()
        .map(|i| i.to_string())
        .collect();
    assert!(
        granted.contains(&"network:https://*.docker.io".to_owned()),
        "{granted:?}"
    );
    assert!(granted.contains(&"program:cargo".to_owned()));
    // A `*.` wildcard host is in the older block too, which the runner reads.
    assert_eq!(grant.permissions.network, ["https://*.docker.io"]);
}

#[test]
fn the_papote_range_is_read_and_checked_against_a_version() {
    let m = with(|v| v["papote"] = json!(">=0.3 <0.5")).unwrap();
    assert_eq!(m.papote.as_deref(), Some(">=0.3 <0.5"));
    assert_eq!(m.papote_fault("0.4.2"), None);
    assert_eq!(
        m.papote_fault("0.5.0").as_deref(),
        Some("it needs Papote >=0.3 <0.5, and this is 0.5.0")
    );
    assert_eq!(
        with(|_| {}).unwrap().papote_fault("9.9.9"),
        None,
        "no range: any"
    );
    let text = invalid_text(|v| v["papote"] = json!("soon"));
    assert!(text.contains("papote: range \"soon\""), "{text}");
}
