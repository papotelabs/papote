//! `papote.add_plugin_source` and `papote.reload_plugin_source` judge the slots the plugin lends
//! to against the plugins found ([`crate::plugin::lent_slots`]): a slot its owner does not offer,
//! or a malformed entry, refuses the call before anything changes; a slot no plugin owns is a
//! warning in the result.

use super::World;
use super::add_plugin_source_world::*;
use super::confirm_notify::result_of;
use crate::confirm::ConfirmChoice;
use crate::plugin::added::Found;
use crate::plugin::folder_sources::FakeFolderSources;
use crate::plugin::manifest::parse;
use serde_json::{Value, json};
use std::sync::Arc;

/// The workspace's plugin `site-tools`, lending `contribute`.
fn lending(contribute: Value) -> String {
    json!({ "id": "site-tools", "name": "Site tools", "description": "A test plugin.",
        "version": "0.1.0", "api": 1, "contribute": contribute })
    .to_string()
}

/// A world over `fake` where the host finds the shipped Dashboard.
fn dashboard_world(fake: &Arc<FakeFolderSources>) -> World {
    let w = site_world(fake);
    let dashboard = include_str!("../../../../../plugins/dashboard/plugin.json");
    w.plugins.set_found(Found {
        valid: vec![parse(dashboard).unwrap()],
        ..Found::default()
    });
    w
}

#[test]
fn add_refuses_a_slot_its_owner_does_not_offer_before_the_card() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = dashboard_world(&fake);
    let nope = lending(json!({ "dashboard.nope": [{ "id": "p", "view": "p.js" }] }));
    fake.folder(own_plugin(), Some(&nope));
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert!(text.contains("contribute[\"dashboard.nope\"]"), "{text}");
    assert!(text.contains("dashboard.panel"), "{text}");
    assert!(text.ends_with("Fix it, then call this again."), "{text}");
}

#[test]
fn add_warns_of_a_slot_no_plugin_owns_once_confirmed() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = dashboard_world(&fake);
    let probe = lending(json!({ "probe.slot": [] }));
    fake.folder(own_plugin(), Some(&probe));
    call(&w, "toolu_1", ADD, json!({}));
    answer(&w, ConfirmChoice::Confirm, None);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(
        text.contains("\nWarning: contribute[\"probe.slot\"]: no plugin Papote knows"),
        "{text}"
    );
    assert!(text.contains("dashboard.panel"), "{text}");
}

#[test]
fn reload_refuses_a_malformed_panel_and_reads_nothing() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = dashboard_world(&fake);
    fake.source(local("mine", &own_plugin()));
    let wide =
        lending(json!({ "dashboard.panel": [{ "id": "p", "view": "p.js", "width": "wide" }] }));
    fake.folder(own_plugin(), Some(&wide));
    call(&w, "toolu_1", RELOAD, json!({}));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert!(
        text.starts_with("The source mine was not read again"),
        "{text}"
    );
    assert!(
        text.contains("contribute[\"dashboard.panel\"][0]: \"width\" must be integer"),
        "{text}"
    );
    assert!(fake.reloads().is_empty(), "nothing read");
}

#[test]
fn reload_reads_a_valid_panel_and_warns_of_a_slot_no_plugin_owns() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = dashboard_world(&fake);
    fake.source(local("mine", &own_plugin()));
    let both = lending(json!({
        "dashboard.panel": [{ "id": "p", "view": "p.js", "width": 4 }],
        "probe.slot": [{ "id": "x" }]
    }));
    fake.folder(own_plugin(), Some(&both));
    call(&w, "toolu_1", RELOAD, json!({}));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with("Read the source mine again: site-tools 0.1.0."),
        "{text}"
    );
    assert!(
        text.contains("\nWarning: contribute[\"probe.slot\"]: no plugin Papote knows"),
        "{text}"
    );
    assert!(
        !text.contains("dashboard.panel\"]"),
        "the panel is fine: {text}"
    );
    assert_eq!(fake.reloads(), vec!["mine".to_owned()]);
}
