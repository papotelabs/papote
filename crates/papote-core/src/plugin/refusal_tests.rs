//! The refusal data on the wire: each rule's shape, as the shell's generated types read it.

use super::added::Found;
use super::manifest::parse;
use super::refusal::*;
use serde_json::json;

fn git_found() -> Found {
    let git = json!({ "id": "git", "name": "Git", "version": "1.4.0", "api": 1 });
    Found {
        valid: vec![parse(&git.to_string()).unwrap()],
        refused: Default::default(),
    }
}

#[test]
fn a_plugin_is_named_when_found_and_only_then() {
    let f = git_found();
    assert_eq!(
        serde_json::to_value(PluginRef::of(&f, "git")).unwrap(),
        json!({ "id": "git", "name": "Git" })
    );
    assert_eq!(
        serde_json::to_value(PluginRef::of(&f, "nowhere")).unwrap(),
        json!({ "id": "nowhere" })
    );
}

#[test]
fn each_rule_has_its_shape() {
    let f = git_found();
    let r = |id: &str| PluginRef::of(&f, id);
    let cases = [
        (
            ChangeRefusal::AlreadyAdded(r("git")),
            json!({ "reason": "already-added", "plugin": { "id": "git", "name": "Git" },
                    "plugins": [] }),
        ),
        (
            ChangeRefusal::Requirement(Box::new(UnmetRequirement {
                plugin: r("app"),
                requires: r("git"),
                range: "^2.0.0".into(),
                fault: RequirementFault::WrongVersion {
                    found: "1.4.0".into(),
                    wanted: "^2.0.0".into(),
                },
            })),
            json!({ "reason": "requirement", "plugin": { "id": "app" },
                    "requires": { "id": "git", "name": "Git" }, "range": "^2.0.0",
                    "cause": { "kind": "wrong-version", "found": "1.4.0", "wanted": "^2.0.0" },
                    "plugins": ["git"] }),
        ),
        (
            ChangeRefusal::Requirement(Box::new(UnmetRequirement {
                plugin: r("app"),
                requires: r("lost"),
                range: "*".into(),
                fault: RequirementFault::Missing,
            })),
            json!({ "reason": "requirement", "plugin": { "id": "app" },
                    "requires": { "id": "lost" }, "range": "*",
                    "cause": { "kind": "missing" }, "plugins": ["lost"] }),
        ),
        (
            ChangeRefusal::Requirement(Box::new(UnmetRequirement {
                plugin: r("app"),
                requires: r("git"),
                range: "about two".into(),
                fault: RequirementFault::UnreadableRange,
            })),
            json!({ "reason": "requirement", "plugin": { "id": "app" },
                    "requires": { "id": "git", "name": "Git" }, "range": "about two",
                    "cause": { "kind": "unreadable-range" }, "plugins": ["git"] }),
        ),
        (
            ChangeRefusal::Conflict {
                plugin: r("fmt"),
                with: r("git"),
            },
            json!({ "reason": "conflict", "plugin": { "id": "fmt" },
                    "with": { "id": "git", "name": "Git" }, "plugins": ["fmt", "git"] }),
        ),
        (
            ChangeRefusal::Changed(r("git")),
            json!({ "reason": "changed", "plugin": { "id": "git", "name": "Git" },
                    "plugins": [] }),
        ),
        (
            ChangeRefusal::RequiredBy {
                plugin: r("git"),
                by: vec![r("app"), r("fmt")],
            },
            json!({ "reason": "required-by", "plugin": { "id": "git", "name": "Git" },
                    "by": [{ "id": "app" }, { "id": "fmt" }], "plugins": ["app", "fmt"] }),
        ),
    ];
    for (refusal, wire) in cases {
        let data = refusal.data();
        let text = serde_json::to_value(&data).unwrap();
        assert_eq!(text, wire, "{refusal}");
        assert_eq!(text["reason"], refusal.reason());
        let back: ChangeRefusalData = serde_json::from_value(text).unwrap();
        assert_eq!(back, data);
    }
}

#[test]
fn messages_name_plugins_by_id() {
    let f = git_found();
    let refusal = ChangeRefusal::Requirement(Box::new(UnmetRequirement {
        plugin: PluginRef::of(&f, "app"),
        requires: PluginRef::of(&f, "git"),
        range: "^2.0.0".into(),
        fault: RequirementFault::WrongVersion {
            found: "1.4.0".into(),
            wanted: "^2.0.0".into(),
        },
    }));
    assert_eq!(
        refusal.to_string(),
        "app requires git ^2.0.0, but version 1.4.0 is found, outside ^2.0.0"
    );
}
