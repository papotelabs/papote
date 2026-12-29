//! `plugin.revoke` through the gateway: the grant loses only what was named, the host is told,
//! a running plugin restarts only for a file root, and **Always allow** gives it back.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::tests::{Setup, dev, setup_with};
use super::*;
use crate::fakes::block_on;
use crate::permission_items::RiskSizes;
use crate::plugin::permissions::{FilePermissions, Permissions};
use crate::plugin::permissions_view::ItemsChange;
use crate::plugin::refused::Addition;
use crate::plugin::view::PluginsSnapshot;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn tools() -> serde_json::Value {
    json!({ "id": "tools", "name": "Tools", "version": "1.0.0", "api": 1,
        "permissions": {
            "network": ["https://a.example", "https://b.example"],
            "programs": { "always": ["git"] },
            "files": { "read": ["${workspace}"] },
            "host": ["clipboard.write"] } })
}

fn added_tools() -> Setup {
    let s = setup_with(vec![tools()]);
    s.plugins.set_programs(BTreeMap::from([(
        "git".to_owned(),
        PathBuf::from("/usr/bin/git"),
    )]));
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    s
}

fn grant_of(s: &Setup) -> PluginGrant {
    let list = block_on(s.store.added_plugins(&dev())).unwrap();
    list.into_iter()
        .find(|g| g.plugin.as_str() == "tools")
        .unwrap()
}

/// The host says `tools` is in `state` in `dev`.
pub(super) fn in_state(s: &Setup, state: &str) {
    let view = json!({
        "id": "tools", "name": "Tools", "version": "1.0.0", "description": "",
        "keywords": [], "warnings": [], "added": null, "host": [], "unusableHere": [],
        "requiredBy": [], "state": state, "error": null, "tabs": [], "status": [],
        "cards": [], "panes": [], "commands": [], "menus": [], "viewers": [], "search": [],
        "links": [], "workspaceHas": {}, "settings": null
    });
    let snapshot: PluginsSnapshot =
        serde_json::from_value(json!({ "plugins": { "tools": view } })).unwrap();
    s.plugins.set_snapshot(snapshot);
}

fn network(entry: &str) -> Permissions {
    Permissions {
        network: vec![entry.to_owned()],
        ..Permissions::default()
    }
}

#[test]
fn revoking_writes_the_reduced_grant_and_tells_the_host() {
    let s = added_tools();
    in_state(&s, "running");
    let restarted = block_on(
        s.gateway
            .revoke(&dev(), "tools", &network("https://b.example")),
    );
    assert_eq!(restarted, Ok(false), "network applies at once: no restart");
    let grant = grant_of(&s);
    assert_eq!(grant.permissions.network, ["https://a.example"]);
    assert_eq!(s.plugins.added(&dev()).last(), Some(&grant));
    assert!(s.plugins.restarts().is_empty());
}

#[test]
fn a_revoked_program_forgets_its_path_and_always_allow_finds_it_again() {
    let s = added_tools();
    assert!(grant_of(&s).program_paths.contains_key("git"));
    let git = Permissions {
        programs: crate::plugin::permissions::ProgramPermissions {
            always: vec!["git".into()],
            detect: Vec::new(),
            homes: None,
        },
        ..Permissions::default()
    };
    block_on(s.gateway.revoke(&dev(), "tools", &git)).unwrap();
    let grant = grant_of(&s);
    assert!(grant.permissions.programs.always.is_empty());
    assert!(grant.program_paths.is_empty());
    assert!(grant.program_checks.is_empty());
    // The card's **Always allow** after a refusal gives it back, found anew.
    let again = block_on(
        s.gateway
            .allow_always(&dev(), "tools", &Addition::Program("git".into())),
    )
    .unwrap();
    assert_eq!(again.permissions.programs.always, ["git"]);
    assert_eq!(
        again.program_paths.get("git"),
        Some(&PathBuf::from("/usr/bin/git"))
    );
}

#[test]
fn a_file_root_restarts_a_running_plugin_and_not_an_idle_one() {
    let files = Permissions {
        files: FilePermissions {
            read: vec!["${workspace}".into()],
            ..FilePermissions::default()
        },
        ..Permissions::default()
    };
    let s = added_tools();
    in_state(&s, "idle");
    assert_eq!(
        block_on(s.gateway.revoke(&dev(), "tools", &files)),
        Ok(false)
    );
    assert!(s.plugins.restarts().is_empty(), "it starts reduced anyway");

    let s = added_tools();
    in_state(&s, "running");
    assert_eq!(
        block_on(s.gateway.revoke(&dev(), "tools", &files)),
        Ok(true)
    );
    assert_eq!(s.plugins.restarts(), [(dev(), "tools".to_owned())]);
    assert!(grant_of(&s).permissions.files.read.is_empty());
}

#[test]
fn an_entry_gone_since_it_was_shown_is_refused_and_takes_nothing() {
    let s = added_tools();
    let before = grant_of(&s);
    let mut both = network("https://b.example");
    both.network.push("https://gone.example".into());
    let refused = block_on(s.gateway.revoke(&dev(), "tools", &both));
    assert!(
        matches!(
            refused,
            Err(GatewayError::Refused(ChangeRefusal::GrantChanged(_)))
        ),
        "{refused:?}"
    );
    assert_eq!(grant_of(&s), before);
}

#[test]
fn revoking_nothing_or_where_it_is_not_added_is_refused() {
    let s = added_tools();
    let nothing = block_on(s.gateway.revoke(&dev(), "tools", &Permissions::default()));
    assert!(
        matches!(nothing, Err(GatewayError::Plugin(PluginError::Invalid(_)))),
        "{nothing:?}"
    );
    let not_added = block_on(
        s.gateway
            .revoke(&dev(), "demo", &network("https://a.example")),
    );
    assert!(
        matches!(
            not_added,
            Err(GatewayError::Plugin(PluginError::NotFound {
                reason: NotFoundReason::NotAdded,
                ..
            }))
        ),
        "{not_added:?}"
    );
    let ws = WorkspaceSlug::parse("nowhere").unwrap();
    let unknown = block_on(
        s.gateway
            .revoke(&ws, "tools", &network("https://a.example")),
    );
    assert!(
        matches!(
            unknown,
            Err(GatewayError::Plugin(PluginError::NotFound {
                reason: NotFoundReason::UnknownWorkspace,
                ..
            }))
        ),
        "{unknown:?}"
    );
}

#[test]
fn a_revoke_waits_for_no_other_change_of_the_workspace() {
    let s = added_tools();
    let _held = s.gateway.hold(&dev()).unwrap();
    let busy = block_on(
        s.gateway
            .revoke(&dev(), "tools", &network("https://a.example")),
    );
    assert_eq!(busy, Err(GatewayError::Busy));
}

#[test]
fn grant_changes_are_logged_once_recorded_and_refusals_leave_nothing() {
    use crate::fakes::RecordingSink;
    use crate::plugin::activity::{ActivityInterface, ActivityOutcome};
    let s = added_tools();
    let sink = Arc::new(RecordingSink::default());
    let gateway = s.gateway.clone().with_activity(sink.clone());

    let both = Permissions {
        network: vec!["https://a.example".into(), "https://b.example".into()],
        ..Permissions::default()
    };
    block_on(gateway.revoke(&dev(), "tools", &both)).unwrap();
    let logged = sink.activities();
    assert_eq!(logged.len(), 2, "one entry per entry changed");
    for a in &logged {
        assert_eq!(a.interface, ActivityInterface::Grant);
        assert_eq!(a.outcome, ActivityOutcome::Revoked);
        assert_eq!((a.plugin.as_str(), a.workspace.clone()), ("tools", dev()));
        assert_eq!(a.reason.as_deref(), Some("network"));
    }
    assert_eq!(logged[1].target, "https://b.example");

    // Refused (already gone) and empty revokes log nothing.
    assert!(block_on(gateway.revoke(&dev(), "tools", &network("https://a.example"))).is_err());
    assert!(block_on(gateway.revoke(&dev(), "tools", &Permissions::default())).is_err());
    assert_eq!(sink.activities().len(), 2);

    block_on(gateway.allow_always(
        &dev(),
        "tools",
        &Addition::Network("https://c.example".into()),
    ))
    .unwrap();
    let last = sink.activities().pop().unwrap();
    assert_eq!(last.outcome, ActivityOutcome::Allowed);
    assert_eq!(last.interface, ActivityInterface::Grant);
    assert_eq!(last.target, "https://c.example");
}

fn grant_again(items: &[&str]) -> ItemsChange {
    ItemsChange {
        grant: items.iter().map(|i| (*i).to_owned()).collect(),
        ..ItemsChange::default()
    }
}

#[test]
fn a_removed_manifest_item_is_offered_and_granted_again_with_its_program_found() {
    let s = added_tools();
    let remove = ItemsChange {
        remove: vec!["program:git".into(), "network:https://b.example".into()],
        ..ItemsChange::default()
    };
    block_on(s.gateway.change_items(&dev(), "tools", &remove)).unwrap();
    assert!(grant_of(&s).program_paths.is_empty());
    let view = s
        .gateway
        .permissions_view(&grant_of(&s), &RiskSizes::shipped());
    let mut offered: Vec<&str> = view.available.iter().map(|r| r.item.as_str()).collect();
    offered.sort_unstable();
    assert_eq!(offered, ["network:https://b.example", "program:git"]);

    let (again, _) = block_on(s.gateway.change_items(
        &dev(),
        "tools",
        &grant_again(&["program:git", "network:https://b.example"]),
    ))
    .unwrap();
    assert_eq!(again.permissions.programs.always, ["git"]);
    assert!(
        again
            .permissions
            .network
            .contains(&"https://b.example".to_owned())
    );
    assert_eq!(
        again.program_paths.get("git"),
        Some(&PathBuf::from("/usr/bin/git"))
    );
    assert!(
        s.gateway
            .permissions_view(&again, &RiskSizes::shipped())
            .available
            .is_empty()
    );
}

fn added(manifest: serde_json::Value, programs: &[(&str, &str)]) -> Setup {
    let s = setup_with(vec![manifest]);
    s.plugins.set_programs(
        programs
            .iter()
            .map(|(n, _)| ((*n).to_owned(), PathBuf::from(format!("/usr/bin/{n}"))))
            .collect(),
    );
    s.plugins.set_versions(
        programs
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect(),
    );
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    s
}

fn remove_then_grant_again(s: &Setup, item: &str) -> PluginGrant {
    let remove = ItemsChange {
        remove: vec![item.into()],
        ..ItemsChange::default()
    };
    block_on(s.gateway.change_items(&dev(), "tools", &remove)).unwrap();
    block_on(
        s.gateway
            .change_items(&dev(), "tools", &grant_again(&[item])),
    )
    .unwrap()
    .0
}

#[test]
fn grant_again_brings_back_the_manifest_declaration_of_a_program() {
    use crate::plugin::permissions::ToolHome;
    let s = added(
        json!({ "id": "tools", "name": "Tools", "version": "1.0.0", "api": 1,
            "permissions": { "programs": { "always": ["cargo>=1.70"],
                "homes": { "cargo": ["CARGO_HOME"] } } } }),
        &[("cargo", "cargo 1.80.0")],
    );
    assert_eq!(grant_of(&s).permissions.programs.homes_of("cargo").len(), 1);
    let remove = ItemsChange {
        remove: vec!["program:cargo".into()],
        ..ItemsChange::default()
    };
    block_on(s.gateway.change_items(&dev(), "tools", &remove)).unwrap();
    assert!(
        grant_of(&s)
            .permissions
            .programs
            .homes_of("cargo")
            .is_empty()
    );

    let (again, _) = block_on(s.gateway.change_items(
        &dev(),
        "tools",
        &grant_again(&["program:cargo"]),
    ))
    .unwrap();
    assert_eq!(again.permissions.programs.always, ["cargo>=1.70"]);
    assert_eq!(
        again.permissions.programs.homes_of("cargo"),
        [ToolHome::CargoHome]
    );
}

#[test]
fn grant_again_judges_a_program_against_the_manifests_version() {
    use crate::plugin::program_check::ProgramState;
    let s = added(
        json!({ "id": "tools", "name": "Tools", "version": "1.0.0", "api": 1,
            "permissions": { "programs": { "always": ["git>=2.38"] } } }),
        &[("git", "git version 2.30.0")],
    );
    let again = remove_then_grant_again(&s, "program:git");
    assert_eq!(again.permissions.programs.always, ["git>=2.38"]);
    let check = again.program_checks.iter().find(|c| c.name == "git");
    assert_eq!(check.map(|c| c.state), Some(ProgramState::TooOld));
    assert!(!again.program_paths.contains_key("git"), "too old: no path");
}

#[test]
fn a_requested_glob_is_offered_and_granted_again() {
    let s = added(
        json!({ "id": "tools", "name": "Tools", "version": "1.0.0", "api": 1,
            "permissions": ["program:git*"] }),
        &[],
    );
    let glob = "program:git*";
    let remove = ItemsChange {
        remove: vec![glob.into()],
        ..ItemsChange::default()
    };
    block_on(s.gateway.change_items(&dev(), "tools", &remove)).unwrap();
    let view = s
        .gateway
        .permissions_view(&grant_of(&s), &RiskSizes::shipped());
    let offered: Vec<&str> = view.available.iter().map(|r| r.item.as_str()).collect();
    assert_eq!(offered, [glob]);
    let (again, _) = block_on(
        s.gateway
            .change_items(&dev(), "tools", &grant_again(&[glob])),
    )
    .unwrap();
    assert!(again.granted_items().iter().any(|i| i.to_string() == glob));
}

#[test]
fn grant_again_refuses_what_the_manifest_does_not_ask_or_the_person_blocked() {
    let s = added_tools();
    let refused = |item: &str| {
        block_on(
            s.gateway
                .change_items(&dev(), "tools", &grant_again(&[item])),
        )
    };
    // Not asked by the manifest, however well formed.
    assert!(refused("program:bash").is_err());
    assert!(refused("network:https://evil.example").is_err());
    // Already granted: nothing to grant again.
    assert!(refused("program:git").is_err());
    // Blocked: unblock it first.
    let block = ItemsChange {
        block: vec!["network:https://b.example".into()],
        ..ItemsChange::default()
    };
    block_on(s.gateway.change_items(&dev(), "tools", &block)).unwrap();
    assert!(refused("network:https://b.example").is_err());
    assert!(
        !grant_of(&s)
            .permissions
            .network
            .contains(&"https://b.example".to_owned())
    );
}
