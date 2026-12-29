//! `papote.add_plugin_source` refusals: every one comes before any card and saves nothing.

use super::add_plugin_source_world::*;
use super::confirm_notify::result_of;
use super::{World, world};
use crate::add_plugin_source::{
    NO_FOLDER, already_a_source, bad_manifest, missing, no_manifest, not_a_folder, outside,
};
use crate::plugin::folder_sources::{FakeFolderSources, SourceEntry};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

#[test]
fn a_folder_outside_the_workspace_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let elsewhere = at(OTHER, &["plugin"]);
    fake.folder(&elsewhere, Some(&valid()));
    let shown = elsewhere.display().to_string();
    let text = refused_add(
        &w,
        &fake,
        "toolu_abs",
        json!({ "path": elsewhere.display().to_string() }),
    );
    assert_eq!(text, outside(&shown, ROOT));

    let text = refused_add(&w, &fake, "toolu_up", json!({ "path": "../other/plugin" }));
    assert_eq!(text, outside(&shown, ROOT));
}

#[test]
fn a_link_inside_the_workspace_to_a_folder_outside_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let elsewhere = at(OTHER, &["plugin"]);
    fake.folder(&elsewhere, Some(&valid()));
    fake.link(at(ROOT, &["linked"]), &elsewhere);
    let text = refused_add(&w, &fake, "toolu_1", json!({ "path": "linked" }));
    assert_eq!(text, outside(&elsewhere.display().to_string(), ROOT));
}

#[test]
fn a_url_is_refused_as_an_address() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let text = refused_add(
        &w,
        &fake,
        "toolu_1",
        json!({ "path": "https://github.com/me/plugin" }),
    );
    assert!(text.starts_with("invalid params: path:"), "{text}");
    assert!(text.contains("is an address, not a folder"), "{text}");
}

#[test]
fn a_network_path_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    for (id, path) in [
        ("toolu_unc", r"\\server\share\plugin"),
        ("toolu_fwd", "//server/share/plugin"),
        ("toolu_verbatim", r"\\?\C:\work\site\plugin"),
    ] {
        let text = refused_add(&w, &fake, id, json!({ "path": path }));
        assert!(text.contains("network (UNC)"), "{path}: {text}");
    }
}

#[test]
fn a_missing_folder_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let text = refused_add(&w, &fake, "toolu_1", json!({ "path": "nope" }));
    let asked = Path::new(ROOT).join("nope");
    assert_eq!(text, missing(&asked.display().to_string()));
}

#[test]
fn the_default_folder_missing_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    let asked = Path::new(ROOT).join(".papote/plugin");
    assert_eq!(text, missing(&asked.display().to_string()));
}

#[test]
fn a_file_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.file(at(ROOT, &["plugin.json"]));
    let text = refused_add(&w, &fake, "toolu_1", json!({ "path": "plugin.json" }));
    let asked = Path::new(ROOT).join("plugin.json");
    assert_eq!(text, not_a_folder(&asked.display().to_string()));
}

#[test]
fn a_folder_without_plugin_json_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), None);
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, no_manifest(&own_plugin().display().to_string()));
}

#[test]
fn an_invalid_plugin_json_is_refused_with_the_manifest_error() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    let bad = json!({ "id": "Not An Id", "name": "X", "version": "1", "api": 1 }).to_string();
    let why = crate::plugin::manifest::parse(&bad)
        .unwrap_err()
        .to_string();
    fake.folder(own_plugin(), Some(&bad));
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, bad_manifest(&why));

    fake.folder(own_plugin(), Some("{ not json"));
    let why = crate::plugin::manifest::parse("{ not json")
        .unwrap_err()
        .to_string();
    let text = refused_add(&w, &fake, "toolu_2", json!({}));
    assert_eq!(text, bad_manifest(&why));
}

#[test]
fn a_folder_already_a_saved_source_is_refused_naming_it() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    fake.source(local("mine", &own_plugin()));
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, already_a_source("mine"));
    assert_eq!(fake.listed().len(), 1);
}

#[test]
fn a_folder_already_a_command_line_source_is_refused_naming_it() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    fake.source(SourceEntry {
        derived: true,
        ..local("command-line", &own_plugin())
    });
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, already_a_source("command-line"));
}

#[test]
fn a_source_reading_the_folder_through_a_link_is_a_duplicate() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    let link = at(ROOT, &["shortcut"]);
    fake.link(&link, own_plugin());
    fake.source(local("via-link", &link));
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, already_a_source("via-link"));
}

#[test]
fn a_folder_whose_plugin_id_an_installed_plugin_has_is_refused_naming_the_id() {
    use crate::add_plugin_source::id_taken;
    use crate::plugin::added::Found;
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    let installed = crate::plugin::manifest::parse(&manifest("site-tools", "Site", "1.0.0", false));
    w.plugins.set_found(Found {
        valid: vec![installed.unwrap()],
        refused: Default::default(),
    });
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, id_taken("site-tools"));
    assert!(text.contains("site-tools"));
    assert!(fake.listed().is_empty(), "nothing was added");
}

#[test]
fn a_workspace_without_a_folder_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = world();
    let w = World {
        engine: w.restarted().with_folder_sources(fake.clone()),
        ..w
    };
    let text = refused_add(&w, &fake, "toolu_1", json!({}));
    assert_eq!(text, NO_FOLDER);
    call(&w, "toolu_2", RELOAD, json!({}));
    assert_eq!(result_of(&w, "toolu_2"), (NO_FOLDER.into(), true));
}

#[test]
fn a_bad_name_is_refused() {
    let fake = Arc::new(FakeFolderSources::new());
    let w = site_world(&fake);
    fake.folder(own_plugin(), Some(&valid()));
    let text = refused_add(&w, &fake, "toolu_1", json!({ "name": "Built-in" }));
    assert!(text.starts_with("invalid params: name:"), "{text}");
    assert!(text.contains("reserved"), "{text}");
}
