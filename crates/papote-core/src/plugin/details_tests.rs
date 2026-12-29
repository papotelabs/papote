//! The store page built from a manifest and the other plugins found.

use super::details::details;
use super::manifest::{Manifest, parse};
use super::unusable::{HostHome, HostPlace};
use serde_json::{Value, json};

fn manifest(v: Value) -> Manifest {
    match parse(&v.to_string()) {
        Ok(m) => m,
        Err(e) => panic!("{e}"),
    }
}

fn prettier() -> Manifest {
    manifest(json!({
        "id": "prettier", "name": "Prettier", "version": "3.1.0", "api": 1,
        "description": "Formats files.",
        "category": "Developer tools",
        "license": "MIT",
        "power": true,
        "backend": { "kind": "native", "run": ["./bin/prettier"] },
        "requires": { "files": ">=1.2.0 <2.0.0", "git": "^2.0.0", "lint": "~1.0.0", "odd": "latest" },
        "contribute": {
            "shell.tab": [{ "id": "log", "title": "Log", "view": "views/log.js" }],
            "conversation.card": [{ "kind": "diff", "view": "cards/diff.js" }],
            "shell.command": [{ "id": "format", "title": "Format", "handler": "format" }, { "id": "check", "title": "Check", "handler": "check" }],
            "files.save.transform": [{ "handler": "format", "priority": 50, "after": ["eslint"], "conflicts": ["biome", "Not An Id", "prettier"] }],
            "files.editor.gutter": [{ "view": "views/gutter.js" }]
        },
        "tools": ["format", "check"],
        "settings": { "width": { "type": "number" }, "tabs": { "type": "boolean" } },
        "offer": { "rules": { "kind": "many", "accepts": "data" } },
        "permissions": { "programs": { "always": ["node>=22"] }, "network": ["https://registry.npmjs.org"] }
    }))
}

fn other(id: &str, version: &str, requires: Value) -> Manifest {
    manifest(
        json!({ "id": id, "name": id.to_uppercase(), "version": version, "api": 1, "requires": requires }),
    )
}

#[test]
fn requires_says_what_is_installed_and_whether_it_fits() {
    let p = prettier();
    let files = other("files", "1.4.0", json!({}));
    let git = other("git", "1.9.0", json!({}));
    let d = details(&p, &[&p, &files, &git], Vec::new(), &HostPlace::os_only());
    let by_id = |id: &str| {
        d.requires
            .iter()
            .find(|r| r.plugin == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    let f = by_id("files");
    assert!(f.installed);
    assert_eq!(
        (f.version.as_deref(), f.satisfied),
        (Some("1.4.0"), Some(true))
    );
    assert_eq!(f.name.as_deref(), Some("FILES"));
    assert_eq!(f.range, ">=1.2.0 <2.0.0");
    assert_eq!(by_id("git").satisfied, Some(false));
    let lint = by_id("lint");
    assert!(!lint.installed);
    assert_eq!((lint.version.as_deref(), lint.satisfied), (None, None));
    let odd = by_id("odd");
    assert_eq!((odd.installed, odd.satisfied), (false, None));
    // (Besides the one that says this fixture writes its permissions as the older object.)
    let own: Vec<_> = d
        .warnings
        .iter()
        .filter(|w| !w.starts_with("permissions:"))
        .collect();
    assert_eq!(own.len(), 1, "{:?}", d.warnings);
}

#[test]
fn required_by_is_computed_from_the_others() {
    let p = prettier();
    let a = other("aaa", "1.0.0", json!({ "prettier": "^3.0.0" }));
    let b = other("bbb", "1.0.0", json!({ "files": "^1.0.0" }));
    let d = details(&p, &[&a, &p, &b], Vec::new(), &HostPlace::os_only());
    assert_eq!(d.required_by.len(), 1);
    assert_eq!(d.required_by[0].plugin, "aaa");
    assert_eq!(d.required_by[0].name, "AAA");
    assert_eq!(d.required_by[0].range, "^3.0.0");
    // A plugin that names itself is not its own dependent.
    let selfish = other("selfish", "1.0.0", json!({ "selfish": "*" }));
    assert!(
        details(&selfish, &[&selfish], Vec::new(), &HostPlace::os_only())
            .required_by
            .is_empty()
    );
}

#[test]
fn what_it_adds_is_counted_per_slot() {
    let p = prettier();
    let d = details(&p, &[&p], vec!["reviewer".into()], &HostPlace::os_only());
    let slots: Vec<(&str, u32, Vec<&str>)> = d
        .adds
        .slots
        .iter()
        .map(|s| {
            (
                s.slot.as_str(),
                s.count,
                s.names.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        slots,
        [
            ("conversation.card", 1, vec!["diff"]),
            ("files.editor.gutter", 1, vec![]),
            ("files.save.transform", 1, vec!["format"]),
            ("shell.command", 2, vec!["Format", "Check"]),
            ("shell.tab", 1, vec!["Log"]),
        ]
    );
    assert_eq!(d.adds.tools, ["format", "check"]);
    assert_eq!(d.adds.agents, ["reviewer"]);
    assert_eq!(d.adds.settings, 2);
    assert_eq!(d.adds.offers.len(), 1);
    assert_eq!(d.adds.offers[0].id, "prettier.rules");
    assert_eq!(d.adds.offers[0].kind.as_deref(), Some("many"));
    assert_eq!(d.adds.offers[0].accepts.as_deref(), Some("data"));
}

#[test]
fn what_it_adds_is_named_by_titles_else_ids() {
    let p = manifest(json!({
        "id": "watch", "name": "Watch", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "contribute": {
            "shell.status": [
                { "id": "cpu", "title": "CPU now", "handler": "cpu" },
                { "id": "usage", "handler": "usage" }
            ],
            "shell.command": [{ "id": "clear", "title": "Clear alerts", "handler": "clear" }],
            "shell.menu": [{ "id": "clear-item", "place": "watch.list", "command": "clear" }],
            "dashboard.panel": [
                { "id": "health", "title": "Health", "view": "panels/health.js" },
                { "id": "disk", "view": "panels/disk.js" }
            ]
        }
    }));
    let d = details(&p, &[&p], Vec::new(), &HostPlace::os_only());
    let names = |slot: &str| -> Vec<String> {
        d.adds
            .slots
            .iter()
            .find(|s| s.slot == slot)
            .map(|s| s.names.clone())
            .unwrap_or_else(|| panic!("{slot}: {:?}", d.adds.slots))
    };
    assert_eq!(
        names("shell.status"),
        ["CPU now", "usage"],
        "untitled: its id"
    );
    assert_eq!(names("shell.command"), ["Clear alerts"]);
    assert_eq!(
        names("shell.menu"),
        ["Clear alerts"],
        "a menu item without a title shows its command's"
    );
    assert_eq!(
        names("dashboard.panel"),
        ["Health", "disk"],
        "another plugin's slot: its title, else its id"
    );
}

#[test]
fn ordering_lists_only_contributions_that_order_themselves() {
    let p = prettier();
    let d = details(&p, &[&p], Vec::new(), &HostPlace::os_only());
    assert_eq!(d.ordering.len(), 1, "{:?}", d.ordering);
    let o = &d.ordering[0];
    assert_eq!(o.slot, "files.save.transform");
    assert_eq!(o.entry.as_deref(), Some("format"));
    assert_eq!(o.priority, Some(50));
    assert_eq!(o.after, ["eslint"]);
    assert!(o.before.is_empty());
    assert_eq!(
        o.conflicts,
        ["biome"],
        "a value that is not a plugin id is left out, and so is its own id"
    );
}

#[test]
fn the_page_carries_the_manifest_and_nothing_the_catalogue_owns() {
    let p = prettier();
    let d = details(&p, &[&p], Vec::new(), &HostPlace::os_only());
    assert_eq!((d.id.as_str(), d.api), ("prettier", 1));
    assert_eq!(d.category.as_deref(), Some("Developer tools"));
    assert_eq!(d.license.as_deref(), Some("MIT"));
    assert_eq!(d.permissions.programs.always, ["node>=22"]);
    let wire = serde_json::to_value(&d).unwrap_or_default();
    for key in ["signature", "origin", "source", "rating", "installs"] {
        assert!(wire.get(key).is_none(), "{key}");
    }
    assert!(wire.get("about").is_none(), "an absent key is left out");
    assert_eq!(wire["aboutImages"], json!([]));
}

#[test]
fn the_store_page_flags_roots_unusable_here_with_why() {
    use super::permissions::HostOs;
    let p = manifest(json!({
        "id": "tool", "name": "Tool", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "permissions": { "files": {
            "read": ["/opt/tool", "${workspace}", "${home}", "${home}/.cargo"],
            "write": ["C:/tools", "/opt/tool"]
        } }
    }));
    let base = std::path::PathBuf::from(if cfg!(windows) { "C:/u" } else { "/u" });
    let place = HostPlace {
        os: HostOs::current(),
        app_data: Some(base.join("benard").join("app")),
        home: HostHome::At(base.join("benard")),
        workspace_has_folder: None,
    };
    let d = details(&p, &[&p], Vec::new(), &place);
    // In the manifest's order, reads then writes: on Windows the Unix root is the first read,
    // elsewhere the Windows one is a write, after `${home}`.
    let home = json!({ "root": "${home}", "reason": "appData" });
    let expected = match HostOs::current() {
        HostOs::Windows => json!([{ "root": "/opt/tool", "reason": "os" }, home]),
        HostOs::Unix => json!([home, { "root": "C:/tools", "reason": "os" }]),
    };
    let value = serde_json::to_value(&d).unwrap();
    assert_eq!(value["unusableHere"], expected);
    assert_eq!(serde_json::to_value(&d.unusable_here).unwrap(), expected);
}

#[test]
fn the_store_page_carries_the_program_flags_and_the_backend() {
    let p = prettier();
    let d = details(&p, &[&p], Vec::new(), &HostPlace::os_only());
    let wire = serde_json::to_value(&d).unwrap_or_default();
    assert_eq!(
        wire["programFlags"],
        json!([{ "name": "node", "large": "any-code" }])
    );
    assert_eq!(wire["backend"], json!("native"));
    let bare = other("bare", "1.0.0", json!({}));
    let d = details(&bare, &[&bare], Vec::new(), &HostPlace::os_only());
    let wire = serde_json::to_value(&d).unwrap_or_default();
    assert_eq!(wire["programFlags"], json!([]));
    assert_eq!(wire["backend"], Value::Null, "no backend: null, not absent");
    assert!(wire.as_object().is_some_and(|o| o.contains_key("backend")));
}
