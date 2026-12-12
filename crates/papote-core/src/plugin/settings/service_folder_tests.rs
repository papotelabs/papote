//! Saving an absolute folder setting through the service, against fakes: refused until its
//! grant is given, granted and saved with `grant`, never from the file, cleared by a reset,
//! given to the host at load.

use super::schema::parse_all;
use super::service::SettingsService;
use super::{SettingIssueKind, SettingsError, SettingsRefusal};
use crate::conversation::{Workspace, WorkspaceSettings};
use crate::fakes::{FakeClock, MemoryStore, block_on};
use crate::ids::WorkspaceSlug;
use crate::permission_items::Item;
use crate::plugin::added::PluginGrant;
use crate::plugin::fake::FakePlugins;
use crate::plugin::fake_settings::{FakeFolders, MemoryApprovals, MemoryLocalSettings};
use crate::plugin::gateway::PluginGateway;
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::permissions::{HostOs, Permissions};
use crate::plugin::settings::LocalSettingStore;
use crate::store::{ChangeSet, Store};
use serde_json::json;
use std::sync::Arc;

fn dev() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn abs(rest: &str) -> String {
    match HostOs::current() {
        HostOs::Windows => format!(r"C:\data\{rest}"),
        HostOs::Unix => format!("/data/{rest}"),
    }
}

fn root() -> String {
    match HostOs::current() {
        HostOs::Windows => r"C:\".into(),
        HostOs::Unix => "/".into(),
    }
}

/// The written item for `files.<kind>:<abs(rest)>`.
fn item(kind: &str, rest: &str) -> Item {
    Item::parse(&format!("files.{kind}:{}", abs(rest).replace('\\', "/"))).unwrap()
}

struct World {
    service: SettingsService,
    gateway: PluginGateway,
    plugins: Arc<FakePlugins>,
    local: Arc<MemoryLocalSettings>,
}

impl World {
    fn grant(&self) -> PluginGrant {
        block_on(self.gateway.grant_of(&dev(), "repos")).unwrap()
    }

    fn set(
        &self,
        key: &str,
        value: Option<serde_json::Value>,
        grant: bool,
    ) -> Result<super::SettingsPage, SettingsError> {
        block_on(
            self.service
                .set_granting(&self.gateway, &dev(), "repos", key, value, grant),
        )
    }
}

fn setup() -> World {
    let store = Arc::new(MemoryStore::default());
    let ws = Workspace {
        slug: dev(),
        name: "Dev".into(),
        settings: WorkspaceSettings::default(),
        folder: None,
        avatar: None,
    };
    let changes = ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    };
    block_on(store.commit(changes)).unwrap();
    let grant: PluginGrant = serde_json::from_value(json!({
        "plugin": "repos", "version": "1.0.0", "permissions": {}, "programPaths": {},
        "backend": "wasm", "componentSha256": "00", "addedAt": 0
    }))
    .unwrap();
    block_on(store.set_added_plugins(&dev(), vec![grant])).unwrap();
    let plugins = Arc::new(FakePlugins::default());
    let raw = serde_json::from_value(json!({
        "reposDir": { "type": "string", "format": "path", "pathMode": "folder",
                      "pathScope": "absolute", "pathAccess": "write" },
        "depth": { "type": "integer", "default": 1 }
    }))
    .unwrap();
    plugins.set_settings_schema("repos", parse_all(&raw, &Permissions::default()).unwrap());
    let local = Arc::new(MemoryLocalSettings::default());
    let disk = FakeFolders::with(&[&abs("repos"), &abs("other"), &root()]);
    let service = SettingsService::new(
        store.clone(),
        plugins.clone(),
        Arc::new(MemoryApprovals::default()),
    )
    .with_folders(local.clone(), Arc::new(disk));
    let gateway = PluginGateway::new(
        store.clone(),
        plugins.clone(),
        Arc::new(FakeClock::default()),
    );
    World {
        service,
        gateway,
        plugins,
        local,
    }
}

#[test]
fn a_folder_is_refused_until_its_grant_is_given_then_granted_and_saved() {
    let w = setup();
    let refused = w
        .set("reposDir", Some(json!(abs("repos"))), false)
        .unwrap_err();
    let SettingsError::NeedsGrant { item: named, .. } = refused else {
        panic!("expected NeedsGrant, got {refused:?}");
    };
    assert_eq!(named, item("write", "repos").to_string());
    // Nothing saved, nothing granted.
    assert!(block_on(w.local.local_settings(&dev())).unwrap().is_empty());
    assert!(!w.grant().granted_items().contains(&item("write", "repos")));

    let page = w.set("reposDir", Some(json!(abs("repos"))), true).unwrap();
    assert_eq!(page.settings.values["reposDir"], json!(abs("repos")));
    let grant = w.grant();
    assert!(grant.granted_items().contains(&item("write", "repos")));
    assert_eq!(
        grant.origin_of(&item("write", "repos")),
        GrantOrigin::Person
    );
    assert_eq!(w.plugins.local_settings_given(&dev()).len(), 1);
    // Never written into the workspace's settings file.
    assert_eq!(w.plugins.settings_file(&dev(), "repos"), None);
}

#[test]
fn a_folder_the_grant_reaches_already_is_saved_without_asking() {
    let w = setup();
    let around = Item::parse(&format!("files.write:{}", abs("").replace('\\', "/"))).unwrap();
    block_on(
        w.gateway
            .allow_item(&dev(), "repos", &around, GrantOrigin::Person),
    )
    .unwrap();
    let before = w.grant();
    let page = w.set("reposDir", Some(json!(abs("other"))), false).unwrap();
    assert_eq!(page.settings.values["reposDir"], json!(abs("other")));
    assert_eq!(w.grant(), before, "nothing more granted");
}

#[test]
fn a_bad_missing_or_too_wide_folder_is_invalid_and_nothing_changes() {
    let w = setup();
    for bad in [
        json!("relative/path"),
        json!(abs("gone")),
        json!(root()),
        json!(42),
    ] {
        let e = w.set("reposDir", Some(bad.clone()), true).unwrap_err();
        assert!(matches!(e, SettingsError::Invalid(_)), "{bad}: {e:?}");
    }
    assert!(block_on(w.local.local_settings(&dev())).unwrap().is_empty());
    assert!(w.grant().granted_items().is_empty());
}

#[test]
fn a_blocked_folder_is_refused_even_with_grant() {
    let w = setup();
    let around = Item::parse(&format!("files.write:{}", abs("").replace('\\', "/"))).unwrap();
    block_on(w.gateway.block_item(&dev(), "repos", &around)).unwrap();
    let e = w
        .set("reposDir", Some(json!(abs("repos"))), true)
        .unwrap_err();
    assert!(
        matches!(
            e,
            SettingsError::Refused {
                reason: SettingsRefusal::Blocked,
                ..
            }
        ),
        "{e:?}"
    );
    assert!(w.grant().granted_items().is_empty());
}

#[test]
fn the_plain_save_refuses_a_folder_and_a_reset_clears_it() {
    let w = setup();
    w.set("reposDir", Some(json!(abs("repos"))), true).unwrap();
    // The save the core makes for itself (Always allow of a host) never sets a folder.
    let plain = block_on(
        w.service
            .set(&dev(), "repos", "reposDir", Some(json!(abs("other")))),
    );
    assert!(matches!(plain, Err(SettingsError::Invalid(_))));
    // Reset to default: the value goes, the grant stays.
    let page = block_on(w.service.set(&dev(), "repos", "reposDir", None)).unwrap();
    assert!(!page.settings.values.contains_key("reposDir"));
    assert!(block_on(w.local.local_settings(&dev())).unwrap().is_empty());
    assert!(w.grant().granted_items().contains(&item("write", "repos")));
}

#[test]
fn the_file_cannot_set_it_and_the_host_learns_the_local_values_at_load() {
    let w = setup();
    let file = json!({ "reposDir": abs("repos") }).to_string();
    w.plugins.set_settings_file(&dev(), "repos", Some(&file));
    let page = block_on(w.service.get(&dev(), "repos")).unwrap();
    assert!(!page.settings.values.contains_key("reposDir"));
    assert_eq!(page.settings.issues[0].kind, SettingIssueKind::Unknown);
    w.plugins.set_settings_file(&dev(), "repos", None);

    block_on(
        w.local
            .set_local_setting(&dev(), "repos", "reposDir", Some(json!(abs("repos")))),
    )
    .unwrap();
    assert!(w.plugins.local_settings_given(&dev()).is_empty());
    block_on(w.service.load()).unwrap();
    assert_eq!(w.plugins.local_settings_given(&dev()).len(), 1);
    let page = block_on(w.service.get(&dev(), "repos")).unwrap();
    assert_eq!(page.settings.values["reposDir"], json!(abs("repos")));
}

#[test]
fn grant_changes_nothing_for_another_setting() {
    let w = setup();
    let page = w.set("depth", Some(json!(3)), true).unwrap();
    assert_eq!(page.settings.values["depth"], 3);
    assert!(w.grant().granted_items().is_empty());
}
