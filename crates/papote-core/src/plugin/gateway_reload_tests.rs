//! **Reload** through the gateway: the manifest is read again and put in force, no grant is
//! widened by it, and the new permissions are granted only as the person saw them.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::tests::{dev, setup_with};
use super::*;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::plugin::permissions::Permissions;
use serde_json::json;

fn tools(version: &str, network: &[&str]) -> serde_json::Value {
    json!({ "id": "tools", "name": "Tools", "version": version, "api": 1,
        "permissions": { "network": network } })
}

/// The plugins found, with `tools` as `m` now (as a rebuilt `plugin.json` reads).
fn rebuilt(s: &super::tests::Setup, m: serde_json::Value) {
    let mut found: Found = s.plugins.found();
    found.valid.retain(|v| v.id.as_str() != "tools");
    found.valid.push(parse(&m.to_string()).unwrap());
    s.plugins.set_found(found);
}

fn grant_of(s: &super::tests::Setup) -> PluginGrant {
    let list = block_on(s.store.added_plugins(&dev())).unwrap();
    list.into_iter()
        .find(|g| g.plugin.as_str() == "tools")
        .unwrap()
}

fn added_tools() -> super::tests::Setup {
    let s = setup_with(vec![tools("1.0.0", &["https://a.example"])]);
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    s
}

fn network(entries: &[&str]) -> Permissions {
    Permissions {
        network: entries.iter().map(|e| (*e).to_owned()).collect(),
        ..Permissions::default()
    }
}

#[test]
fn a_reload_rereads_then_puts_the_manifest_in_force() {
    let s = added_tools();
    rebuilt(&s, tools("1.1.0", &["https://a.example"]));
    let answer = block_on(s.gateway.reload("tools")).unwrap();
    assert_eq!(answer.plugin.as_str(), "tools");
    assert_eq!(answer.version, "1.1.0");
    assert!(answer.ungranted.is_empty());
    assert_eq!(s.plugins.reloads(), ["reread tools", "reloaded tools"]);
}

#[test]
fn a_reload_lists_new_permissions_and_grants_none() {
    let s = added_tools();
    let before = grant_of(&s);
    rebuilt(
        &s,
        tools("1.1.0", &["https://a.example", "https://b.example"]),
    );
    let answer = block_on(s.gateway.reload("tools")).unwrap();
    let new = &answer.ungranted[..];
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].workspace, dev());
    assert_eq!(new[0].permissions, network(&["https://b.example"]));
    let items: Vec<&str> = new[0].requests.iter().map(|r| r.item.as_str()).collect();
    assert_eq!(
        items,
        ["network:https://b.example"],
        "the new item, in words"
    );
    // Nothing granted: only the version whose files the grant pins is recorded.
    let mut expected = before;
    expected.version = "1.1.0".into();
    assert_eq!(grant_of(&s), expected);
}

#[test]
fn a_new_item_left_unticked_is_not_granted_and_one_not_new_cannot_be_unticked() {
    let s = added_tools();
    rebuilt(
        &s,
        tools("1.1.0", &["https://a.example", "https://b.example"]),
    );
    let answer = block_on(s.gateway.reload("tools")).unwrap();
    let shown = &answer.ungranted[0].permissions;
    // `a` was granted already: it is not one of the new items.
    let refused = block_on(s.gateway.grant_new(
        &dev(),
        "tools",
        shown,
        &["network:https://a.example".to_owned()],
    ));
    assert!(
        matches!(refused, Err(GatewayError::Plugin(_))),
        "{refused:?}"
    );
    assert_eq!(grant_of(&s).permissions.network, ["https://a.example"]);
    // `b` is new and left unticked: the version moves, `b` is not granted.
    block_on(s.gateway.grant_new(
        &dev(),
        "tools",
        shown,
        &["network:https://b.example".to_owned()],
    ))
    .unwrap();
    let grant = grant_of(&s);
    assert_eq!(grant.version, "1.1.0");
    assert_eq!(grant.permissions.network, ["https://a.example"]);
}

#[test]
fn a_plugin_added_nowhere_reloads_with_nothing_to_grant() {
    let s = setup_with(vec![tools("1.0.0", &[])]);
    rebuilt(&s, tools("2.0.0", &["https://b.example"]));
    let answer = block_on(s.gateway.reload("tools")).unwrap();
    assert!(answer.ungranted.is_empty());
    assert_eq!(s.plugins.reloads(), ["reread tools", "reloaded tools"]);
}

#[test]
fn a_reload_the_host_refuses_puts_nothing_in_force() {
    let s = added_tools();
    let refused = block_on(s.gateway.reload("nope"));
    assert!(
        matches!(refused, Err(GatewayError::Plugin(_))),
        "{refused:?}"
    );
    assert_eq!(s.plugins.reloads(), ["reread nope"]);
}

#[test]
fn granting_what_was_shown_records_it_with_the_new_version_and_restarts() {
    let s = added_tools();
    super::grant_tests::in_state(&s, "running");
    rebuilt(
        &s,
        tools("1.1.0", &["https://a.example", "https://b.example"]),
    );
    let answer = block_on(s.gateway.reload("tools")).unwrap();
    let shown = &answer.ungranted[0].permissions;
    block_on(s.gateway.grant_new(&dev(), "tools", shown, &[])).unwrap();
    let grant = grant_of(&s);
    assert_eq!(grant.version, "1.1.0");
    assert_eq!(
        grant.permissions.network,
        ["https://a.example", "https://b.example"]
    );
    assert_eq!(s.plugins.added(&dev()).last(), Some(&grant));
    assert_eq!(s.plugins.restarts(), [(dev(), "tools".to_owned())]);
    // Nothing is left to ask.
    let again = block_on(s.gateway.reload("tools")).unwrap();
    assert!(again.ungranted.is_empty());
}

#[test]
fn granting_other_than_what_is_new_is_refused_and_grants_nothing() {
    let s = added_tools();
    let before = grant_of(&s);
    rebuilt(
        &s,
        tools("1.1.0", &["https://a.example", "https://b.example"]),
    );
    block_on(s.gateway.reload("tools")).unwrap();
    // The manifest changed again since it was shown.
    rebuilt(
        &s,
        tools("1.2.0", &["https://a.example", "https://c.example"]),
    );
    let shown = network(&["https://b.example"]);
    let refused = block_on(s.gateway.grant_new(&dev(), "tools", &shown, &[]));
    assert!(
        matches!(
            refused,
            Err(GatewayError::Refused(ChangeRefusal::Changed(_)))
        ),
        "{refused:?}"
    );
    // Nothing granted: only the version the reload put in force is recorded.
    let mut expected = before;
    expected.version = "1.1.0".into();
    assert_eq!(grant_of(&s), expected);
    assert!(s.plugins.restarts().is_empty());
}

#[test]
fn granting_for_a_plugin_not_added_is_not_found() {
    let s = setup_with(vec![tools("1.0.0", &[])]);
    let refused = block_on(
        s.gateway
            .grant_new(&dev(), "tools", &Permissions::default(), &[]),
    );
    assert!(
        matches!(refused, Err(GatewayError::Plugin(_))),
        "{refused:?}"
    );
}

#[test]
fn the_workspaces_a_plugin_is_added_to_are_listed() {
    let s = added_tools();
    assert_eq!(block_on(s.gateway.added_in("tools")).unwrap(), [dev()]);
    assert!(block_on(s.gateway.added_in("demo")).unwrap().is_empty());
}

#[test]
fn granting_what_was_shown_starts_no_plugin_that_was_not_running() {
    for state in ["idle", "stopped-idle", "failed"] {
        let s = added_tools();
        rebuilt(
            &s,
            tools("1.1.0", &["https://a.example", "https://b.example"]),
        );
        let answer = block_on(s.gateway.reload("tools")).unwrap();
        super::grant_tests::in_state(&s, state);
        let shown = &answer.ungranted[0].permissions;
        block_on(s.gateway.grant_new(&dev(), "tools", shown, &[])).unwrap();
        assert_eq!(grant_of(&s).version, "1.1.0");
        // It starts with the new grant when next called.
        assert!(s.plugins.restarts().is_empty(), "{state}");
    }
}

#[test]
fn a_store_error_after_the_reread_still_puts_the_manifest_in_force() {
    let s = added_tools();
    rebuilt(&s, tools("1.1.0", &["https://a.example"]));
    s.store.fail_workspaces(true);
    assert!(matches!(
        block_on(s.gateway.reload("tools")),
        Err(GatewayError::Store(_))
    ));
    assert_eq!(s.plugins.reloads(), ["reread tools", "reloaded tools"]);
}
