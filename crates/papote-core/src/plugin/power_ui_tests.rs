//! A power plugin's reach into Papote's interface: page views, `ui` and `frames` refused for
//! any other plugin and read for a power one, what the add card and an update's review say of
//! them, and how they serialize for the shell.

use super::*;
use crate::plugin::auto_update::{LeftForThePerson, left_for_the_person};
use crate::plugin::install_plan::{InstallKind, InstallPlan, PermissionDiff};
use crate::plugin::install_powers::PowerChanges;
use crate::plugin::manifest::{Manifest, ManifestError, parse};
use serde_json::{Value, json};

/// A plugin of views only, `power` as given, with `extra` merged at the top level.
fn manifest(power: bool, extra: Value) -> Result<Manifest, ManifestError> {
    let mut m = json!({ "id": "board", "name": "Board", "version": "1.0.0", "api": 1,
        "power": power });
    if let (Some(m), Value::Object(extra)) = (m.as_object_mut(), extra) {
        m.extend(extra);
    }
    parse(&m.to_string())
}

fn refused(power: bool, extra: Value) -> String {
    match manifest(power, extra) {
        Err(ManifestError::Invalid(why)) => why,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

/// The design's example `ui`.
fn example_ui() -> Value {
    json!({
        "module": "ui/start.js",
        "replace": [
            { "target": "shell.statusBar", "view": "ui/bar.js", "mode": "wrap" },
            { "target": "ui-chart", "view": "ui/chart.js" }
        ],
        "inject": [{ "id": "clock", "place": "header.end", "view": "ui/clock.js", "shadow": false }],
        "styles": ["ui/theme.css"],
        "hooks": { "navigation": "write", "tabs": "read", "conversations": "read",
            "workspaces": "read", "theme": "write", "commands": "write" }
    })
}

fn page_tab() -> Value {
    json!({ "contribute": { "shell.tab": [
        { "id": "main", "title": "Main", "view": "views/main.js" },
        { "id": "board", "title": "Board", "view": "views/board.js", "runtime": "page",
          "shadow": false }
    ] } })
}

#[test]
fn a_plugin_that_is_not_a_power_plugin_has_no_page_view() {
    assert_eq!(
        refused(false, page_tab()),
        "contribute[\"shell.tab\"][1]: \"runtime\": \"page\" runs in Papote's window with every \
         web API, so only a power plugin may have one: add \"power\": true"
    );
    // Every slot that names a view, and an entry lent to another plugin's slot.
    for (slot, entry) in [
        (
            "shell.status",
            json!({ "id": "s", "view": "v.js", "runtime": "page" }),
        ),
        (
            "conversation.card",
            json!({ "kind": "k", "view": "v.js", "runtime": "page" }),
        ),
        (
            "shell.pane",
            json!({ "id": "p", "title": "P", "bar": "right", "view": "v.js",
            "runtime": "page" }),
        ),
        (
            "shell.viewer",
            json!({ "id": "v", "title": "V", "match": { "glob": ["*.x"] },
            "view": "v.js", "runtime": "page" }),
        ),
        (
            "shell.widget",
            json!({ "id": "w", "view": "v.js", "props": {}, "runtime": "page" }),
        ),
        (
            "dashboard.panel",
            json!({ "id": "d", "view": "v.js", "runtime": "page" }),
        ),
    ] {
        let why = refused(false, json!({ "contribute": { slot: [entry] } }));
        assert!(
            why.starts_with(&format!("contribute[{slot:?}][0]: \"runtime\": \"page\"")),
            "{slot}: {why}"
        );
        assert!(why.ends_with("add \"power\": true"), "{why}");
    }
    // A worker view, said or not, is anyone's.
    let worker = json!({ "contribute": { "shell.tab": [
        { "id": "main", "title": "Main", "view": "views/main.js", "runtime": "worker" }
    ] } });
    assert!(manifest(false, worker).is_ok());
}

#[test]
fn shadow_is_for_a_page_view_only_and_a_handler_has_no_runtime() {
    let no_page = json!({ "contribute": { "shell.tab": [
        { "id": "main", "title": "Main", "view": "views/main.js", "shadow": false }
    ] } });
    for power in [false, true] {
        assert_eq!(
            refused(power, no_page.clone()),
            "contribute[\"shell.tab\"][0]: \"shadow\" is for a \"runtime\": \"page\" view"
        );
    }
    let handler = json!({ "backend": { "kind": "wasm", "component": "b.wasm" },
        "contribute": { "shell.status": [{ "id": "s", "handler": "status", "runtime": "page" }] } });
    assert!(refused(true, handler).contains("`runtime` needs a `view`, not a `handler`"));
    // A lent entry: each of its type, and `shadow: false` for a page view only.
    for (entry, why) in [
        (
            json!({ "id": "d", "view": "v.js", "runtime": "iframe" }),
            "`runtime` must be",
        ),
        (
            json!({ "id": "d", "view": "v.js", "runtime": "page", "shadow": "no" }),
            "`shadow` must",
        ),
        (
            json!({ "id": "d", "view": "v.js", "shadow": false }),
            "\"shadow\" is for",
        ),
        (
            json!({ "id": "d", "runtime": "page" }),
            "\"runtime\" is for an entry with a \"view\"",
        ),
    ] {
        let text = refused(
            true,
            json!({ "contribute": { "dashboard.panel": [entry] } }),
        );
        assert!(text.contains(why), "{text}");
    }
}

#[test]
fn ui_is_a_power_plugins_alone() {
    assert_eq!(
        refused(false, json!({ "ui": example_ui() })),
        "ui: changes Papote's own interface, so only a power plugin may have it: add \"power\": true"
    );
    // Even an empty one: the key itself asks for the power.
    assert!(refused(false, json!({ "ui": {} })).starts_with("ui: changes Papote's own interface"));
}

#[test]
fn a_power_plugin_has_page_views_ui_and_any_known_frame_feature() {
    let mut extra = page_tab();
    extra["ui"] = example_ui();
    extra["permissions"] = json!({ "embed": ["https://grafana.example.com"] });
    extra["frames"] = json!({ "https://grafana.example.com": { "allow": ["fullscreen", "camera"] },
        "https://cam.example.com": { "allow": ["microphone"] } });
    extra["contribute"]["dashboard.panel"] =
        json!([{ "view": "panels/p.js", "runtime": "page" }, { "id": "w", "view": "panels/w.js" }]);
    let m = manifest(true, extra).unwrap();
    let ui = m.ui.as_ref().unwrap();
    assert_eq!(ui.replace[0].mode, UiMode::Wrap);
    assert_eq!(ui.replace[1].mode, UiMode::Replace);
    assert!(ui.replace[0].shadow, "true by default");
    assert_eq!(ui.inject[0].place, UiPlace::HeaderEnd);
    assert!(!ui.inject[0].shadow);
    assert_eq!(ui.hooks[&UiHook::Theme], HookAccess::Write);
    assert_eq!(
        m.ui_files().into_iter().collect::<Vec<_>>(),
        [
            "ui/bar.js",
            "ui/chart.js",
            "ui/clock.js",
            "ui/start.js",
            "ui/theme.css"
        ]
    );
    assert_eq!(
        m.frames["https://grafana.example.com"].allow,
        ["fullscreen", "camera"]
    );
    // A lent entry without an id is named by its index.
    assert_eq!(
        m.contribute.page_views(),
        ["shell.tab:board", "dashboard.panel:0"]
    );
    assert_eq!(m.contribute.tabs[1].runtime, ViewRuntime::Page);
    assert!(!m.contribute.tabs[1].shadow);
}

#[test]
fn ui_entries_are_checked() {
    let with_ui = |edit: fn(&mut Value)| {
        let mut ui = example_ui();
        edit(&mut ui);
        refused(true, json!({ "ui": ui }))
    };
    let unknown = with_ui(|ui| ui["replace"][1]["target"] = json!("shell.nothing"));
    assert!(
        unknown.starts_with("ui.replace[1]: target \"shell.nothing\" is neither"),
        "{unknown}"
    );
    for bad in ["ui-", "ui-Chart", "chart", "ui-chart!"] {
        let mut ui = example_ui();
        ui["replace"][1]["target"] = json!(bad);
        assert!(manifest(true, json!({ "ui": ui })).is_err(), "{bad}");
    }
    let wrapped = with_ui(|ui| ui["replace"][1]["mode"] = json!("wrap"));
    assert!(wrapped.contains("is replaced, never wrapped"), "{wrapped}");
    let twice = with_ui(|ui| ui["replace"][1]["target"] = json!("shell.statusBar"));
    assert_eq!(
        twice,
        "ui.replace: target \"shell.statusBar\" appears twice"
    );
    let css = with_ui(|ui| ui["styles"] = json!(["ui/theme.js"]));
    assert_eq!(
        css,
        "ui.styles[0]: style \"ui/theme.js\" must be a .css file"
    );
    let module = with_ui(|ui| ui["module"] = json!("../start.js"));
    assert!(module.starts_with("ui.module: "), "{module}");
    let place = with_ui(|ui| ui["inject"][0]["id"] = json!("Clock Face"));
    assert!(place.starts_with("ui.inject[0]: "), "{place}");
    let many = with_ui(|ui| {
        ui["replace"] = Value::Array(
            (0..33)
                .map(|i| json!({ "target": format!("ui-c{i}"), "view": "ui/c.js" }))
                .collect(),
        )
    });
    assert_eq!(many, "ui.replace: at most 32 entries");
    // Unknown keys, places, hooks and accesses are refused by the reader.
    for edit in [
        json!({ "ui": { "remove": [] } }),
        json!({ "ui": { "inject": [{ "id": "a", "place": "footer", "view": "a.js" }] } }),
        json!({ "ui": { "hooks": { "files": "read" } } }),
        json!({ "ui": { "hooks": { "theme": "admin" } } }),
    ] {
        assert!(
            matches!(manifest(true, edit.clone()), Err(ManifestError::Syntax(_))),
            "{edit}"
        );
    }
}

#[test]
fn frames_beyond_embed_or_with_power_features_are_refused_for_other_plugins() {
    let frames = |embed: Value, frames: Value| {
        json!({ "permissions": { "embed": embed },
        "frames": frames })
    };
    assert_eq!(
        refused(
            false,
            frames(json!([]), json!({ "https://grafana.example.com": {} }))
        ),
        "frames: \"https://grafana.example.com\" is not granted by permissions.embed"
    );
    assert_eq!(
        refused(
            false,
            frames(
                json!(["https://grafana.example.com"]),
                json!({ "https://grafana.example.com": { "allow": ["fullscreen", "camera"] } })
            )
        ),
        "frames: \"https://grafana.example.com\": \"camera\" needs a power plugin"
    );
    // Granted exactly, or by a port wildcard; the plain features are anyone's.
    let ok = frames(
        json!(["http://localhost:*", "https://grafana.example.com"]),
        json!({ "http://localhost:3000": { "allow": ["clipboard-write", "fullscreen"] },
            "https://grafana.example.com": {} }),
    );
    assert!(manifest(false, ok).is_ok());
    // An unknown feature, or a key that is no origin, is refused for everyone.
    for power in [false, true] {
        let unknown = frames(
            json!(["https://a.example.com"]),
            json!({ "https://a.example.com": { "allow": ["teleport"] } }),
        );
        assert_eq!(
            refused(power, unknown),
            "frames: \"https://a.example.com\": \"teleport\" is not a known feature"
        );
        let not_origin = frames(json!([]), json!({ "ftp://a.example.com": {} }));
        assert!(refused(power, not_origin).contains("must be an origin"));
    }
    // A power plugin's frame needs no embed entry here (the shell still checks the grant's).
    let power = frames(
        json!([]),
        json!({ "https://a.example.com": { "allow": ["usb"] } }),
    );
    assert!(manifest(true, power).is_ok());
}

#[test]
fn embed_entries_cover_their_origin_and_a_wildcard_any_port() {
    assert!(embed_covers(
        "https://a.example.com",
        "https://a.example.com"
    ));
    assert!(embed_covers("http://localhost:*", "http://localhost:5173"));
    assert!(embed_covers("http://localhost:*", "http://localhost"));
    assert!(embed_covers("http://localhost:*", "http://localhost:*"));
    assert!(!embed_covers(
        "http://localhost:*",
        "https://localhost:5173"
    ));
    assert!(!embed_covers(
        "http://localhost:*",
        "http://localhost.evil.com"
    ));
    assert!(!embed_covers(
        "https://a.example.com",
        "https://a.example.com:8443"
    ));
    assert!(!embed_covers(
        "https://a.example.com",
        "https://b.example.com"
    ));
}

#[test]
fn ui_claims_say_what_the_plugin_changes() {
    let mut extra = page_tab();
    extra["ui"] = example_ui();
    extra["frames"] = json!({ "https://a.example.com": {} });
    let claims = manifest(true, extra).unwrap().ui_claims().unwrap();
    assert_eq!(
        claims,
        UiClaims {
            page_views: vec!["shell.tab:board".into()],
            replaces: vec!["shell.statusBar (wrap)".into(), "ui-chart (replace)".into()],
            injects: vec!["header.end".into()],
            styles: vec!["ui/theme.css".into()],
            hooks: vec![
                "navigation: write".into(),
                "tabs: read".into(),
                "conversations: read".into(),
                "workspaces: read".into(),
                "theme: write".into(),
                "commands: write".into(),
            ],
            frames: vec!["https://a.example.com".into()],
        }
    );
    let json = serde_json::to_value(&claims).unwrap();
    assert_eq!(json["pageViews"], json!(["shell.tab:board"]));
    // A plugin that claims nothing has no claims at all.
    assert_eq!(manifest(false, json!({})).unwrap().ui_claims(), None);
}

#[test]
fn entries_serialize_runtime_and_shadow_only_when_not_the_default() {
    let m = manifest(true, page_tab()).unwrap();
    let tabs = serde_json::to_value(&m.contribute.tabs).unwrap();
    assert!(tabs[0].get("runtime").is_none() && tabs[0].get("shadow").is_none());
    assert_eq!(tabs[1]["runtime"], "page");
    assert_eq!(tabs[1]["shadow"], false);
    let ui =
        serde_json::to_value(manifest(true, json!({ "ui": example_ui() })).unwrap().ui).unwrap();
    assert_eq!(
        ui["replace"][0],
        json!({ "target": "shell.statusBar", "view": "ui/bar.js",
        "mode": "wrap" })
    );
    assert_eq!(ui["inject"][0]["shadow"], false);
    assert_eq!(ui["hooks"]["navigation"], "write");
}

#[test]
fn new_claims_on_the_interface_are_powers_gained_and_left_for_the_person() {
    let old = manifest(
        true,
        json!({ "ui": { "replace": [{ "target": "shell.home", "view": "ui/home.js" }],
            "hooks": { "navigation": "read", "tabs": "write" } } }),
    )
    .unwrap();
    let mut extra = page_tab();
    extra["ui"] = json!({
        "replace": [{ "target": "shell.home", "view": "ui/home.js", "mode": "wrap" },
            { "target": "ui-chart", "view": "ui/chart.js" }],
        "inject": [{ "id": "clock", "place": "overlay", "view": "ui/clock.js" }],
        "styles": ["ui/theme.css"],
        "hooks": { "navigation": "write", "tabs": "read" }
    });
    extra["frames"] = json!({ "https://a.example.com": {} });
    let new = manifest(true, extra).unwrap();
    let gained = PowerChanges::between(&new, Some(&old));
    assert_eq!(
        gained.ui_added,
        [
            "page:shell.tab:board",
            "replace:ui-chart",
            "inject:overlay:clock",
            "style:ui/theme.css",
            // Read to write is gained; write to read is not.
            "hook:navigation:write",
            "frame:https://a.example.com",
        ]
    );
    assert_eq!(
        PowerChanges {
            ui_added: Vec::new(),
            ..gained.clone()
        },
        PowerChanges::default(),
        "nothing else is gained"
    );
    // Going back regains only the old version's write access to the tabs.
    assert_eq!(
        PowerChanges::between(&old, Some(&new)).ui_added,
        ["hook:tabs:write"]
    );
    assert!(PowerChanges::between(&new, Some(&new)).is_empty());

    let plan = InstallPlan {
        powers: gained,
        ..clean_update()
    };
    assert_eq!(
        left_for_the_person(&plan),
        Some(LeftForThePerson::GainsPowers)
    );
    assert_eq!(left_for_the_person(&clean_update()), None);
}

/// An update plan with nothing to ask about.
fn clean_update() -> InstallPlan {
    InstallPlan {
        plugin: crate::plugin::names::PluginId::parse("board").unwrap(),
        name: "Board".into(),
        version: "1.0.1".into(),
        kind: InstallKind::Update,
        replaces: Some("1.0.0".into()),
        checksum: "00".into(),
        permissions: PermissionDiff::default(),
        powers: PowerChanges::default(),
        conflicts: Vec::new(),
        shadowed_by_local: false,
        problems: Vec::new(),
    }
}
