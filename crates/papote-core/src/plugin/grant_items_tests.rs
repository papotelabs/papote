//! A grant's Granted and Blocked lists kept with its `permissions` block ([`super`]).

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::ProgramPermissions;
use crate::time::Timestamp;
use std::collections::BTreeMap;

fn grant(permissions: Permissions) -> PluginGrant {
    PluginGrant {
        plugin: PluginId::parse("docker").unwrap(),
        version: "1.0.0".into(),
        items: GrantItems {
            granted: items_of("docker", &permissions),
            ..Default::default()
        },
        permissions,
        program_paths: BTreeMap::new(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        power: false,
        place: None,
    }
}

/// A block that grants only these network entries.
fn net(entries: &[&str]) -> Permissions {
    Permissions {
        network: entries.iter().map(|e| (*e).to_owned()).collect(),
        ..Default::default()
    }
}

fn item(text: &str) -> Item {
    Item::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn act(text: &str) -> Act {
    Act::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[test]
fn a_grant_reads_its_items_from_the_block_it_was_added_with() {
    let p = Permissions {
        network: vec!["https://ghcr.io".into()],
        programs: ProgramPermissions {
            always: vec!["docker>=24".into()],
            ..Default::default()
        },
        ..Default::default()
    };
    let g = grant(p);
    assert_eq!(g.decide(&act("network:https://ghcr.io")), Decision::Granted);
    assert_eq!(g.decide(&act("program:docker")), Decision::Granted);
    assert_eq!(
        g.decide(&act("network:https://quay.io")),
        Decision::NotListed
    );
}

#[test]
fn an_old_record_without_lists_still_grants_what_its_block_grants() {
    let mut g = grant(net(&["https://ghcr.io"]));
    g.items = GrantItems::default();
    assert_eq!(g.decide(&act("network:https://ghcr.io")), Decision::Granted);
}

#[test]
fn granting_an_item_refreshes_the_block_and_keeps_what_it_had() {
    let p = Permissions {
        programs: ProgramPermissions {
            always: vec!["git>=2.40".into()],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut g = grant(p);
    assert!(g.grant_item(item("network:https://quay.io")));
    assert!(!g.grant_item(item("network:https://quay.io")));
    assert_eq!(g.permissions.network, ["https://quay.io"]);
    assert_eq!(g.permissions.programs.always, ["git>=2.40"]);
    assert_eq!(g.decide(&act("network:https://quay.io")), Decision::Granted);
}

#[test]
fn a_glob_is_granted_in_the_list_though_the_block_cannot_say_it() {
    let mut g = grant(Permissions::default());
    assert!(g.grant_item(item("network:https://*docker.io")));
    assert!(g.permissions.network.is_empty());
    assert_eq!(
        g.decide(&act("network:https://hub.docker.io")),
        Decision::Granted
    );
    g.replace_permissions(Permissions::default());
    assert_eq!(
        g.decide(&act("network:https://hub.docker.io")),
        Decision::Granted,
        "an older writer does not drop what the block cannot say"
    );
}

#[test]
fn a_wildcard_host_reaches_the_runner_without_what_is_blocked_inside_it() {
    use crate::plugin::network::{Reach, granting};
    use crate::plugin::sandbox::{NetworkScheme, network_entries};
    let mut g = grant(Permissions::default());
    assert!(g.grant_item(item("network:https://*.githubusercontent.com")));
    assert_eq!(g.permissions.network, ["https://*.githubusercontent.com"]);
    g.block_item(item("network:https://evil.githubusercontent.com"));
    g.block_item(item("network:https://*.raw.githubusercontent.com"));
    // Less precise than the wildcard, or another scheme: no exception.
    g.block_item(item("network:*"));
    g.block_item(item("network:http://other.githubusercontent.com"));
    let entries = network_entries(&g).unwrap();
    assert_eq!(
        entries[0].except,
        ["evil.githubusercontent.com", "*.raw.githubusercontent.com"]
    );
    let https = Reach::Request(NetworkScheme::Https);
    for (host, decided) in [
        ("a.githubusercontent.com", Decision::Granted),
        ("other.githubusercontent.com", Decision::Granted),
        ("evil.githubusercontent.com", Decision::Blocked),
        ("x.raw.githubusercontent.com", Decision::Blocked),
        ("githubusercontent.com", Decision::Blocked),
    ] {
        let act = act(&format!("network:https://{host}"));
        assert_eq!(g.decide(&act), decided, "{host}");
        let reached = granting(&entries, https, host, 443).is_some();
        assert_eq!(reached, decided == Decision::Granted, "{host}");
    }
}

#[test]
fn blocked_beats_a_tie_and_a_value_beats_a_blocked_glob() {
    let mut g = grant(Permissions::default());
    g.grant_item(item("network:https://quay.io"));
    assert!(g.block_item(item("network:*")));
    assert!(!g.block_item(item("network:*")));
    assert_eq!(g.decide(&act("network:https://quay.io")), Decision::Granted);
    assert_eq!(g.decide(&act("network:https://ghcr.io")), Decision::Blocked);
    assert!(g.block_item(item("network:https://quay.io")));
    assert_eq!(g.decide(&act("network:https://quay.io")), Decision::Blocked);
    assert!(g.unblock(&item("network:https://quay.io")));
    assert!(!g.unblock(&item("network:https://quay.io")));
    assert_eq!(g.decide(&act("network:https://quay.io")), Decision::Granted);
}

#[test]
fn replacing_the_block_moves_the_list_with_it() {
    let mut g = grant(net(&["https://a.example", "https://b.example"]));
    let mut less = g.permissions.clone();
    less.network.remove(0);
    g.replace_permissions(less);
    assert_eq!(
        g.decide(&act("network:https://a.example")),
        Decision::NotListed
    );
    assert_eq!(
        g.decide(&act("network:https://b.example")),
        Decision::Granted
    );
}

#[test]
fn what_an_update_asks_is_not_offered_again_for_what_is_blocked() {
    let mut g = grant(Permissions::default());
    g.block_item(item("network:https://evil.example"));
    g.block_item(item("program:docker"));
    let asked = Permissions {
        programs: ProgramPermissions {
            always: vec!["docker>=24".into(), "git>=2.40".into()],
            detect: vec!["cargo".into()],
            ..Default::default()
        },
        ..net(&["https://evil.example", "https://ok.example"])
    };
    let left = g.unblocked(&asked);
    assert_eq!(left.network, ["https://ok.example"]);
    assert_eq!(left.programs.always, ["git>=2.40"]);
    assert_eq!(left.programs.detect, ["cargo"]);
    let plain = grant(Permissions::default());
    assert_eq!(plain.unblocked(&asked), asked);
}

#[test]
fn a_record_written_before_the_lists_reads_and_grants_what_its_block_did() {
    let json = serde_json::json!({
        "plugin": "docker", "version": "1.0.0",
        "permissions": { "network": ["https://ghcr.io"], "programs": { "always": ["docker"] } },
        "programPaths": {}, "backend": "wasm", "componentSha256": "00", "addedAt": 0
    });
    let g: PluginGrant = serde_json::from_value(json).unwrap();
    assert_eq!(g.items, GrantItems::default());
    assert_eq!(g.decide(&act("network:https://ghcr.io")), Decision::Granted);
    assert_eq!(g.decide(&act("program:docker")), Decision::Granted);
    assert_eq!(g.decide(&act("program:git")), Decision::NotListed);
}

#[test]
fn removing_the_last_grant_leaves_an_empty_list() {
    let mut g = grant(net(&["https://a.example"]));
    assert!(g.remove_granted(&item("network:https://a.example")));
    assert!(g.permissions.network.is_empty());
    assert_eq!(
        g.decide(&act("network:https://a.example")),
        Decision::NotListed
    );
}
