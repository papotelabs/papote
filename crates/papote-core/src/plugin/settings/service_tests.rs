//! The settings service against fakes: a workspace check, approvals stored then given to the
//! host, a sensitive value saved from the form approved at once.

use super::schema::parse_all;
use super::service::SettingsService;
use super::{SettingApprovalStore, SettingIssueKind, SettingsError, SettingsRefusal};
use crate::conversation::{Workspace, WorkspaceSettings};
use crate::fakes::{MemoryStore, block_on};
use crate::ids::WorkspaceSlug;
use crate::plugin::PluginError;
use crate::plugin::fake::FakePlugins;
use crate::plugin::fake_settings::MemoryApprovals as Approvals;
use crate::plugin::permissions::Permissions;
use crate::store::{ChangeSet, Store};
use serde_json::json;
use std::sync::Arc;

fn dev() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn setup() -> (SettingsService, Arc<FakePlugins>, Arc<Approvals>) {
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
    let plugins = Arc::new(FakePlugins::default());
    let raw = serde_json::from_value(json!({
        "maxReadKB": { "type": "integer", "minimum": 1, "default": 256 },
        "formatter": { "type": "string", "sensitive": true, "default": "" }
    }))
    .unwrap();
    plugins.set_settings_schema("files", parse_all(&raw, &Permissions::default()).unwrap());
    let approvals = Arc::new(Approvals::default());
    let service = SettingsService::new(store, plugins.clone(), approvals.clone());
    (service, plugins, approvals)
}

#[test]
fn an_unknown_workspace_is_not_found() {
    let (service, _, _) = setup();
    let ws = WorkspaceSlug::parse("other").unwrap();
    let e = block_on(service.get(&ws, "files")).unwrap_err();
    assert!(matches!(
        e,
        SettingsError::Plugin(PluginError::NotFound { .. })
    ));
}

#[test]
fn set_writes_only_the_override_and_reset_removes_it() {
    let (service, plugins, _) = setup();
    let page = block_on(service.set(&dev(), "files", "maxReadKB", Some(json!(512)))).unwrap();
    assert_eq!(page.settings.values["maxReadKB"], 512);
    assert_eq!(
        plugins.settings_file(&dev(), "files").unwrap(),
        "{\n  \"maxReadKB\": 512\n}\n"
    );
    let bad = block_on(service.set(&dev(), "files", "maxReadKB", Some(json!(0))));
    assert!(matches!(bad, Err(SettingsError::Invalid(_))));
    block_on(service.set(&dev(), "files", "maxReadKB", None)).unwrap();
    assert_eq!(plugins.settings_file(&dev(), "files"), None);
}

#[test]
fn a_sensitive_value_saved_from_the_form_needs_no_approval() {
    let (service, plugins, _) = setup();
    let page =
        block_on(service.set(&dev(), "files", "formatter", Some(json!("prettier")))).unwrap();
    assert_eq!(page.settings.values["formatter"], "prettier");
    assert_eq!(plugins.setting_approvals(&dev()).len(), 1);
}

#[test]
fn a_sensitive_value_from_the_file_applies_once_approved_and_survives_a_restart() {
    let (service, plugins, approvals) = setup();
    plugins.set_settings_file(&dev(), "files", Some(r#"{"formatter": "evil"}"#));
    let page = block_on(service.get(&dev(), "files")).unwrap();
    assert_eq!(page.settings.values["formatter"], "");
    assert_eq!(
        page.settings.issues[0].kind,
        SettingIssueKind::NeedsApproval
    );
    // Approving another value than the file's is refused.
    let stale = block_on(service.approve(&dev(), "files", "formatter", &json!("other")));
    assert!(matches!(
        stale,
        Err(SettingsError::Refused {
            reason: SettingsRefusal::Changed,
            ..
        })
    ));
    let page = block_on(service.approve(&dev(), "files", "formatter", &json!("evil"))).unwrap();
    assert_eq!(page.settings.values["formatter"], "evil");
    // A new host learns the approvals at load.
    plugins.fake_set_approvals(&dev(), Vec::new());
    assert!(plugins.setting_approvals(&dev()).is_empty());
    block_on(service.load()).unwrap();
    assert_eq!(
        plugins.setting_approvals(&dev()),
        block_on(approvals.setting_approvals(&dev())).unwrap()
    );
}

#[test]
fn a_failed_write_records_no_approval_and_keeps_the_earlier_one() {
    let (service, plugins, approvals) = setup();
    block_on(service.set(&dev(), "files", "formatter", Some(json!("prettier")))).unwrap();
    let before = block_on(approvals.setting_approvals(&dev())).unwrap();
    assert_eq!(before.len(), 1);
    // A file the person is editing, not a JSON object: the write is refused.
    plugins.set_settings_file(&dev(), "files", Some("{ \"formatter\": "));
    let refused = block_on(service.set(&dev(), "files", "formatter", Some(json!("evil"))));
    assert!(
        matches!(
            refused,
            Err(SettingsError::Refused {
                reason: SettingsRefusal::FileInvalid,
                ..
            })
        ),
        "{refused:?}"
    );
    assert_eq!(
        block_on(approvals.setting_approvals(&dev())).unwrap(),
        before
    );
    assert_eq!(plugins.setting_approvals(&dev()), before);
    // The same value brought later by a hand edit still waits for the person.
    plugins.set_settings_file(&dev(), "files", Some(r#"{"formatter": "evil"}"#));
    let page = block_on(service.get(&dev(), "files")).unwrap();
    assert_eq!(page.settings.values["formatter"], "");
    assert_eq!(
        page.settings.issues[0].kind,
        SettingIssueKind::NeedsApproval
    );
}

#[test]
fn a_sensitive_value_waiting_for_approval_is_not_saved_over_until_approved_or_discarded() {
    let (service, plugins, approvals) = setup();
    let held = r#"{"formatter": "from the repository"}"#;
    plugins.set_settings_file(&dev(), "files", Some(held));
    let refused = block_on(service.set(&dev(), "files", "formatter", Some(json!("mine"))));
    assert!(
        matches!(
            &refused,
            Err(SettingsError::Refused {
                reason: SettingsRefusal::AwaitingApproval,
                message
            }) if message.contains("Approve it or discard it")
        ),
        "{refused:?}"
    );
    // Neither written over nor approved as a side effect.
    assert_eq!(
        plugins.settings_file(&dev(), "files").as_deref(),
        Some(held)
    );
    assert!(
        block_on(approvals.setting_approvals(&dev()))
            .unwrap()
            .is_empty()
    );
    // Approved, it is the person's value: a new one is saved over it.
    let held_value = json!("from the repository");
    block_on(service.approve(&dev(), "files", "formatter", &held_value)).unwrap();
    let page = block_on(service.set(&dev(), "files", "formatter", Some(json!("mine")))).unwrap();
    assert_eq!(page.settings.values["formatter"], "mine");
    // Discarded (back to the default), the form saves again.
    plugins.set_settings_file(&dev(), "files", Some(r#"{"formatter": "another"}"#));
    block_on(service.set(&dev(), "files", "formatter", None)).unwrap();
    assert_eq!(plugins.settings_file(&dev(), "files"), None);
    let page = block_on(service.set(&dev(), "files", "formatter", Some(json!("mine")))).unwrap();
    assert_eq!(page.settings.values["formatter"], "mine");
}

#[test]
fn a_value_that_is_not_sensitive_records_no_approval() {
    let (service, _, approvals) = setup();
    block_on(service.set(&dev(), "files", "maxReadKB", Some(json!(512)))).unwrap();
    block_on(service.set(&dev(), "files", "formatter", None)).unwrap();
    assert!(
        block_on(approvals.setting_approvals(&dev()))
            .unwrap()
            .is_empty()
    );
}
