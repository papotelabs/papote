//! The backend kind and the component hash in grants: recorded when a plugin is added (a
//! wasm plugin whose component cannot be read is not added), and read as they are at start.

use super::tests::{dev, setup_with};
use super::*;
use crate::fakes::block_on;
use crate::plugin::manifest::BackendKind;
use serde_json::json;

fn wasm() -> serde_json::Value {
    json!({ "id": "boxed", "name": "Boxed", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "backend.wasm" } })
}

fn native() -> serde_json::Value {
    json!({ "id": "free", "name": "Free", "version": "1.0.0", "api": 1, "power": true,
        "backend": { "kind": "native", "run": ["node", "main.js"] },
        "permissions": { "programs": { "always": ["node"] } } })
}

fn grant_of(gateway: &PluginGateway, id: &str) -> PluginGrant {
    let list = block_on(gateway.store.added_plugins(&dev())).unwrap();
    list.into_iter().find(|g| g.plugin.as_str() == id).unwrap()
}

fn add(gateway: &PluginGateway, id: &str) {
    let plan = block_on(gateway.add_plan(&dev(), id)).unwrap();
    block_on(gateway.add(&dev(), id, &plan)).unwrap();
}

#[test]
fn adding_records_the_kind_and_the_hash_of_the_backend_file() {
    let s = setup_with(vec![wasm(), native()]);
    s.plugins.set_digest("boxed", "ab12");
    s.plugins.set_digest("free", "cd34");
    add(&s.gateway, "boxed");
    add(&s.gateway, "free");

    let boxed = grant_of(&s.gateway, "boxed");
    assert_eq!(boxed.backend, BackendKind::Wasm);
    assert_eq!(boxed.component_sha256.as_deref(), Some("ab12"));
    let free = grant_of(&s.gateway, "free");
    assert_eq!(free.backend, BackendKind::Native);
    assert_eq!(
        free.component_sha256.as_deref(),
        Some("cd34"),
        "a native backend's own file is pinned like a component"
    );
    // The host is told the same records.
    let told = s.plugins.added(&dev());
    assert!(told.contains(&boxed) && told.contains(&free));
}

#[test]
fn a_wasm_plugin_whose_component_cannot_be_read_is_not_added() {
    let s = setup_with(vec![wasm(), native()]);
    // No digest: the fake host reads no component.
    let plan = block_on(s.gateway.add_plan(&dev(), "boxed")).unwrap();
    let err = block_on(s.gateway.add(&dev(), "boxed", &plan)).unwrap_err();
    assert!(
        matches!(&err, GatewayError::Plugin(PluginError::Unavailable(m)) if m.contains("cannot be read")),
        "{err:?}"
    );
    assert!(
        block_on(s.gateway.store.added_plugins(&dev()))
            .unwrap()
            .is_empty()
    );
    assert!(
        s.plugins.added(&dev()).is_empty(),
        "the host is told nothing"
    );
    // A native plugin with no file to pin (the fake host reads none) needs none.
    add(&s.gateway, "free");
    assert_eq!(grant_of(&s.gateway, "free").component_sha256, None);
}

#[test]
fn the_plan_pins_the_digest_and_an_artifact_that_changed_since_is_refused() {
    let s = setup_with(vec![wasm()]);
    s.plugins.set_digest("boxed", "ab12");
    let plan = block_on(s.gateway.add_plan(&dev(), "boxed")).unwrap();
    assert_eq!(plan.plugins[0].component_sha256.as_deref(), Some("ab12"));

    // The artifact is replaced while the person reads the plan.
    s.plugins.set_digest("boxed", "ffff");
    let err = block_on(s.gateway.add(&dev(), "boxed", &plan)).unwrap_err();
    assert!(
        matches!(&err, GatewayError::Refused(ChangeRefusal::Changed(_))),
        "{err:?}"
    );
    assert!(
        block_on(s.gateway.store.added_plugins(&dev()))
            .unwrap()
            .is_empty()
    );

    // A plan read again pins the new one, and adds it.
    let again = block_on(s.gateway.add_plan(&dev(), "boxed")).unwrap();
    block_on(s.gateway.add(&dev(), "boxed", &again)).unwrap();
    assert_eq!(
        grant_of(&s.gateway, "boxed").component_sha256.as_deref(),
        Some("ffff")
    );
}

#[test]
fn a_plugin_without_a_backend_is_recorded_as_wasm_without_a_hash() {
    let plain = json!({ "id": "plain", "name": "Plain", "version": "1.0.0", "api": 1 });
    let s = setup_with(vec![plain]);
    add(&s.gateway, "plain");
    let g = grant_of(&s.gateway, "plain");
    assert_eq!((g.backend, g.component_sha256), (BackendKind::Wasm, None));
}

#[test]
fn a_complete_record_is_left_as_it_is_at_start() {
    let s = setup_with(vec![wasm()]);
    s.plugins.set_digest("boxed", "ef56");
    add(&s.gateway, "boxed");
    s.plugins.set_digest("boxed", "changed-since");
    block_on(s.gateway.load()).unwrap();
    assert_eq!(
        grant_of(&s.gateway, "boxed").component_sha256.as_deref(),
        Some("ef56"),
        "the hash recorded when added stays"
    );
}
