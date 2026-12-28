//! The backend kind and the component hash in grants: recorded when a plugin is added (a
//! wasm plugin whose component cannot be read is not added), recorded again by Papote's own
//! changes of the files (an update, a Reload, a local folder read again), and read as they are
//! at start but for a plugin updated by an older Papote.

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

/// The plugins found now hold `boxed` at `version`, its component read as `digest`.
fn new_files(s: &super::tests::Setup, version: &str, digest: &str) {
    let mut found = s.plugins.found();
    found.valid.retain(|m| m.id.as_str() != "boxed");
    let mut m = wasm();
    m["version"] = json!(version);
    found
        .valid
        .push(crate::plugin::manifest::parse(&m.to_string()).unwrap());
    s.plugins.set_found(found);
    s.plugins.set_digest("boxed", digest);
}

/// `boxed` added with its component read as `ab12`.
fn added_boxed() -> super::tests::Setup {
    let s = setup_with(vec![wasm()]);
    s.plugins.set_digest("boxed", "ab12");
    add(&s.gateway, "boxed");
    s
}

fn boxed() -> crate::plugin::names::PluginId {
    crate::plugin::names::PluginId::parse("boxed").unwrap()
}

/// The grant now holds `digest` and `version`, its permissions as they were, and the host was
/// told the same.
fn recorded(s: &super::tests::Setup, before: &PluginGrant, digest: &str, version: &str) {
    let now = grant_of(&s.gateway, "boxed");
    assert_eq!(now.component_sha256.as_deref(), Some(digest));
    assert_eq!(now.version, version);
    assert_eq!(now.permissions, before.permissions, "no permission changes");
    assert!(s.plugins.added(&dev()).contains(&now));
}

#[test]
fn an_installed_update_records_the_new_files_before_it_is_put_in_force() {
    let s = added_boxed();
    let before = grant_of(&s.gateway, "boxed");
    new_files(&s, "2.0.0", "ffff");
    let record = crate::plugin::install::InstalledVersion {
        origin: crate::plugin::install::InstallOrigin::Recovered,
        checksum: "00".into(),
        installed_at: crate::time::Timestamp(1),
    };
    let now = crate::plugin::install_package::InstalledNow {
        dir: std::path::PathBuf::from("plugins/boxed/2.0.0"),
        record: crate::plugin::install::InstalledPlugin {
            active: "2.0.0".into(),
            previous: None,
            versions: [("2.0.0".to_owned(), record)].into(),
        },
    };
    block_on(s.gateway.installed_changed(&boxed(), Some(now))).unwrap();
    recorded(&s, &before, "ffff", "2.0.0");
}

#[test]
fn a_reload_records_the_files_as_they_are() {
    let s = added_boxed();
    let before = grant_of(&s.gateway, "boxed");
    new_files(&s, "1.0.0", "ffff");
    block_on(s.gateway.reload("boxed")).unwrap();
    recorded(&s, &before, "ffff", "1.0.0");
}

#[test]
fn a_local_folder_read_again_records_the_files_as_they_are() {
    let s = added_boxed();
    let before = grant_of(&s.gateway, "boxed");
    new_files(&s, "1.0.1", "ffff");
    s.plugins
        .set_folder_sync(crate::plugin::local_folder::FolderSync {
            changed: vec![boxed()],
            ..Default::default()
        });
    let folder = std::path::PathBuf::from("dev");
    block_on(s.gateway.local_folder_changed(&folder, true)).unwrap();
    recorded(&s, &before, "ffff", "1.0.1");
}

#[test]
fn an_uninstall_holding_every_workspace_puts_the_removal_in_force_without_waiting() {
    let s = added_boxed();
    let hold = block_on(s.gateway.hold_for_uninstall(&boxed())).unwrap();
    // A removal records nothing, so it never waits for the workspaces it holds.
    assert_eq!(
        block_on(s.gateway.installed_changed(&boxed(), None)).unwrap(),
        None
    );
    drop(hold);
}

/// `boxed`'s grant as a Papote saved it before updates were pinned: no `pinsUpdates` in its
/// JSON.
fn saved_before_pinning(s: &super::tests::Setup) -> PluginGrant {
    let mut json = serde_json::to_value(grant_of(&s.gateway, "boxed")).unwrap();
    assert!(
        json.as_object_mut()
            .unwrap()
            .remove("pinsUpdates")
            .is_some()
    );
    let old: PluginGrant = serde_json::from_value(json).unwrap();
    assert!(!old.pins_updates, "absent reads as false");
    block_on(s.gateway.store.set_added_plugins(&dev(), vec![old.clone()])).unwrap();
    old
}

#[test]
fn every_grant_written_pins_updates() {
    let s = added_boxed();
    assert!(grant_of(&s.gateway, "boxed").pins_updates, "added");
    saved_before_pinning(&s);
    new_files(&s, "1.0.0", "ffff");
    block_on(s.gateway.reload("boxed")).unwrap();
    assert!(
        grant_of(&s.gateway, "boxed").pins_updates,
        "recorded by a Reload"
    );
}

#[test]
fn at_load_a_grant_saved_before_pinning_takes_the_files_of_a_newer_version_once() {
    // Updated by a Papote that did not record the digest at each update.
    let s = added_boxed();
    let before = saved_before_pinning(&s);
    new_files(&s, "2.0.0", "ffff");
    block_on(s.gateway.load()).unwrap();
    recorded(&s, &before, "ffff", "2.0.0");
    assert!(
        grant_of(&s.gateway, "boxed").pins_updates,
        "accepted once only"
    );
    // Pinning now: another version bump with other files is not taken.
    new_files(&s, "3.0.0", "0bad");
    block_on(s.gateway.load()).unwrap();
    recorded(&s, &before, "ffff", "2.0.0");
}

#[test]
fn at_load_a_grant_saved_before_pinning_at_its_version_only_starts_pinning() {
    let s = added_boxed();
    let before = saved_before_pinning(&s);
    // A file changed in place: same version, so not taken.
    s.plugins.set_digest("boxed", "0bad");
    block_on(s.gateway.load()).unwrap();
    recorded(&s, &before, "ab12", "1.0.0");
    assert!(grant_of(&s.gateway, "boxed").pins_updates);
    // A bump after that is not taken either.
    new_files(&s, "2.0.0", "ffff");
    block_on(s.gateway.load()).unwrap();
    recorded(&s, &before, "ab12", "1.0.0");
}

#[test]
fn at_load_a_pinning_grant_with_a_bumped_version_and_changed_files_is_left_to_be_refused() {
    // Someone replaced the files and bumped the version in plugin.json: no update, no Reload.
    let s = added_boxed();
    let before = grant_of(&s.gateway, "boxed");
    new_files(&s, "9.9.9", "ffff");
    block_on(s.gateway.load()).unwrap();
    let now = grant_of(&s.gateway, "boxed");
    assert_eq!(now, before, "nothing accepted: the start refuses the files");
    assert_eq!(s.plugins.added(&dev()), [before]);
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
