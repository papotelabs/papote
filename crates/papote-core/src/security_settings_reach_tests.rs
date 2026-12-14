//! Papote's own permissions and the secrets in a `papote.set_security_settings` plan: what is
//! granted, blocked and set now decides what a call changes, and a name that is not there is
//! refused with those that are.

use super::*;
use crate::security_settings::NO_SECRET_STORE;
use crate::security_settings_plan::tests::{lines, now, planned};
use serde_json::{Value, json};

#[test]
fn papotes_permissions_change_by_what_is_granted_and_blocked_now() {
    let now = now();
    let change = |what: Value| json!({ "papotePermissions": what });
    let plan = planned(
        &now,
        change(json!({
            "addPrograms": ["cargo", "bash", "docker"], "unblock": ["program:docker"],
            "removeHosts": ["https://crates.io"], "addHosts": ["https://static.crates.io"],
            "block": ["network:https://evil.example"]
        })),
    )
    .unwrap();
    assert_eq!(plan.areas(), [Area::PapotePermissions]);
    assert_eq!(
        plan.steps[0].title,
        "Papote's own permissions, in this workspace"
    );
    assert_eq!(
        lines(&plan),
        [
            "Widens: `program:docker` is no longer blocked: a command that names it asks, \
             instead of being refused at once",
            "Narrows: its commands no longer reach `https://crates.io`",
            "Narrows: `network:https://evil.example` is blocked: refused at once, with no card",
            "Widens: papote.run_trimmed may run `bash` as the person (large permission)",
            "Widens: papote.run_trimmed may run `docker` as the person (large permission)",
            "Widens: its commands may reach `https://static.crates.io`",
        ]
    );
    // `cargo` is granted already: left out of what is applied.
    let Op::CoreGrant(applied) = &plan.steps[0].op else {
        panic!("{:?}", plan.steps[0].op)
    };
    assert_eq!(applied.add_programs, ["bash", "docker"]);
    assert_eq!(applied.unblock, ["program:docker"]);

    for (what, refusal) in [
        (
            json!({ "removePrograms": ["git"] }),
            "program \"git\" is not granted here; the granted programs: cargo",
        ),
        (
            json!({ "removeHosts": ["https://a.org"] }),
            "host \"https://a.org\" is not allowed here; the allowed hosts: https://crates.io",
        ),
        (
            json!({ "unblock": ["program:bash"] }),
            "program:bash is not blocked here; what is blocked: program:docker",
        ),
        (
            json!({ "addPrograms": ["docker"] }),
            "program:docker is blocked here: name it in unblock too, to lift the block",
        ),
        (
            json!({ "addPrograms": ["cargo"], "removePrograms": ["cargo"] }),
            "invalid params: papotePermissions names the program \"cargo\" to add and to take \
             back",
        ),
    ] {
        assert_eq!(planned(&now, change(what)).unwrap_err(), refusal);
    }
    for bad in [
        json!({ "addPrograms": ["/usr/bin/git"] }),
        json!({ "addHosts": ["ftp://x.org"] }),
        json!({ "block": ["nonsense"] }),
    ] {
        assert!(planned(&now, change(bad.clone())).is_err(), "{bad}");
    }
    // What is there already changes nothing; with no command tools, nothing can.
    let same = change(json!({ "addPrograms": ["cargo"], "block": ["program:docker"] }));
    assert!(planned(&now, same.clone()).unwrap().unchanged());
    let mut bare = now.clone();
    bare.grant = None;
    assert_eq!(planned(&bare, same).unwrap_err(), NO_COMMANDS);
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
