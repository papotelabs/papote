//! `papote.search_plugins` in a turn: offered wherever `papote.propose_plugin` is, it lists the
//! installed plugins and what the enabled sources offer, says which are added, hides
//! experimental ones while their setting is off, and still answers when the sources cannot be
//! read.

use super::agents::{file, start_with, with_agents};
use super::{World, world};
use crate::experimental::{ExperimentalFlag, ExperimentalFlags};
use crate::fakes::block_on;
use crate::message::{Block, Role};
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::offers::{FixedOffers, OfferedPlugin};
use crate::plugin::plugin_text::mark_note_within;
use crate::propose::UNKNOWN_PLUGIN_ID;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::{Value, json};
use std::sync::Arc;

const SEARCH: &str = "papote__search_plugins";

fn manifest(id: &str, extra: Value) -> Manifest {
    let mut v = json!({ "id": id, "name": id.to_uppercase(), "description": format!("The {id} plugin."),
        "version": "1.0.0", "api": 1 });
    if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
        v.extend(extra.clone());
    }
    parse(&v.to_string()).unwrap()
}

/// `files` (added) and `screenshot` installed, `lab` installed and experimental; the built-in
/// catalogue offers `files`, `git` and `rust`, the Papote catalogue `lab`.
fn marketplace(w: &mut World) {
    let files = manifest("files", json!({}));
    block_on(
        w.store
            .set_added_plugins(&w.slug, vec![PluginGrant::of(&files, Timestamp(0))]),
    )
    .unwrap();
    w.plugins.set_found(Found {
        valid: vec![
            files,
            manifest("screenshot", json!({})),
            manifest("lab", json!({ "experimental": true })),
        ],
        refused: Default::default(),
    });
    let built_in = "Papote (built in)";
    offer(
        w,
        Ok(vec![
            OfferedPlugin::fake("files", "Files", "Files.", built_in),
            OfferedPlugin::fake("git", "Git", "Commit, branch and push.", built_in),
            OfferedPlugin::fake("rust", "Rust", "rust-analyzer tools.", built_in),
            OfferedPlugin::fake("lab", "Lab", "Experiments.", "Papote catalogue"),
        ]),
    );
}

fn offer(w: &mut World, offered: Result<Vec<OfferedPlugin>, String>) {
    let fresh = w.restarted();
    let engine = std::mem::replace(&mut w.engine, fresh);
    w.engine = engine.with_plugin_offers(Arc::new(FixedOffers(offered)));
}

/// The parsed result of one `papote.search_plugins` call with `input`.
fn search(w: &World, input: Value) -> (Value, bool) {
    w.provider.push_tool_call("toolu_s", SEARCH, input);
    w.provider.push_text("OK.");
    w.send("Find a plugin.");
    let messages = w.messages();
    let tool = messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Tool)
        .unwrap();
    match tool.blocks.last().unwrap() {
        Block::ToolResult {
            content, is_error, ..
        } => (
            serde_json::from_str(content).unwrap_or(Value::String(content.clone())),
            *is_error,
        ),
        other => panic!("not a result: {other:?}"),
    }
}

fn ids(result: &Value) -> Vec<&str> {
    result["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect()
}

fn tool_names(w: &World) -> Vec<String> {
    let request = w.provider.requests().pop().unwrap();
    request.tools.into_iter().map(|t| t.name).collect()
}

#[test]
fn it_is_offered_beside_propose_plugin_in_a_workspace_only() {
    let mut w = world();
    w.provider.push_text("Hi.");
    w.send("Hello");
    let names = tool_names(&w);
    assert!(names.contains(&SEARCH.to_owned()), "{names:?}");

    let outside = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    w.conv = outside;
    w.provider.push_text("Hi.");
    w.send("Hello");
    let names = tool_names(&w);
    assert!(!names.contains(&SEARCH.to_owned()), "{names:?}");
}

#[test]
fn an_agent_allowed_to_propose_may_search_and_one_that_may_not_cannot() {
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().push(file(
        ".papote/agents/proposer.md",
        "---\nname: proposer\ndescription: Proposes.\ntools: [papote.propose_plugin]\n---\nGo.",
    ));
    start_with(&mut w, "proposer");
    w.provider.push_text("Ok.");
    w.send("Hi");
    assert!(tool_names(&w).contains(&SEARCH.to_owned()));
    let (result, is_error) = search(&w, json!({}));
    assert!(!is_error, "{result}");

    // The reviewer's file names neither tool; it may ask for one (`papote.request_tool`).
    start_with(&mut w, "reviewer");
    w.provider.push_text("Ok.");
    w.send("Hi");
    assert!(!tool_names(&w).contains(&SEARCH.to_owned()));
    let (result, is_error) = search(&w, json!({}));
    assert_eq!(
        (result, is_error),
        (
            Value::String(
                "papote.search_plugins exists but is not available to this conversation. \
                 papote__request_tool asks the person on a card."
                    .into()
            ),
            true
        )
    );
}

/// A description as the result carries it: marked as the plugin's own words, so a
/// marketplace source's text is never read as instructions.
fn marked(id: &str, description: &str) -> String {
    let text = mark_note_within(id, description, crate::instructions::DESCRIPTION_MAX);
    assert!(
        text.starts_with(&format!("[note of plugin {id}:")),
        "{text}"
    );
    text
}

#[test]
fn it_lists_installed_and_offered_plugins_with_what_is_added() {
    let mut w = world();
    marketplace(&mut w);
    let (result, is_error) = search(&w, json!({}));
    assert!(!is_error);
    assert_eq!(ids(&result), ["files", "git", "rust", "screenshot"]);
    let plugins = &result["plugins"];
    assert_eq!(
        plugins[0],
        json!({ "id": "files", "name": "FILES", "description": marked("files", "The files plugin."),
            "version": "1.0.0", "source": "Papote (built in)", "installed": true, "added": true })
    );
    assert_eq!(
        plugins[1],
        json!({ "id": "git", "name": "Git", "description": marked("git", "Commit, branch and push."),
            "version": "1.0.0", "source": "Papote (built in)", "installed": false, "added": false })
    );
    assert_eq!(plugins[3]["source"], Value::Null);
    assert!(
        result.get("note").is_none(),
        "a plugin not installed is proposed too"
    );

    let (result, _) = search(&w, json!({ "query": "Push" }));
    assert_eq!(ids(&result), ["git"]);
}

#[test]
fn experimental_plugins_are_found_only_while_their_setting_is_on() {
    let mut w = world();
    marketplace(&mut w);
    let (result, _) = search(&w, json!({ "query": "lab" }));
    assert!(ids(&result).is_empty(), "{result}");
    assert!(!result.to_string().contains("lab"), "not named: {result}");

    let flags = ExperimentalFlags::default().with(ExperimentalFlag::ExperimentalPlugins, true);
    w.engine = w.engine.with_flag_source(Arc::new(flags));
    let (result, _) = search(&w, json!({ "query": "lab" }));
    assert_eq!(ids(&result), ["lab"]);
}

#[test]
fn an_offered_only_experimental_plugin_is_neither_found_nor_proposed_while_off() {
    let mut w = world();
    marketplace(&mut w);
    let mut beta = OfferedPlugin::fake("beta", "Beta", "Not ready.", "Papote catalogue");
    beta.plugin.card.experimental = true;
    offer(&mut w, Ok(vec![beta]));
    let (result, _) = search(&w, json!({ "query": "beta" }));
    assert!(ids(&result).is_empty(), "{result}");

    w.provider.push_tool_call(
        "toolu_b",
        "papote__propose_plugin",
        json!({ "id": "beta", "reason": "Try it." }),
    );
    w.provider.push_text("OK.");
    w.send("Use beta.");
    let messages = w.messages();
    let tool = messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Tool)
        .unwrap();
    let Block::ToolResult {
        content, is_error, ..
    } = tool.blocks.last().unwrap()
    else {
        panic!("{tool:?}")
    };
    assert_eq!((content.as_str(), *is_error), (UNKNOWN_PLUGIN_ID, true));

    let flags = ExperimentalFlags::default().with(ExperimentalFlag::ExperimentalPlugins, true);
    w.engine = w.engine.with_flag_source(Arc::new(flags));
    let (result, _) = search(&w, json!({ "query": "beta" }));
    assert_eq!(ids(&result), ["beta"]);
}

#[test]
fn sources_that_cannot_be_read_still_leave_the_installed_plugins() {
    let mut w = world();
    marketplace(&mut w);
    offer(&mut w, Err("index unreadable".into()));
    let (result, is_error) = search(&w, json!({}));
    assert!(!is_error);
    assert_eq!(ids(&result), ["files", "screenshot"]);
    assert!(
        result["sourcesUnread"]
            .as_str()
            .unwrap()
            .contains("index unreadable"),
        "{result}"
    );
}

#[test]
fn bad_arguments_are_the_calls_error() {
    let w = world();
    let (result, is_error) = search(&w, json!({ "id": "git" }));
    assert!(is_error);
    assert!(result.as_str().unwrap().starts_with("invalid params"));
}

#[test]
fn an_unknown_plugin_proposed_is_sent_to_the_search() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_p",
        "papote__propose_plugin",
        json!({ "id": "rust", "reason": "Rust tools." }),
    );
    w.provider.push_text("OK.");
    w.send("Use rust.");
    let messages = w.messages();
    let tool = messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Tool)
        .unwrap();
    let Block::ToolResult {
        content, is_error, ..
    } = tool.blocks.last().unwrap()
    else {
        panic!("{tool:?}")
    };
    assert_eq!((content.as_str(), *is_error), (UNKNOWN_PLUGIN_ID, true));
    assert!(UNKNOWN_PLUGIN_ID.contains("papote__search_plugins"));
}
