//! `papote.find_place` in a turn: offered in and outside a workspace, no card; in a workspace it
//! adds the places of the plugins added there (not those only installed), leaving out a tab
//! whose `when` is false now; outside one, only the shell's places that need no workspace.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::fakes::block_on;
use crate::find_place::NO_MATCH;
use crate::plugin::PluginHost;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::view::PluginsSnapshot;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::{Value, json};

const FIND: &str = "papote__find_place";

fn manifest(id: &str, tabs: Value) -> Manifest {
    let m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1,
        "contribute": { "shell.tab": tabs } });
    parse(&m.to_string()).unwrap_or_else(|e| panic!("{e}"))
}

/// `runner` added, with a tab always shown and one shown only with a `Cargo.toml`, which the
/// workspace lacks; `notes` installed but not added.
fn world_with_plugins() -> World {
    let w = world();
    let runner = manifest(
        "runner",
        json!([
            { "id": "runner", "title": "Runner", "view": "r.js",
              "places": [{ "anchor": "add-script", "title": "Add a script" }] },
            { "id": "cargo", "title": "Cargo", "view": "c.js",
              "when": { "workspaceHas": ["Cargo.toml"] },
              "places": [{ "anchor": "build-script", "title": "Build script" }] }
        ]),
    );
    let notes = manifest(
        "notes",
        json!([{ "id": "notes", "title": "Notes", "view": "n.js",
            "places": [{ "anchor": "new-script", "title": "New script note" }] }]),
    );
    let added = vec![PluginGrant::of(&runner, Timestamp(0))];
    block_on(w.store.set_added_plugins(&w.slug, added.clone())).unwrap_or_else(|e| panic!("{e}"));
    w.plugins.set_added(&w.slug, added);
    w.plugins.set_found(Found {
        valid: vec![runner, notes],
        refused: Default::default(),
    });
    let view = json!({
        "id": "runner", "name": "runner", "version": "1.0.0", "description": "",
        "keywords": [], "warnings": [], "added": null, "host": [], "unusableHere": [],
        "requiredBy": [], "state": "idle", "error": null, "tabs": [], "status": [],
        "cards": [], "panes": [], "commands": [], "menus": [], "viewers": [], "search": [],
        "links": [], "workspaceHas": { "Cargo.toml": false }, "settings": null
    });
    let snapshot: PluginsSnapshot =
        serde_json::from_value(json!({ "plugins": { "runner": view } }))
            .unwrap_or_else(|e| panic!("{e}"));
    w.plugins.set_snapshot(snapshot);
    w
}

fn outside(w: World) -> World {
    let conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap_or_else(|e| panic!("{e}"))
        .id;
    World { conv, ..w }
}

/// Calls the tool with `input` as the call `id`, then answers "Done."; the result as JSON, and
/// whether it was offered.
fn find(w: &World, id: &str, input: Value) -> (Value, bool) {
    w.provider.push_tool_call(id, FIND, input);
    w.provider.push_text("Done.");
    w.send("Where is it?");
    let offered = w
        .provider
        .requests()
        .last()
        .is_some_and(|r| r.tools.iter().any(|t| t.name == FIND));
    let (content, is_error) = result_of(w, id);
    assert!(!is_error, "{content}");
    let json = serde_json::from_str(&content).unwrap_or_else(|e| panic!("{e}: {content}"));
    (json, offered)
}

fn ids(answer: &Value) -> Vec<String> {
    answer["places"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["id"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn in_a_workspace_it_lists_the_added_plugins_places_with_links_for_it() {
    let w = world_with_plugins();
    let (answer, offered) = find(&w, "toolu_1", json!({ "query": "script" }));
    assert!(offered);
    assert!(w.cards().is_empty(), "no card");
    assert_eq!(ids(&answer), ["runner.add-script"], "{answer}");
    let slug = w.slug.as_str();
    assert_eq!(
        answer["places"][0]["link"],
        format!("show:/w/{slug}/runner#runner.add-script")
    );
    let (answer, _) = find(&w, "toolu_2", json!({ "query": "approval levels" }));
    assert_eq!(
        answer["places"][0]["link"],
        format!("show:/settings/security/approval-levels?ws={slug}#approval-levels")
    );
}

#[test]
fn outside_a_workspace_it_is_offered_with_the_shells_places_only() {
    let w = outside(world_with_plugins());
    let (answer, offered) = find(&w, "toolu_1", json!({ "query": "script" }));
    assert!(offered);
    assert_eq!(answer, json!({ "places": [], "note": NO_MATCH }));
    let (answer, _) = find(&w, "toolu_2", json!({ "query": "home prompt" }));
    assert_eq!(answer["places"][0]["link"], "show:/#home-prompt");
    let (answer, _) = find(&w, "toolu_3", json!({ "query": "approval levels" }));
    assert!(
        !ids(&answer).iter().any(|id| id.contains("approval")),
        "{answer}"
    );
}

#[test]
fn a_bad_query_is_an_error_for_the_model() {
    let w = world_with_plugins();
    w.provider
        .push_tool_call("toolu_1", FIND, json!({ "query": "a ".repeat(13) }));
    w.provider.push_text("Done.");
    w.send("Where?");
    let (content, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && content.contains("12 words"), "{content}");
}
