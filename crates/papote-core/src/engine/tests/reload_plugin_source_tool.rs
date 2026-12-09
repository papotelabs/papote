//! `papote.reload_plugin_source` reads a source again, or refuses one it may not read; outside a
//! workspace neither source tool exists.

use super::World;
use super::add_plugin_source_world::*;
use super::confirm_notify::result_of;
use crate::add_plugin_source::{no_default_source, not_local, outside, source_off, unknown_source};
use crate::fakes::block_on;
use crate::plugin::folder_sources::{FakeFolderSources, SourceEntry};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

/// The `.papote/plugin` folder at `version`, already the source `mine`.
fn reload_world(fake: &Arc<FakeFolderSources>) -> World {
    let w = site_world(fake);
    fake.folder(
        own_plugin(),
        Some(&manifest("site-tools", "Site tools", "0.1.0", false)),
    );
    fake.source(local("mine", &own_plugin()));
    w
}

#[test]
fn reload_reads_the_default_source_again_with_the_new_version() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    fake.folder(
        own_plugin(),
        Some(&manifest("site-tools", "Site tools", "0.2.0", false)),
    );
    call(&w, "toolu_1", RELOAD, json!({}));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Read the source mine again: site-tools 0.2.0.".into(),
            false
        )
    );
    assert_eq!(fake.reloads(), vec!["mine".to_owned()]);
    assert_eq!(confirmations(&w), 0, "no card");
}

#[test]
fn reload_reads_a_named_source() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    let other = at(ROOT, &["plugins", "deploy"]);
    fake.folder(&other, Some(&manifest("deploy", "Deploy", "3.0.0", false)));
    fake.source(local("deploy-src", &other));
    call(&w, "toolu_1", RELOAD, json!({ "source": " deploy-src " }));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Read the source deploy-src again: deploy 3.0.0.".into(),
            false
        )
    );
}

#[test]
fn reload_without_a_default_source_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    call(&w, "toolu_1", RELOAD, json!({}));
    let shown = Path::new(ROOT).join(".papote/plugin").display().to_string();
    assert_eq!(result_of(&w, "toolu_1"), (no_default_source(&shown), true));
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_of_an_unknown_source_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    call(&w, "toolu_1", RELOAD, json!({ "source": "nope" }));
    assert_eq!(result_of(&w, "toolu_1"), (unknown_source("nope"), true));
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_of_a_source_that_is_not_a_local_folder_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    fake.source(SourceEntry {
        id: "github".into(),
        name: "GitHub".into(),
        address: Some("https://github.com/me/plugins".into()),
        local_folder: false,
        enabled: true,
        derived: false,
    });
    call(&w, "toolu_1", RELOAD, json!({ "source": "github" }));
    assert_eq!(result_of(&w, "toolu_1"), (not_local("github"), true));
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_of_a_source_outside_the_workspace_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    let elsewhere = at(OTHER, &["plugin"]);
    fake.folder(&elsewhere, Some(&valid()));
    fake.source(local("elsewhere", &elsewhere));
    call(&w, "toolu_1", RELOAD, json!({ "source": "elsewhere" }));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (outside(&elsewhere.display().to_string(), ROOT), true)
    );

    // Through a link inside the workspace: still outside once resolved.
    let link = at(ROOT, &["linked"]);
    fake.link(&link, &elsewhere);
    fake.source(local("linked", &link));
    call(&w, "toolu_2", RELOAD, json!({ "source": "linked" }));
    assert_eq!(
        result_of(&w, "toolu_2"),
        (outside(&link.display().to_string(), ROOT), true)
    );

    // A network address is never read.
    fake.source(SourceEntry {
        address: Some(r"\\server\share\plugin".into()),
        ..local("share", &elsewhere)
    });
    call(&w, "toolu_3", RELOAD, json!({ "source": "share" }));
    assert_eq!(
        result_of(&w, "toolu_3"),
        (outside(r"\\server\share\plugin", ROOT), true)
    );
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_of_a_source_turned_off_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    fake.set_enabled("mine", false);
    call(&w, "toolu_1", RELOAD, json!({}));
    assert_eq!(result_of(&w, "toolu_1"), (source_off("mine"), true));
    assert!(fake.reloads().is_empty());
}

#[test]
fn reload_reports_refused_plugins_as_an_error() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    fake.refuse_reads(Some("plugin.json: the id site-tools is taken"));
    call(&w, "toolu_1", RELOAD, json!({}));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error, "{text}");
    assert_eq!(
        text,
        "Read the source mine again: no plugin was read. Refused:\n- plugin.json: the id \
         site-tools is taken"
    );
}

#[test]
fn reload_with_bad_params_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = reload_world(&fake);
    call(&w, "toolu_1", RELOAD, json!({ "id": "mine" }));
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(text.starts_with("invalid params"), "{text}");
}

// ---- Outside a workspace ----

#[test]
fn outside_a_workspace_neither_tool_exists() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    let conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let w = World { conv, ..w };
    w.provider.push_text("Hi.");
    w.send("Hello");
    let offered: Vec<String> = w
        .provider
        .requests()
        .pop()
        .unwrap()
        .tools
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert!(!offered.contains(&ADD.to_owned()), "{offered:?}");
    assert!(!offered.contains(&RELOAD.to_owned()), "{offered:?}");

    call(&w, "toolu_1", ADD, json!({}));
    call(&w, "toolu_2", RELOAD, json!({}));
    assert_eq!(
        result_of(&w, "toolu_1"),
        ("unknown tool: papote.add_plugin_source".into(), true)
    );
    assert_eq!(
        result_of(&w, "toolu_2"),
        ("unknown tool: papote.reload_plugin_source".into(), true)
    );
    assert_eq!(confirmations(&w), 0);
    assert!(fake.added().is_empty() && fake.reloads().is_empty());
}

#[test]
fn in_a_workspace_both_tools_are_offered() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    w.provider.push_text("Hi.");
    w.send("Hello");
    let offered: Vec<String> = w
        .provider
        .requests()
        .pop()
        .unwrap()
        .tools
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert!(offered.contains(&ADD.to_owned()), "{offered:?}");
    assert!(offered.contains(&RELOAD.to_owned()), "{offered:?}");
}
