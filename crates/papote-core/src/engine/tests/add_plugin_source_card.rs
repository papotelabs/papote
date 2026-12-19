//! `papote.add_plugin_source` and its card: adding shows the gate's card at every level but
//! "Never ask", read from the disk; a confirmation checks again then saves the source, which
//! `papote.search_plugins` then finds; a decline saves nothing. On "Never ask" the source is
//! added at once, unless the Always deny list refuses the tool.

use super::add_plugin_source_world::*;
use super::confirm_notify::result_of;
use crate::add_plugin_source::{POWER_LINE, already_a_source, bad_manifest};
use crate::choice::ApprovalMode;
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::engine::unasked::NOT_ASKED;
use crate::fakes::block_on;
use crate::permission_items::Item;
use crate::plugin::folder_sources::FakeFolderSources;
use serde_json::{Value, json};
use std::sync::Arc;

#[test]
fn every_approval_mode_but_never_ask_shows_the_card_and_adds_nothing_before_the_answer() {
    for m in [
        ApprovalMode::AskEvery,
        ApprovalMode::AskLarge,
        ApprovalMode::ImportantOnly,
    ] {
        let fake = Arc::new(FakeFolderSources::new());
        let w = site_world(&fake);
        fake.folder(own_plugin(), Some(&valid()));
        mode(&w, m.clone());
        call(&w, "toolu_1", ADD, json!({}));
        let data = card_data(&w);
        assert_eq!(data.source, ConfirmSource::Gate, "{m:?}");
        assert_eq!(data.why, ConfirmWhy::GrantsReach, "{m:?}");
        assert_eq!(data.tool.as_deref(), Some("papote.add_plugin_source"));
        assert!(fake.added().is_empty(), "{m:?}: nothing before the answer");
        assert!(fake.listed().is_empty(), "{m:?}");
    }
}

#[test]
fn never_ask_adds_the_source_at_once_and_says_it_was_not_asked() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    mode(&w, ApprovalMode::Never);
    call(&w, "toolu_1", ADD, json!({}));
    assert!(w.cards().is_empty(), "no card on Never ask");
    assert_eq!(fake.added(), vec![("Site tools".to_owned(), own_plugin())]);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(text.ends_with(NOT_ASKED), "{text}");
}

#[test]
fn never_ask_still_refuses_what_the_always_deny_list_holds() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    mode(&w, ApprovalMode::Never);
    let denied = vec![Item::parse("tool:papote.add_plugin_source").unwrap()];
    block_on(w.engine.save_always_deny(&w.scope(), denied)).unwrap();
    call(&w, "toolu_1", ADD, json!({}));
    assert!(w.cards().is_empty());
    assert!(fake.added().is_empty());
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert!(
        text.starts_with("refused by the agent's approval level"),
        "{text}"
    );
}

#[test]
fn the_card_names_the_folder_and_the_plugin_from_the_disk() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    let data = card_data(&w);
    assert_eq!(
        data.action,
        "Add the folder .papote/plugin as a plugin source"
    );
    let d = &data.details;
    assert!(d.contains(&own_plugin().display().to_string()), "{d}");
    assert!(d.contains("site-tools"), "{d}");
    assert!(d.contains("Site tools"), "{d}");
    assert!(d.contains("0.1.0"), "{d}");
    assert!(!d.contains(POWER_LINE), "not a power plugin: {d}");
}

#[test]
fn a_power_plugin_card_says_so() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(
        own_plugin(),
        Some(&manifest("site-tools", "Site tools", "0.1.0", true)),
    );
    call(&w, "toolu_1", ADD, json!({}));
    let d = card_data(&w).details;
    assert!(d.contains(POWER_LINE), "{d}");
}

#[test]
fn a_folder_given_relative_is_named_relative_on_the_card() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(at(ROOT, &["plugins", "deploy"]), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({ "path": "plugins/deploy/" }));
    assert_eq!(
        card_data(&w).action,
        "Add the folder plugins/deploy as a plugin source"
    );
}

// ---- The answer ----

#[test]
fn confirmed_the_source_is_saved_and_search_finds_its_plugin() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    mode(&w, ApprovalMode::ImportantOnly);
    call(&w, "toolu_1", ADD, json!({}));
    answer(&w, ConfirmChoice::Confirm, None);

    assert_eq!(fake.added(), vec![("Site tools".to_owned(), own_plugin())]);
    let listed = fake.listed();
    assert_eq!(listed.len(), 1);
    let source = &listed[0];
    assert!(source.local_folder && source.enabled && !source.derived);
    assert_eq!(
        source.address.as_deref(),
        Some(own_plugin().display().to_string().as_str())
    );

    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with(&format!("Added the source {} (\"Site tools\")", source.id)),
        "{text}"
    );
    assert!(text.contains("It offers: site-tools 0.1.0."), "{text}");
    assert!(
        text.contains("papote__propose_plugin { \"id\": \"site-tools\" }"),
        "{text}"
    );

    call(&w, "toolu_s", "papote__search_plugins", json!({}));
    let (found, is_error) = result_of(&w, "toolu_s");
    assert!(!is_error, "{found}");
    let found: Value = serde_json::from_str(&found).unwrap();
    let ids: Vec<&str> = found["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"site-tools"), "{found}");
}

#[test]
fn a_name_given_names_the_source() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({ "name": "  My plugins  " }));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(fake.added()[0].0, "My plugins");
    assert_eq!(fake.listed()[0].name, "My plugins");
}

#[test]
fn a_reserved_plugin_name_falls_back_to_the_folder_name() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(
        own_plugin(),
        Some(&manifest("site-tools", "Papote", "0.1.0", false)),
    );
    call(&w, "toolu_1", ADD, json!({}));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(fake.added()[0].0, "plugin");
}

#[test]
fn a_refused_first_read_is_an_error_naming_why() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    fake.refuse_reads(Some("the id site-tools is taken by another source"));
    answer(&w, ConfirmChoice::Confirm, None);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert!(text.contains("site-tools was not read"), "{text}");
    assert!(
        text.contains("the id site-tools is taken by another source"),
        "{text}"
    );
    assert!(text.contains("papote__reload_plugin_source"), "{text}");
    assert_eq!(fake.listed().len(), 1, "the source itself was saved");
}

#[test]
fn declined_nothing_is_saved_and_the_reason_is_the_error() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    answer(&w, ConfirmChoice::Decline, Some("Not this one."));
    assert!(fake.added().is_empty());
    assert!(fake.listed().is_empty());
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(text.contains("papote.add_plugin_source"), "{text}");
    assert!(text.contains("Not this one."), "{text}");
}

#[test]
fn a_folder_that_became_a_source_while_the_card_waited_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    fake.source(local("added-meanwhile", &own_plugin()));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (already_a_source("added-meanwhile"), true)
    );
    assert!(fake.added().is_empty());
    assert_eq!(fake.listed().len(), 1);
}

#[test]
fn a_plugin_json_broken_while_the_card_waited_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", ADD, json!({}));
    fake.folder(own_plugin(), Some("{"));
    answer(&w, ConfirmChoice::Confirm, None);
    let why = crate::plugin::manifest::parse("{").unwrap_err().to_string();
    assert_eq!(result_of(&w, "toolu_1"), (bad_manifest(&why), true));
    assert!(fake.added().is_empty());
    assert!(fake.listed().is_empty());
}

// ---- Reload ----
