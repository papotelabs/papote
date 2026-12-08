//! An installed plugin's change through the gateway: the host swaps the entry, then puts it in
//! force, and the answer lists what the new version asks for beyond each workspace's grant.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::GatewayError;
use super::tests::{dev, setup_with};
use crate::fakes::block_on;
use crate::plugin::PluginHost;
use crate::plugin::added::Found;
use crate::plugin::install::{InstallOrigin, InstalledPlugin, InstalledVersion};
use crate::plugin::install_package::InstalledNow;
use crate::plugin::manifest::parse;
use crate::plugin::names::PluginId;
use crate::time::Timestamp;
use serde_json::json;
use std::path::PathBuf;

fn tools(version: &str, network: &[&str]) -> serde_json::Value {
    json!({ "id": "tools", "name": "Tools", "version": version, "api": 1,
        "permissions": { "network": network } })
}

fn now(version: &str) -> InstalledNow {
    let record = InstalledVersion {
        origin: InstallOrigin::File {
            path: "C:/x.zip".into(),
        },
        checksum: "00".into(),
        installed_at: Timestamp(1),
    };
    InstalledNow {
        dir: PathBuf::from("plugins/tools").join(version),
        record: InstalledPlugin {
            active: version.to_owned(),
            previous: None,
            versions: [(version.to_owned(), record)].into(),
        },
    }
}

fn id() -> PluginId {
    PluginId::parse("tools").unwrap()
}

#[test]
fn an_update_is_swapped_in_then_put_in_force_and_asks_for_what_is_new() {
    let s = setup_with(vec![tools("1.0.0", &["https://a.example"])]);
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    // The host reads the new version: what it finds now.
    let mut found: Found = s.plugins.found();
    found.valid.retain(|m| m.id.as_str() != "tools");
    let m = tools("2.0.0", &["https://a.example", "https://b.example"]);
    found.valid.push(parse(&m.to_string()).unwrap());
    s.plugins.set_found(found);

    let answer = block_on(s.gateway.installed_changed(&id(), Some(now("2.0.0"))))
        .unwrap()
        .unwrap();
    assert_eq!(answer.version, "2.0.0");
    assert_eq!(answer.ungranted.len(), 1);
    assert_eq!(answer.ungranted[0].workspace, dev());
    assert_eq!(
        answer.ungranted[0].permissions.network,
        ["https://b.example"]
    );
    assert_eq!(s.plugins.reloads(), ["swap tools 2.0.0", "reloaded tools"]);
}

#[test]
fn a_removal_is_put_in_force_with_no_answer() {
    let s = setup_with(vec![tools("1.0.0", &[])]);
    let answer = block_on(s.gateway.installed_changed(&id(), None)).unwrap();
    assert_eq!(answer, None);
    assert_eq!(s.plugins.reloads(), ["swap tools none", "reloaded tools"]);
}

#[test]
fn a_package_s_store_page_is_read_against_the_plugins_found() {
    let s = setup_with(vec![tools("1.0.0", &[])]);
    let m = json!({ "id": "needy", "name": "Needy", "version": "0.1.0", "api": 1,
        "requires": { "tools": "^1.0.0" } });
    let page = s
        .gateway
        .package_details(&parse(&m.to_string()).unwrap(), vec![]);
    assert_eq!(page.id, "needy");
    assert_eq!(page.requires[0].plugin, "tools");
    assert_eq!(page.requires[0].satisfied, Some(true));
}

#[test]
fn an_uninstall_holds_every_workspace_and_reads_where_the_plugin_is_added() {
    let s = setup_with(vec![tools("1.0.0", &[])]);
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();

    // No add while it lives: "added nowhere" stays true until the files are gone.
    let hold = block_on(s.gateway.hold_for_uninstall(&id())).unwrap();
    assert!(hold.added_in.is_empty());
    assert!(matches!(
        block_on(s.gateway.add(&dev(), "tools", &plan)),
        Err(GatewayError::Busy)
    ));
    assert!(matches!(
        block_on(s.gateway.hold_for_uninstall(&id())),
        Err(GatewayError::Busy)
    ));
    drop(hold);

    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    let hold = block_on(s.gateway.hold_for_uninstall(&id())).unwrap();
    assert_eq!(hold.added_in, [dev()]);
    assert!(matches!(
        block_on(s.gateway.remove(&dev(), "tools")),
        Err(GatewayError::Busy)
    ));
    drop(hold);
    block_on(s.gateway.remove(&dev(), "tools")).unwrap();
}

#[test]
fn an_uninstall_waits_for_no_change_under_way() {
    let s = setup_with(vec![tools("1.0.0", &[])]);
    let deleting = s.gateway.hold_for_deletion(&dev()).unwrap();
    assert!(matches!(
        block_on(s.gateway.hold_for_uninstall(&id())),
        Err(GatewayError::Busy)
    ));
    drop(deleting);
    assert!(block_on(s.gateway.hold_for_uninstall(&id())).is_ok());
}

#[test]
fn a_store_error_after_the_swap_still_puts_the_new_version_in_force() {
    let s = setup_with(vec![tools("1.0.0", &[])]);
    s.store.fail_workspaces(true);
    assert!(matches!(
        block_on(s.gateway.installed_changed(&id(), Some(now("2.0.0")))),
        Err(GatewayError::Store(_))
    ));
    // The catalogue holds the new version: it runs, whatever the answer.
    assert_eq!(s.plugins.reloads(), ["swap tools 2.0.0", "reloaded tools"]);
}

#[test]
fn a_store_error_during_a_folder_sync_still_puts_every_plugin_in_force() {
    let s = setup_with(vec![tools("1.0.0", &[])]);
    s.plugins
        .set_folder_sync(crate::plugin::local_folder::FolderSync {
            changed: vec![id(), PluginId::parse("demo").unwrap()],
            ..Default::default()
        });
    s.store.fail_workspaces(true);
    let folder = PathBuf::from("dev");
    assert!(matches!(
        block_on(s.gateway.local_folder_changed(&folder, true)),
        Err(GatewayError::Store(_))
    ));
    assert_eq!(
        s.plugins.reloads(),
        ["sync dev true", "reloaded tools", "reloaded demo"]
    );
}
