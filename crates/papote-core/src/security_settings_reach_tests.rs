//! The secrets in a `papote.set_security_settings` plan: what is set now decides what a call
//! changes, and a name that is not there is refused with those that are. Papote's own
//! permissions are gone: the section that changed them is refused, saying why.

use super::*;
use crate::security_settings::NO_SECRET_STORE;
use crate::security_settings_plan::tests::{lines, now, planned};
use serde_json::json;

#[test]
fn papote_permissions_are_no_section_any_more() {
    let now = now();
    let refused = planned(
        &now,
        json!({ "papotePermissions": { "addPrograms": ["cargo"] } }),
    )
    .unwrap_err();
    assert!(
        refused.contains("no papotePermissions section"),
        "{refused}"
    );
    assert!(
        refused.contains("Settings › Agents & models › Approval levels"),
        "{refused}"
    );
}

#[test]
fn a_secret_is_removed_only_when_declared_set_and_the_store_open() {
    let mut now = now();
    let remove = |plugin: &str, id: &str| json!({ "secrets": { "remove": [ { "plugin": plugin, "id": id } ] } });
    let plan = planned(&now, remove("github", "token")).unwrap();
    assert_eq!(plan.areas(), [Area::Secrets]);
    assert_eq!(
        plan.steps[0].title,
        "Secret `secret:github/token` (Token) of GitHub"
    );
    assert_eq!(
        lines(&plan),
        [
            "Narrows: its value is removed, and cannot be put back: GitHub reads it as not set \
             until the person types it again in Settings"
        ]
    );
    let op = Op::RemoveSecret {
        plugin: "github".into(),
        id: "token".into(),
    };
    assert_eq!(plan.steps[0].op, op);
    // Not set: nothing to remove.
    assert!(
        planned(&now, remove("github", "other"))
            .unwrap()
            .unchanged()
    );
    assert_eq!(
        planned(&now, remove("gitlab", "token")).unwrap_err(),
        "no plugin \"gitlab\" declares a secret; the plugins that do: github (GitHub)"
    );
    assert_eq!(
        planned(&now, remove("github", "password")).unwrap_err(),
        "github declares no secret \"password\"; its secrets: token (Token), other (Other)"
    );
    // A link's secret is no plugin's: not removed here.
    assert!(planned(&now, remove("mcp", "docs.token")).is_err());

    let mut locked = now.secrets.clone().unwrap();
    locked.status.locked = true;
    for secret in &mut locked.plugins[0].secrets {
        secret.set = None;
    }
    now.secrets = Some(locked);
    assert_eq!(
        planned(&now, remove("github", "token")).unwrap_err(),
        STORE_LOCKED
    );
    now.secrets = None;
    assert_eq!(
        planned(&now, remove("github", "token")).unwrap_err(),
        NO_SECRET_STORE
    );
}
