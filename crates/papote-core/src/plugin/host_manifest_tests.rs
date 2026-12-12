//! The Screenshot plugin's keys (wiki: Screenshot plugin, piece 1): `permissions.host`,
//! `shell.status` `area`, `shell.command` `event` and `global`; each valid and refused, and the
//! host list carried by the grant, the add card and the store page.

use super::added::{AddPlan, PluginGrant};
use super::contribute::StatusArea;
use super::details::details;
use super::host::{HostCapability, HostFlag};
use super::manifest::{Manifest, ManifestError, parse};
use super::unusable::HostPlace;
use super::view::StatusView;
use crate::propose::AddPluginData;
use crate::time::Timestamp;
use serde_json::{Value, json};

/// The Screenshot plugin's `host` list, every capability but `browser`.
const SCREENSHOT_HOST: [HostCapability; 4] = [
    HostCapability::CaptureWindow,
    HostCapability::CaptureScreen,
    HostCapability::ClipboardWrite,
    HostCapability::GlobalKey,
];

/// The manifest sketch of the wiki's Screenshot plugin page, as written there.
fn screenshot() -> Value {
    json!({
        "$schema": "https://papote.dev/schema/plugin/1.json",
        "id": "screenshot", "name": "Screenshot", "category": "Tools", "version": "1.0.0", "api": 1,
        "description": "Select an area of the window or the screen, draw on it and copy it to the clipboard.",
        "keywords": ["screenshot", "capture", "annotate"],
        "permissions": { "host": ["capture.window", "capture.screen", "clipboard.write", "globalKey"] },
        "contribute": {
            "shell.status": [{ "id": "camera", "title": "Screenshot", "icon": "camera", "area": "header", "view": "views/camera.js" }],
            "shell.command": [{ "id": "capture", "title": "Take a screenshot", "keys": "Alt+P", "global": true, "event": "capture" }]
        }
    })
}

fn with(edit: impl FnOnce(&mut Value)) -> Result<Manifest, ManifestError> {
    let mut v = screenshot();
    edit(&mut v);
    parse(&v.to_string())
}

fn refused(edit: impl FnOnce(&mut Value)) -> String {
    match with(edit) {
        Err(ManifestError::Invalid(t) | ManifestError::Syntax(t)) => t,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn the_wikis_sketch_loads_with_no_backend() {
    let m = with(|_| {}).unwrap();
    // Only the note that the sketch writes `permissions` as the older object.
    assert!(
        m.warnings.iter().all(|w| w.starts_with("permissions:")),
        "{:?}",
        m.warnings
    );
    assert!(m.backend.is_none());
    assert_eq!(m.category.as_deref(), Some("Tools"));
    assert_eq!(m.permissions.host, SCREENSHOT_HOST);
    assert_eq!(m.contribute.status[0].area, StatusArea::Header);
    let c = &m.contribute.commands[0];
    assert_eq!(c.event.as_deref(), Some("capture"));
    assert!(c.global && c.handler.is_none() && c.link.is_none());
    assert_eq!(c.keys.0, ["Alt+P"]);
    assert!(m.contribute.handlers().is_empty());
}

#[test]
fn host_values_are_strict() {
    let unknown =
        refused(|v| v["permissions"]["host"] = json!(["capture.screen", "clipboard.read"]));
    assert!(
        unknown.contains("unknown variant `clipboard.read`"),
        "{unknown}"
    );
    for bad in [json!("globalKey"), json!([1]), json!(["GlobalKey"])] {
        refused(|v| v["permissions"]["host"] = bad.clone());
    }
    let twice = refused(|v| v["permissions"]["host"] = json!(["globalKey", "globalKey"]));
    assert!(twice.contains("listed twice"), "{twice}");
    let none = with(|v| v["permissions"] = json!({})).err();
    assert!(none.is_some(), "the global command still needs globalKey");
}

#[test]
fn area_is_status_by_default_and_strict() {
    let m = with(|v| {
        v["contribute"]["shell.status"][0]
            .as_object_mut()
            .unwrap()
            .remove("area");
    })
    .unwrap();
    assert_eq!(m.contribute.status[0].area, StatusArea::Status);
    let view = serde_json::to_value(StatusView::from_entry(&m.contribute.status[0])).unwrap();
    assert_eq!(view["area"], "status");
    for bad in ["Header", "top", ""] {
        let fault = refused(|v| v["contribute"]["shell.status"][0]["area"] = json!(bad));
        assert!(fault.contains("variant"), "{bad}: {fault}");
    }
    let m = with(|v| v["contribute"]["shell.status"][0]["area"] = json!("workspace")).unwrap();
    assert_eq!(m.contribute.status[0].area, StatusArea::Workspace);
    let view = serde_json::to_value(StatusView::from_entry(&m.contribute.status[0])).unwrap();
    assert_eq!(view["area"], "workspace");
    // `side` is kept beside a header item, ignored by the shell.
    let m = with(|v| v["contribute"]["shell.status"][0]["side"] = json!("left")).unwrap();
    let view = serde_json::to_value(StatusView::from_entry(&m.contribute.status[0])).unwrap();
    assert_eq!(
        (view["area"].clone(), view["side"].clone()),
        (json!("header"), json!("left"))
    );
}

#[test]
fn a_command_has_exactly_one_of_handler_link_and_event() {
    let cmd = |v: &mut Value, extra: Value| {
        for (k, x) in extra.as_object().unwrap() {
            v["contribute"]["shell.command"][0][k] = x.clone();
        }
    };
    let backend = json!({ "kind": "native", "run": ["./bin/x"] });
    let with_handler = refused(|v| {
        v["power"] = json!(true);
        v["backend"] = backend.clone();
        cmd(v, json!({ "handler": "capture" }));
    });
    assert!(with_handler.contains("exactly one"), "{with_handler}");
    let with_link = refused(|v| cmd(v, json!({ "link": "/w/dev/x" })));
    assert!(with_link.contains("exactly one"), "{with_link}");
    let none = refused(|v| {
        v["contribute"]["shell.command"][0]
            .as_object_mut()
            .unwrap()
            .remove("event");
    });
    assert!(none.contains("exactly one"), "{none}");
    for bad in ["", "Capture", "a/b", "x y"] {
        let fault = refused(|v| cmd(v, json!({ "event": bad })));
        assert!(fault.contains("event"), "{bad}: {fault}");
    }
    let fault = refused(|v| cmd(v, json!({ "event": 1 })));
    assert!(fault.contains("shell.command"), "{fault}");
}

#[test]
fn a_copy_menu_item_needs_the_clipboard_grant() {
    let item = json!([{ "id": "copy-name", "place": "screenshot.shot", "title": "Copy name", "copy": { "fact": "name" } }]);
    let m = with(|v| v["contribute"]["shell.menu"] = item.clone()).unwrap();
    assert_eq!(m.contribute.menus[0].copy.as_ref().unwrap().fact, "name");
    let fault = refused(|v| {
        v["contribute"]["shell.menu"] = item.clone();
        v["permissions"]["host"] = json!(["capture.window", "globalKey"]);
    });
    assert!(fault.contains("clipboard.write"), "{fault}");
}

#[test]
fn global_needs_keys_and_the_global_key_grant() {
    let no_grant = refused(|v| v["permissions"]["host"] = json!(["capture.window"]));
    assert!(no_grant.contains("globalKey"), "{no_grant}");
    let cleared =
        |keys: Value| refused(move |v| v["contribute"]["shell.command"][0]["keys"] = keys);
    assert!(cleared(json!([])).contains("`global` needs `keys`"));
    // A reserved key is dropped, which leaves a global command with none.
    assert!(cleared(json!("Mod+K")).contains("`global` needs `keys`"));
    let fault = refused(|v| v["contribute"]["shell.command"][0]["global"] = json!("yes"));
    assert!(fault.contains("shell.command"), "{fault}");
    // Without `global`, keys and globalKey are optional.
    let m = with(|v| {
        v["permissions"] = json!({});
        let c = v["contribute"]["shell.command"][0].as_object_mut().unwrap();
        c.remove("global");
        c.remove("keys");
    })
    .unwrap();
    assert!(!m.contribute.commands[0].global);
    let served = serde_json::to_value(&m.contribute.commands[0]).unwrap();
    assert_eq!(served["global"], false);
    assert_eq!(served["event"], "capture");
}

#[test]
fn the_grant_records_the_host_list_and_old_grants_read_as_none() {
    let m = with(|_| {}).unwrap();
    let grant = PluginGrant::of(&m, Timestamp(0));
    assert_eq!(grant.permissions.host, SCREENSHOT_HOST);
    let mut stored = serde_json::to_value(&grant).unwrap();
    assert_eq!(
        stored["permissions"]["host"],
        json!([
            "capture.window",
            "capture.screen",
            "clipboard.write",
            "globalKey"
        ])
    );
    stored["permissions"]
        .as_object_mut()
        .unwrap()
        .remove("host");
    let old: PluginGrant = serde_json::from_value(stored).unwrap();
    assert!(old.permissions.host.is_empty());
}

#[test]
fn the_add_card_flags_screen_and_global_key_as_large() {
    let m = with(|_| {}).unwrap();
    let card = AddPluginData::of(
        &[&m],
        "To take screenshots.",
        &HostPlace::os_only(),
        &crate::permission_items::RiskSizes::shipped(),
    )
    .unwrap();
    let large: Vec<(HostCapability, bool)> = card
        .host_flags
        .iter()
        .map(|f| (f.capability, f.large))
        .collect();
    assert_eq!(
        large,
        [
            (HostCapability::CaptureWindow, false),
            (HostCapability::CaptureScreen, true),
            (HostCapability::ClipboardWrite, false),
            (HostCapability::GlobalKey, true),
        ]
    );
    let json = serde_json::to_value(&card).unwrap();
    assert_eq!(
        json["hostFlags"][3],
        json!({ "capability": "globalKey", "large": true })
    );
    // Derived: a plan sent back without the flags grants the same; a changed host list does not.
    let shown = card.shown_plan();
    let mut bare = shown.clone();
    bare.plugins[0].host_flags.clear();
    assert!(shown.same_grants(&bare));
    let mut narrower = shown.clone();
    narrower.plugins[0].permissions.host.pop();
    assert!(!shown.same_grants(&narrower));
    assert_eq!(
        AddPlan::of(&[&m], &HostPlace::os_only()).plugins[0].host_flags,
        card.host_flags
    );
    // A card written before the field existed reads as none.
    let mut old = json;
    old.as_object_mut().unwrap().remove("hostFlags");
    let old: AddPluginData = serde_json::from_value(old).unwrap();
    assert!(old.host_flags.is_empty());
}

#[test]
fn the_store_page_has_the_same_flags() {
    let m = with(|_| {}).unwrap();
    let page = details(&m, &[&m], Vec::new(), &HostPlace::os_only());
    assert_eq!(
        page.host_flags[1],
        HostFlag {
            capability: HostCapability::CaptureScreen,
            large: true
        }
    );
}

#[test]
fn the_add_card_flags_the_browser_grant_as_large() {
    // The Browser plugin's grant (wiki: Browser plugin, Manifest sketch; piece 7).
    let m = with(|v| {
        v["permissions"] = json!({ "host": ["browser"] });
        v.as_object_mut().unwrap().remove("contribute");
    })
    .unwrap();
    assert_eq!(m.permissions.host, [HostCapability::Browser]);
    let card = AddPluginData::of(
        &[&m],
        "To test pages.",
        &HostPlace::os_only(),
        &crate::permission_items::RiskSizes::shipped(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&card).unwrap()["hostFlags"],
        json!([{ "capability": "browser", "large": true }])
    );
    let page = details(&m, &[&m], Vec::new(), &HostPlace::os_only());
    assert_eq!(page.host_flags, card.host_flags);
    let grant = PluginGrant::of(&m, Timestamp(0));
    assert_eq!(
        serde_json::to_value(&grant).unwrap()["permissions"]["host"],
        json!(["browser"])
    );
}
