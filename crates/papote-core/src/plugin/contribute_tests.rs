//! The slots Files needs: each accepted typed, and each kind of refusal.

use super::contribute::{ContextFact, Contributions, parse};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn files_like() -> Value {
    json!({
        "shell.tab": [{ "id": "files", "title": "Files", "view": "views/tab.js" }],
        "shell.pane": [
            { "id": "explorer", "title": "Explorer", "icon": "folder", "bar": "tab:files",
              "view": "views/explorer.js", "order": 0 },
            { "id": "changes", "title": "Changes", "bar": "tab:files", "view": "views/changes.js",
              "badge": { "handler": "changesBadge" }, "when": { "workspaceHas": [".git/"] } }
        ],
        "shell.command": [
            { "id": "quick-open", "title": "Go to file", "keys": "Mod+P", "handler": "quickOpen" },
            { "id": "search", "title": "Search in files", "keys": ["Ctrl+Shift+F"],
              "link": "/w/dev/files?search=", "scope": "global", "group": "Files" },
            { "id": "rename", "title": "Rename", "keys": "F2", "handler": "rename",
              "scope": "files.explorer" }
        ],
        "shell.menu": [
            { "id": "rename", "place": "files.tree-row", "command": "rename", "group": "edit" },
            { "id": "delete", "place": "files.tree-row", "title": "Delete", "handler": "delete",
              "danger": true, "keys": "Delete", "priority": -1,
              "when": { "context": { "dir": false, "path": "**/*" } } },
            { "id": "open-with", "place": "pane:explorer/item", "title": "Open with…",
              "submenu": "core:viewers" },
            { "id": "ask", "place": "tab:files/title", "title": "Ask about this file",
              "handler": "ask" },
            { "id": "quote", "place": "conversation/message", "title": "Quote", "submenu": "quoteItems" },
            { "id": "stage", "place": "pane:git:changes/item", "title": "Stage", "handler": "stage" }
        ],
        "shell.viewer": [
            { "id": "image", "title": "Image", "icon": "image",
              "match": { "mime": ["image/*"], "glob": ["**/*.svg"] }, "view": "views/image.js" }
        ],
        "shell.search": [
            { "id": "files", "title": "Files", "icon": "file", "handler": "search" }
        ],
        "shell.link": [{ "scheme": "file", "handler": "resolveLinks", "preview": "previewLink" }]
    })
}

/// An edit of the contributions that must be refused.
pub(super) type Edit = Box<dyn FnOnce(&mut Value)>;

pub(super) fn read(v: Value) -> Result<(Contributions, Vec<String>), String> {
    let map: BTreeMap<String, Vec<Value>> = serde_json::from_value(v).unwrap();
    let mut warnings = Vec::new();
    parse(map, &mut warnings).map(|c| (c, warnings))
}

pub(super) fn refused(edit: impl FnOnce(&mut Value)) -> String {
    let mut v = files_like();
    edit(&mut v);
    match read(v) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal"),
    }
}

#[test]
fn every_slot_files_needs_is_typed() {
    let (c, warnings) = read(files_like()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(c.other.is_empty(), "{:?}", c.other.keys());
    assert_eq!(c.panes[1].badge.as_ref().unwrap().handler, "changesBadge");
    assert_eq!(c.commands[0].keys.0, ["Mod+P"]);
    assert_eq!(c.commands[1].link.as_deref(), Some("/w/dev/files?search="));
    assert!(c.menus[1].danger);
    let ctx = c.menus[1].when.as_ref().unwrap().context.as_ref().unwrap();
    assert_eq!(ctx["dir"], ContextFact::Flag(false));
    assert_eq!(ctx["path"], ContextFact::Glob("**/*".into()));
    assert_eq!(c.viewers[0].matches.mime, ["image/*"]);
    assert_eq!(c.search[0].handler, "search");
    assert_eq!(c.links[0].preview.as_deref(), Some("previewLink"));
}

#[test]
fn a_copy_item_names_a_fact_and_does_nothing_else() {
    let mut v = files_like();
    v["shell.menu"].as_array_mut().unwrap().push(json!({
        "id": "copy-path", "place": "files.tree-row", "title": "Copy path",
        "copy": { "fact": "path", "absolute": true }
    }));
    let (c, _) = read(v.clone()).unwrap();
    let copy = c.menus.last().unwrap().copy.as_ref().unwrap();
    assert_eq!((copy.fact.as_str(), copy.absolute), ("path", true));
    assert!(!c.handlers().contains(&"copy-path"));
    let served = serde_json::to_value(c.menus.last().unwrap()).unwrap();
    assert_eq!(served["copy"], json!({ "fact": "path", "absolute": true }));
    let both = refused(|v| {
        v["shell.menu"][1]["copy"] = json!({ "fact": "path" });
    });
    assert!(both.contains("exactly one"), "{both}");
    for bad in [
        json!({ "fact": "" }),
        json!({ "fact": "a b" }),
        json!({ "fact": "path", "as": "x" }),
    ] {
        let mut v = files_like();
        v["shell.menu"].as_array_mut().unwrap().push(json!({
            "id": "copy", "place": "files.tree-row", "title": "Copy", "copy": bad
        }));
        assert!(read(v).is_err(), "{bad}");
    }
}

#[test]
fn a_conversations_own_menu_takes_handler_command_and_copy_items_only() {
    let item = |action: &Value| {
        let mut m = json!({ "id": "see-diff", "place": "conversation/item", "title": "See diff" });
        let fields = action.as_object().cloned().unwrap();
        m.as_object_mut().unwrap().extend(fields);
        m
    };
    for ok in [
        json!({ "handler": "seeDiff" }),
        json!({ "command": "quick-open" }),
        json!({ "copy": { "fact": "folder", "absolute": true } }),
        json!({ "copy": { "fact": "workPlace" } }),
    ] {
        let mut v = files_like();
        v["shell.menu"].as_array_mut().unwrap().push(item(&ok));
        let (c, _) = read(v).unwrap_or_else(|e| panic!("{ok}: {e}"));
        assert_eq!(c.menus.last().unwrap().place, "conversation/item");
    }
    for bad in [
        json!({ "submenu": "core:viewers" }),
        json!({ "submenu": "diffItems" }),
        json!({ "prepared": { "prompt": "Review {conversation}" } }),
    ] {
        let e = refused(|v| v["shell.menu"].as_array_mut().unwrap().push(item(&bad)));
        assert!(
            e.contains("takes only `handler`, `command` and `copy`"),
            "{bad}: {e}"
        );
    }
    // The refusal of an unknown place names the new one among the forms.
    let unknown = refused(|v| v["shell.menu"][0]["place"] = json!("conversation/items"));
    assert!(unknown.contains("conversation/item,"), "{unknown}");
}

#[test]
fn views_and_handlers_include_the_new_slots() {
    let (c, _) = read(files_like()).unwrap();
    let views = c.views();
    for v in ["views/explorer.js", "views/changes.js", "views/image.js"] {
        assert!(views.contains(v), "{v}");
    }
    let handlers = c.handlers();
    for h in [
        "changesBadge",
        "quickOpen",
        "delete",
        "quoteItems",
        "search",
        "resolveLinks",
        "previewLink",
    ] {
        assert!(handlers.contains(&h), "{h}");
    }
    assert!(!handlers.contains(&"core:viewers"));
    let named = c.named();
    assert_eq!(named[5], ("shell.link", vec!["file".to_owned()]));
}

#[test]
fn served_as_written_in_camel_case() {
    let (c, _) = read(files_like()).unwrap();
    let viewer = serde_json::to_value(&c.viewers[0]).unwrap();
    assert_eq!(viewer["match"]["glob"], json!(["**/*.svg"]));
    let command = serde_json::to_value(&c.commands[1]).unwrap();
    assert_eq!(command["keys"], json!(["Ctrl+Shift+F"]));
    let pane = serde_json::to_value(&c.panes[1]).unwrap();
    assert_eq!(pane["when"]["workspaceHas"], json!([".git/"]));
}

#[test]
fn unknown_keys_are_refused_in_every_new_slot() {
    for slot in [
        "shell.pane",
        "shell.command",
        "shell.menu",
        "shell.viewer",
        "shell.search",
        "shell.link",
    ] {
        let e = refused(|v| v[slot][0]["colour"] = json!("teal"));
        assert!(e.contains("colour"), "{slot}: {e}");
    }
}

#[test]
fn a_reserved_key_is_dropped_with_a_warning() {
    let mut v = files_like();
    v["shell.command"][0]["keys"] = json!(["Mod+K", "Mod+P"]);
    let (c, warnings) = read(v).unwrap();
    assert_eq!(c.commands[0].keys.0, ["Mod+P"]);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("Mod+K"), "{warnings:?}");
}

#[test]
fn bad_entries_are_refused() {
    let cases: Vec<(&str, Edit)> = vec![
        (
            "bar",
            Box::new(|v| v["shell.pane"][0]["bar"] = json!("left")),
        ),
        (
            "title",
            Box::new(|v| v["shell.pane"][0]["title"] = json!(" ")),
        ),
        (
            "exactly one of `handler`, `link` and `event`",
            Box::new(|v| v["shell.command"][0]["link"] = json!("/w/x")),
        ),
        (
            "Hyper",
            Box::new(|v| v["shell.command"][0]["keys"] = json!("Hyper+P")),
        ),
        (
            "scope",
            Box::new(|v| v["shell.command"][0]["scope"] = json!("Explorer")),
        ),
        (
            "place",
            Box::new(|v| v["shell.menu"][0]["place"] = json!("tree-row")),
        ),
        (
            "exactly one",
            Box::new(|v| v["shell.menu"][1]["command"] = json!("rename")),
        ),
        (
            "needs a `title`",
            Box::new(|v| {
                v["shell.menu"][1].as_object_mut().unwrap().remove("title");
            }),
        ),
        (
            "not a `shell.command`",
            Box::new(|v| v["shell.menu"][0]["command"] = json!("nope")),
        ),
        (
            "match",
            Box::new(|v| v["shell.viewer"][0]["match"] = json!({})),
        ),
        (
            "mime",
            Box::new(|v| v["shell.viewer"][0]["match"]["mime"] = json!(["Image"])),
        ),
        (
            "handler",
            Box::new(|v| v["shell.search"][0]["handler"] = json!("tools/call")),
        ),
        (
            "reserved",
            Box::new(|v| v["shell.link"][0]["scheme"] = json!("conversation")),
        ),
        (
            "scheme",
            Box::new(|v| v["shell.link"][0]["scheme"] = json!("file:")),
        ),
        (
            "twice",
            Box::new(|v| {
                let l = v["shell.link"][0].clone();
                v["shell.link"] = json!([l.clone(), l]);
            }),
        ),
    ];
    for (needle, edit) in cases {
        let e = refused(edit);
        assert!(e.contains(needle), "{needle}: {e}");
    }
}

#[test]
fn when_is_checked() {
    let context = refused(|v| v["shell.search"][0]["when"] = json!({ "context": { "dir": true } }));
    assert!(context.contains("shell.menu"), "{context}");
    let outside = refused(|v| v["shell.pane"][1]["when"] = json!({ "workspaceHas": ["../x"] }));
    assert!(outside.contains("relative"), "{outside}");
    let empty = refused(|v| v["shell.pane"][1]["when"] = json!({ "workspaceHas": [] }));
    assert!(empty.contains("empty"), "{empty}");
    let nothing = refused(|v| v["shell.command"][0]["when"] = json!({}));
    assert!(nothing.contains("empty"), "{nothing}");
}

#[test]
fn working_folder_is_typed_and_a_plugin_fills_it_once() {
    let mut v = files_like();
    v["conversation.workingFolder"] = json!([{ "handler": "wf" }]);
    let (c, _) = read(v).unwrap();
    assert!(c.other.is_empty(), "{:?}", c.other.keys());
    assert_eq!(c.working_folder[0].handler, "wf");
    // A plugin that fills it needs a backend, and the slot is named for the add card.
    assert!(c.handlers().contains(&"wf"));
    assert!(
        c.named()
            .iter()
            .any(|(slot, ids)| *slot == "conversation.workingFolder" && ids == &["wf"])
    );
    let wire = serde_json::to_value(&c.working_folder[0]).unwrap();
    assert_eq!(wire, json!({ "handler": "wf" }));

    let twice = refused(|v| {
        v["conversation.workingFolder"] = json!([{ "handler": "a" }, { "handler": "b" }]);
    });
    assert!(twice.contains("once"), "{twice}");
    let unknown_key = refused(|v| {
        v["conversation.workingFolder"] = json!([{ "handler": "a", "colour": "teal" }]);
    });
    assert!(unknown_key.contains("colour"), "{unknown_key}");
    let no_handler = refused(|v| v["conversation.workingFolder"] = json!([{}]));
    assert!(no_handler.contains("handler"), "{no_handler}");
    let bad_handler = refused(|v| {
        v["conversation.workingFolder"] = json!([{ "handler": "tools/call" }]);
    });
    assert!(bad_handler.contains("handler"), "{bad_handler}");
    let unknown = refused(|v| v["shell.sidebar"] = json!([{}]));
    assert!(unknown.contains("unknown core slot"), "{unknown}");
    // `shell.widget` is typed now, not kept.
    let (c, _) =
        read(json!({ "shell.widget": [{ "id": "w", "view": "w.js", "props": {} }] })).unwrap();
    assert!(c.other.is_empty());
}

#[test]
fn working_folder_end_actions_are_read_strictly() {
    let mut v = files_like();
    v["conversation.workingFolder"] = json!([{ "handler": "worktree", "end": [
        { "id": "discard", "title": "End and discard", "danger": true, "icon": "trash-2" },
        { "id": "merge", "title": "End and merge into the current branch" },
    ] }]);
    let (c, _) = read(v).unwrap();
    let end = &c.working_folder[0].end;
    assert_eq!(end.len(), 2);
    assert!(end[0].danger && !end[1].danger);
    assert_eq!(end[0].icon.as_deref(), Some("trash-2"));
    let wire = serde_json::to_value(&c.working_folder[0]).unwrap();
    assert_eq!(
        wire["end"][1],
        json!({ "id": "merge", "title": "End and merge into the current branch" })
    );

    let with = |end: Value| {
        refused(move |v| {
            v["conversation.workingFolder"] = json!([{ "handler": "wt", "end": end }]);
        })
    };
    let a = |id: &str| json!({ "id": id, "title": "End" });
    let six = with(json!([a("a"), a("b"), a("c"), a("d"), a("e"), a("f")]));
    assert!(six.contains("at most 5"), "{six}");
    for bad in ["Merge", "1st", "-a", "a_b", "", &"a".repeat(33)] {
        let e = with(json!([a(bad)]));
        assert!(e.contains("action id"), "{bad:?}: {e}");
    }
    assert!(with(json!([a("a"), a("a")])).contains("twice"));
    let padded = format!("{}x", " ".repeat(100));
    for title in [
        "",
        "  ",
        "two\nlines",
        "\nClean\r\n",
        &padded,
        &"x".repeat(41),
    ] {
        let e = with(json!([{ "id": "a", "title": title }]));
        assert!(e.contains("one line"), "{title:?}: {e}");
    }
    let icon = with(json!([{ "id": "a", "title": "End", "icon": "Not An Icon!" }]));
    assert!(icon.contains("end:"), "{icon}");
    let unknown = with(json!([{ "id": "a", "title": "End", "colour": "red" }]));
    assert!(unknown.contains("colour"), "{unknown}");
    for title in ["", "two\nlines", "\nClean\r\n", &padded, &"x".repeat(41)] {
        let e = with(json!([{ "id": "a", "title": "End", "safeTitle": title }]));
        assert!(
            e.contains("safeTitle") && e.contains("one line"),
            "{title:?}: {e}"
        );
    }
    let lone = with(json!([{ "id": "a", "title": "End", "safeIcon": "brush" }]));
    assert!(lone.contains("no safeTitle"), "{lone}");
    let safe_icon = with(json!([
        { "id": "a", "title": "End", "safeTitle": "Clean", "safeIcon": "Not An Icon!" }
    ]));
    assert!(safe_icon.contains("end:"), "{safe_icon}");
    // A safe title and icon are read and served back as given.
    let mut v = files_like();
    let safe = json!({ "id": "discard", "title": "End and discard", "danger": true,
        "safeTitle": "End and clean up", "safeIcon": "brush" });
    v["conversation.workingFolder"] = json!([{ "handler": "wt", "end": [safe.clone()] }]);
    let (c, _) = read(v).unwrap();
    let end = &c.working_folder[0].end[0];
    assert_eq!(end.safe_title.as_deref(), Some("End and clean up"));
    assert_eq!(end.safe_icon.as_deref(), Some("brush"));
    assert_eq!(serde_json::to_value(end).unwrap(), safe);
    // The longest id and title pass.
    let mut v = files_like();
    let id = format!("a{}", "-".repeat(31));
    v["conversation.workingFolder"] =
        json!([{ "handler": "wt", "end": [{ "id": id, "title": "x".repeat(40) }] }]);
    assert!(read(v).is_ok());
}

#[test]
fn an_end_action_may_run_at_once_and_says_so_only_when_it_does() {
    let mut v = files_like();
    let now = json!({ "id": "discard", "title": "End and discard", "immediate": true });
    let asked = json!({ "id": "merge", "title": "End and merge", "immediate": false });
    v["conversation.workingFolder"] = json!([{ "handler": "wt", "end": [now.clone(), asked] }]);
    let (c, _) = read(v).unwrap();
    let end = &c.working_folder[0].end;
    assert!(end[0].immediate && !end[1].immediate);
    assert_eq!(serde_json::to_value(&end[0]).unwrap(), now);
    // False is the default, left off the wire.
    let merge = serde_json::to_value(&end[1]).unwrap();
    assert_eq!(merge, json!({ "id": "merge", "title": "End and merge" }));
    let not_bool = refused(|v| {
        v["conversation.workingFolder"] = json!([{ "handler": "wt", "end": [{ "id": "a", "title": "End", "immediate": "yes" }] }]);
    });
    assert!(
        not_bool.contains("immediate") || not_bool.contains("boolean"),
        "{not_bool}"
    );
}
