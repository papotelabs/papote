//! The add plan says which roots a plugin could not start with where Papote runs and in the
//! workspace (`noFolder`), from the host's place; the add still compares grants only.

use super::tests::{dev, setup_with};
use crate::fakes::block_on;
use crate::plugin::PluginHost;
use crate::plugin::permissions::HostOs;
use crate::plugin::unusable::{HostHome, HostPlace, UnusableReason, UnusableRoot};
use serde_json::json;
use std::path::PathBuf;

fn home_plugin() -> serde_json::Value {
    json!({ "id": "homey", "name": "Homey", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "permissions": { "files": { "read": ["${home}", "${home}/.cargo"] } } })
}

fn desktop() -> HostPlace {
    let base = PathBuf::from(if cfg!(windows) { "C:/u" } else { "/u" });
    HostPlace {
        os: HostOs::current(),
        app_data: Some(base.join("benard").join("AppData").join("papote")),
        home: HostHome::At(base.join("benard")),
        workspace_has_folder: None,
    }
}

#[test]
fn the_plan_flags_a_home_around_the_app_data_and_the_add_still_goes_through() {
    let s = setup_with(vec![home_plugin()]);
    s.plugins.set_place(desktop());
    s.plugins.set_digest("homey", "ab12");
    let plan = block_on(s.gateway.add_plan(&dev(), "homey")).unwrap();
    assert_eq!(
        plan.plugins[0].unusable_here,
        [UnusableRoot {
            root: "${home}".into(),
            reason: UnusableReason::AppData,
        }]
    );
    // The card warns; adding is the person's choice, and the plugin fails at start, saying why.
    let mut shown = plan.clone();
    shown.plugins[0].unusable_here.clear();
    assert_eq!(
        block_on(s.gateway.add(&dev(), "homey", &shown)).unwrap(),
        ["homey"]
    );
}

#[test]
fn without_a_place_only_the_os_is_judged() {
    let s = setup_with(vec![home_plugin()]);
    let plan = block_on(s.gateway.add_plan(&dev(), "homey")).unwrap();
    assert!(plan.plugins[0].unusable_here.is_empty());
}

fn workspace_plugin(id: &str, kind: &str) -> serde_json::Value {
    let backend = if kind == "wasm" {
        json!({ "kind": "wasm", "component": "plugin.wasm" })
    } else {
        json!({ "kind": "native", "run": ["./run"] })
    };
    json!({ "id": id, "name": id, "version": "1.0.0", "api": 1, "backend": backend,
        "power": kind != "wasm",
        "permissions": { "files": { "read": ["${workspace}"], "write": ["${workspace}/out"] } } })
}

#[test]
fn the_plan_flags_workspace_roots_while_the_workspace_has_no_folder() {
    let s = setup_with(vec![
        workspace_plugin("boxed", "wasm"),
        workspace_plugin("free", "native"),
    ]);
    s.plugins.set_place(desktop());
    s.plugins.set_digest("boxed", "ab12");
    let flagged = |id: &str| {
        block_on(s.gateway.add_plan(&dev(), id)).unwrap().plugins[0]
            .unusable_here
            .clone()
    };
    let none = |root: &str| UnusableRoot {
        root: root.into(),
        reason: UnusableReason::NoFolder,
    };
    assert_eq!(
        flagged("boxed"),
        [none("${workspace}"), none("${workspace}/out")]
    );
    assert!(
        flagged("free").is_empty(),
        "a native plugin is not sandboxed"
    );

    // Once the host is told the folder, nothing is flagged; the add compares grants only.
    s.plugins
        .set_workspace_folder(&dev(), Some(PathBuf::from("/work/dev")));
    assert!(flagged("boxed").is_empty());
    let shown = block_on(s.gateway.add_plan(&dev(), "boxed")).unwrap();
    s.plugins.set_workspace_folder(&dev(), None);
    assert_eq!(
        block_on(s.gateway.add(&dev(), "boxed", &shown)).unwrap(),
        ["boxed"]
    );
}
