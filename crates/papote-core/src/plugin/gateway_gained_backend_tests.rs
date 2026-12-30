//! A plugin added without a backend is recorded as `wasm` with no digest: its grant never
//! starts a backend. No change of its files Papote makes itself (a Reload, a local folder read
//! again, an installed update, the one acceptance at load, new permissions granted) records a
//! digest a backend it gained since would then start under.

use super::tests::{Setup, dev, setup_with};
use super::*;
use crate::fakes::block_on;
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use serde_json::json;

fn plain() -> serde_json::Value {
    json!({ "id": "plain", "name": "Plain", "version": "1.0.0", "api": 1,
        "permissions": { "network": ["https://a.example"] } })
}

/// `plain` as found now: at `version`, with a wasm component read as `ab12`, asking for
/// `network`.
fn gains_a_backend(s: &Setup, version: &str, network: &[&str]) {
    let mut m = plain();
    m["version"] = json!(version);
    m["permissions"]["network"] = json!(network);
    m["backend"] = json!({ "kind": "wasm", "component": "backend.wasm" });
    let mut found = s.plugins.found();
    found.valid.retain(|f| f.id.as_str() != "plain");
    found
        .valid
        .push(crate::plugin::manifest::parse(&m.to_string()).unwrap());
    s.plugins.set_found(found);
    s.plugins.set_digest("plain", "ab12");
}

fn added_plain() -> Setup {
    let s = setup_with(vec![plain()]);
    let plan = block_on(s.gateway.add_plan(&dev(), "plain")).unwrap();
    block_on(s.gateway.add(&dev(), "plain", &plan)).unwrap();
    s
}

fn grant(s: &Setup) -> PluginGrant {
    let list = block_on(s.gateway.store.added_plugins(&dev())).unwrap();
    list.into_iter()
        .find(|g| g.plugin.as_str() == "plain")
        .unwrap()
}

/// The grant still records no backend: a wasm start under it is refused.
fn still_without_backend(s: &Setup) {
    let g = grant(s);
    assert_eq!(g.component_sha256, None, "{g:?}");
    assert_eq!(
        g.allows(BackendKind::Wasm),
        Err(super::super::added::BackendChanged::NoComponent)
    );
    let told = s.plugins.added(&dev());
    assert!(
        told.iter().all(|t| t.component_sha256.is_none()),
        "{told:?}"
    );
}

fn plain_id() -> PluginId {
    PluginId::parse("plain").unwrap()
}

#[test]
fn a_reload_records_no_digest_for_a_backend_the_plugin_was_added_without() {
    let s = added_plain();
    gains_a_backend(&s, "1.0.1", &["https://a.example"]);
    block_on(s.gateway.reload("plain")).unwrap();
    still_without_backend(&s);
}

#[test]
fn a_local_folder_read_again_records_no_digest_for_a_gained_backend() {
    let s = added_plain();
    gains_a_backend(&s, "1.0.1", &["https://a.example"]);
    s.plugins
        .set_folder_sync(crate::plugin::local_folder::FolderSync {
            changed: vec![plain_id()],
            ..Default::default()
        });
    block_on(
        s.gateway
            .local_folder_changed(std::path::Path::new("dev"), true),
    )
    .unwrap();
    still_without_backend(&s);
}

#[test]
fn an_installed_update_records_no_digest_for_a_gained_backend() {
    let s = added_plain();
    gains_a_backend(&s, "2.0.0", &["https://a.example"]);
    let record = crate::plugin::install::InstalledVersion {
        origin: crate::plugin::install::InstallOrigin::Recovered,
        checksum: "00".into(),
        installed_at: crate::time::Timestamp(1),
    };
    let now = crate::plugin::install_package::InstalledNow {
        dir: std::path::PathBuf::from("plugins/plain/2.0.0"),
        record: crate::plugin::install::InstalledPlugin {
            active: "2.0.0".into(),
            previous: None,
            versions: [("2.0.0".to_owned(), record)].into(),
        },
    };
    block_on(s.gateway.installed_changed(&plain_id(), Some(now))).unwrap();
    still_without_backend(&s);
}

#[test]
fn granting_new_permissions_records_no_digest_for_a_gained_backend() {
    let s = added_plain();
    gains_a_backend(&s, "1.1.0", &["https://a.example", "https://b.example"]);
    let new = crate::plugin::permissions::Permissions {
        network: vec!["https://b.example".into()],
        ..Default::default()
    };
    block_on(s.gateway.grant_new(&dev(), "plain", &new, &[])).unwrap();
    still_without_backend(&s);
}

#[test]
fn the_one_acceptance_at_load_records_no_digest_for_a_gained_backend() {
    let s = added_plain();
    // Saved before updates were pinned, then given a backend and a new version.
    let mut json = serde_json::to_value(grant(&s)).unwrap();
    json.as_object_mut().unwrap().remove("pinsUpdates");
    let old: PluginGrant = serde_json::from_value(json).unwrap();
    block_on(s.gateway.store.set_added_plugins(&dev(), vec![old])).unwrap();
    gains_a_backend(&s, "2.0.0", &["https://a.example"]);
    block_on(s.gateway.load()).unwrap();
    still_without_backend(&s);
}

#[test]
fn removed_and_added_again_it_is_granted_the_backend_its_plan_showed() {
    let s = added_plain();
    gains_a_backend(&s, "1.0.1", &["https://a.example"]);
    block_on(s.gateway.remove(&dev(), "plain")).unwrap();
    let plan = block_on(s.gateway.add_plan(&dev(), "plain")).unwrap();
    assert_eq!(plan.plugins[0].component_sha256.as_deref(), Some("ab12"));
    block_on(s.gateway.add(&dev(), "plain", &plan)).unwrap();
    let g = grant(&s);
    assert_eq!(g.component_sha256.as_deref(), Some("ab12"));
    assert_eq!(g.allows(BackendKind::Wasm), Ok(()));
}
