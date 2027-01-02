//! [`PluginGateway::new_asks`] and [`PluginGateway::dismiss_new`]: a manifest changed on disk
//! between two starts is asked for once, from the current state, and nothing is granted by it.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::tests::{Setup, dev, setup_with};
use super::*;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::grant_place::GrantPlace;
use crate::plugin::install::InstallOrigin;
use crate::plugin::manifest::parse;
use crate::plugin::permissions::Permissions;
use crate::plugin::permissions_view::ItemsChange;
use serde_json::{Value, json};

fn tools(version: &str, network: &[&str]) -> Value {
    json!({ "id": "tools", "name": "Tools", "version": version, "api": 1,
        "permissions": { "network": network } })
}

/// The plugins found as a new start reads them, with `m` in place of its id's manifest.
fn found_now(s: &Setup, m: Value) {
    let m = parse(&m.to_string()).unwrap();
    let mut found: Found = s.plugins.found();
    found.valid.retain(|v| v.id != m.id);
    found.valid.push(m);
    s.plugins.set_found(found);
}

fn grant_of(s: &Setup, id: &str) -> PluginGrant {
    let list = block_on(s.store.added_plugins(&dev())).unwrap();
    list.into_iter().find(|g| g.plugin.as_str() == id).unwrap()
}

fn add(s: &Setup, id: &str) {
    let plan = block_on(s.gateway.add_plan(&dev(), id)).unwrap();
    block_on(s.gateway.add(&dev(), id, &plan)).unwrap();
}

fn network(entries: &[&str]) -> Permissions {
    Permissions {
        network: entries.iter().map(|e| (*e).to_owned()).collect(),
        ..Permissions::default()
    }
}

/// What `new_asks` lists for `tools` in `dev`, or `None`.
fn asked(s: &Setup) -> Option<Permissions> {
    let all = block_on(s.gateway.new_asks(Some(&dev()))).unwrap();
    let tools = all.into_iter().find(|r| r.plugin.as_str() == "tools")?;
    assert_eq!(tools.ungranted.len(), 1);
    assert!(tools.held_back.is_empty());
    Some(tools.ungranted[0].permissions.clone())
}

/// `tools` 1.0.0 added asking for `a`, then a start that reads 1.1.0 asking for `more` too.
fn restarted_with(more: &[&str]) -> Setup {
    let s = setup_with(vec![tools("1.0.0", &["https://a.example"])]);
    add(&s, "tools");
    let mut wanted = vec!["https://a.example"];
    wanted.extend_from_slice(more);
    found_now(&s, tools("1.1.0", &wanted));
    block_on(s.gateway.load()).unwrap();
    s
}

#[test]
fn a_manifest_asking_more_at_the_next_start_is_listed_and_nothing_is_granted() {
    let s = setup_with(vec![tools("1.0.0", &["https://a.example"])]);
    add(&s, "tools");
    let before = grant_of(&s, "tools");
    found_now(
        &s,
        tools("1.1.0", &["https://a.example", "https://b.example"]),
    );
    block_on(s.gateway.load()).unwrap();
    assert_eq!(grant_of(&s, "tools"), before, "the load grants nothing");

    let all = block_on(s.gateway.new_asks(None)).unwrap();
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].plugin.as_str(), "tools");
    assert_eq!(all[0].version, "1.1.0");
    assert_eq!(all[0].ungranted[0].workspace, dev());
    assert_eq!(
        all[0].ungranted[0].permissions,
        network(&["https://b.example"])
    );
    let items: Vec<&str> = (all[0].ungranted[0].requests.iter())
        .map(|r| r.item.as_str())
        .collect();
    assert_eq!(items, ["network:https://b.example"]);
    // Asking again changes nothing and answers the same.
    assert_eq!(block_on(s.gateway.new_asks(None)).unwrap(), all);
    assert_eq!(grant_of(&s, "tools"), before);

    // Confirmed as shown: granted, and nothing is left to ask.
    let shown = &all[0].ungranted[0].permissions;
    block_on(s.gateway.grant_new(&dev(), "tools", shown, &[])).unwrap();
    let grant = grant_of(&s, "tools");
    assert_eq!(
        grant.permissions.network,
        ["https://a.example", "https://b.example"]
    );
    assert_eq!(grant.version, "1.1.0");
    assert_eq!(asked(&s), None);
}

#[test]
fn an_unknown_workspace_is_not_found_and_none_added_asks_nothing() {
    let s = setup_with(vec![tools("1.0.0", &["https://a.example"])]);
    assert!(block_on(s.gateway.new_asks(None)).unwrap().is_empty());
    let nope = WorkspaceSlug::parse("nope").unwrap();
    let refused = block_on(s.gateway.new_asks(Some(&nope)));
    assert!(
        matches!(refused, Err(GatewayError::Plugin(_))),
        "{refused:?}"
    );
}

#[test]
fn an_item_left_unticked_stays_quiet_and_a_new_one_is_asked() {
    let s = restarted_with(&["https://b.example"]);
    let shown = asked(&s).unwrap();
    let b = "network:https://b.example".to_owned();
    block_on(s.gateway.grant_new(&dev(), "tools", &shown, &[b])).unwrap();
    assert_eq!(
        grant_of(&s, "tools").permissions.network,
        ["https://a.example"]
    );
    assert_eq!(asked(&s), None, "left unticked: not asked again");
    block_on(s.gateway.load()).unwrap();
    assert_eq!(asked(&s), None, "nor at the next start");
    found_now(
        &s,
        tools(
            "1.2.0",
            &[
                "https://a.example",
                "https://b.example",
                "https://c.example",
            ],
        ),
    );
    block_on(s.gateway.load()).unwrap();
    assert_eq!(asked(&s), Some(network(&["https://c.example"])));
}

#[test]
fn an_item_left_unticked_at_add_is_not_asked_by_a_start() {
    let s = setup_with(vec![tools(
        "1.0.0",
        &["https://a.example", "https://b.example"],
    )]);
    let mut plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    plan.plugins[0].declined = vec!["network:https://b.example".into()];
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    assert_eq!(
        grant_of(&s, "tools").permissions.network,
        ["https://a.example"]
    );
    block_on(s.gateway.load()).unwrap();
    assert_eq!(asked(&s), None);
}

#[test]
fn a_dismissed_card_is_not_asked_again_and_grants_nothing() {
    let s = restarted_with(&["https://b.example"]);
    let before = grant_of(&s, "tools");
    let shown = asked(&s).unwrap();
    // What is not new any more (granted already) is passed over.
    let mut stale = shown.clone();
    stale.network.push("https://a.example".into());
    block_on(s.gateway.dismiss_new(&dev(), "tools", &stale)).unwrap();
    assert_eq!(asked(&s), None);
    let grant = grant_of(&s, "tools");
    assert_eq!(grant.permissions, before.permissions, "nothing granted");
    assert_eq!(grant.version, before.version, "nothing accepted");
    assert_eq!(
        grant.items.dismissed,
        [crate::permission_items::Item::parse("network:https://b.example").unwrap()]
    );
    assert_eq!(
        s.plugins.added(&dev()).last(),
        Some(&grant),
        "the host is told"
    );
    // A card shown before the dismissal can no longer grant it.
    let late = block_on(s.gateway.grant_new(&dev(), "tools", &shown, &[]));
    assert!(
        matches!(late, Err(GatewayError::Refused(ChangeRefusal::Changed(_)))),
        "{late:?}"
    );
    // Dismissing again, or for a plugin not added, changes nothing or is refused.
    block_on(s.gateway.dismiss_new(&dev(), "tools", &shown)).unwrap();
    let missing = block_on(s.gateway.dismiss_new(&dev(), "demo", &shown));
    assert!(
        matches!(missing, Err(GatewayError::Plugin(_))),
        "{missing:?}"
    );
}

#[test]
fn an_item_removed_on_the_plugins_page_is_not_asked_again() {
    let s = setup_with(vec![tools(
        "1.0.0",
        &["https://a.example", "https://b.example"],
    )]);
    add(&s, "tools");
    let change = ItemsChange {
        remove: vec!["network:https://b.example".into()],
        ..ItemsChange::default()
    };
    block_on(s.gateway.change_items(&dev(), "tools", &change)).unwrap();
    block_on(s.gateway.load()).unwrap();
    assert_eq!(asked(&s), None);
}

#[test]
fn what_a_wider_grant_covers_or_the_person_blocked_is_not_asked() {
    let s = setup_with(vec![tools("1.0.0", &["https://*.example.com"])]);
    add(&s, "tools");
    let evil = crate::permission_items::Item::parse("network:https://evil.org").unwrap();
    block_on(s.gateway.block_item(&dev(), "tools", &evil)).unwrap();
    found_now(
        &s,
        tools(
            "1.1.0",
            &[
                "https://*.example.com",
                "https://api.example.com",
                "https://evil.org",
            ],
        ),
    );
    block_on(s.gateway.load()).unwrap();
    assert_eq!(asked(&s), None);
    // A Reload answers the same.
    let reload = block_on(s.gateway.reload("tools")).unwrap();
    assert!(reload.ungranted.is_empty(), "{reload:?}");
}

#[test]
fn a_held_back_grant_is_not_asked_for() {
    let s = restarted_with(&["https://b.example"]);
    let installed = GrantPlace::Installed {
        origin: InstallOrigin::File {
            path: "elsewhere.zip".into(),
        },
    };
    s.plugins.set_plugin_place("tools", Some(installed));
    assert_eq!(asked(&s), None);
    let refused =
        block_on(
            s.gateway
                .grant_new(&dev(), "tools", &network(&["https://b.example"]), &[]),
        );
    assert!(refused.is_err(), "{refused:?}");
}

fn boxed(version: &str, network: &[&str]) -> Value {
    json!({ "id": "boxed", "name": "Boxed", "version": version, "api": 1,
        "backend": { "kind": "wasm", "component": "backend.wasm" },
        "permissions": { "network": network } })
}

#[test]
fn granting_what_is_new_never_accepts_files_an_installed_copy_got_outside_papote() {
    let s = setup_with(vec![boxed("1.0.0", &[])]);
    let installed = GrantPlace::Installed {
        origin: InstallOrigin::File {
            path: "boxed.zip".into(),
        },
    };
    s.plugins.set_plugin_place("boxed", Some(installed));
    s.plugins.set_digest("boxed", "ab12");
    add(&s, "boxed");
    // Its files and manifest changed on disk, not by an update: the start refuses them.
    s.plugins.set_digest("boxed", "ff00");
    found_now(&s, boxed("1.1.0", &["https://b.example"]));
    block_on(s.gateway.load()).unwrap();
    let all = block_on(s.gateway.new_asks(Some(&dev()))).unwrap();
    let shown = &all[0].ungranted[0].permissions;
    block_on(s.gateway.grant_new(&dev(), "boxed", shown, &[])).unwrap();
    let grant = grant_of(&s, "boxed");
    assert_eq!(grant.permissions.network, ["https://b.example"]);
    assert_eq!(
        grant.component_sha256.as_deref(),
        Some("ab12"),
        "files not accepted"
    );
    assert_eq!(grant.version, "1.0.0");
}

#[test]
fn granting_what_is_new_records_the_files_of_a_copy_read_in_place() {
    let s = setup_with(vec![boxed("1.0.0", &[])]);
    s.plugins.set_digest("boxed", "ab12");
    add(&s, "boxed");
    s.plugins.set_digest("boxed", "ff00");
    found_now(&s, boxed("1.1.0", &["https://b.example"]));
    block_on(s.gateway.load()).unwrap();
    let all = block_on(s.gateway.new_asks(None)).unwrap();
    let shown = &all[0].ungranted[0].permissions;
    block_on(s.gateway.grant_new(&dev(), "boxed", shown, &[])).unwrap();
    let grant = grant_of(&s, "boxed");
    assert_eq!(grant.component_sha256.as_deref(), Some("ff00"));
    assert_eq!(grant.version, "1.1.0");
}
