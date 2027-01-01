//! An agent's `upfrontTools` in the engine: which tools of a step are marked deferred, the rest
//! of what it is offered and may call unchanged.

use super::agents::{file, start_with, tool, with_agents};
use super::world;
use crate::agent_file::assistant_agent;
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::tools::dotted_name;
use serde_json::json;

const SCOUT: &str = "---
name: scout
description: Looks around.
upfrontTools: [papote.ask, git.st*]
---
Look around.
";

/// The names of the last request's tools, those marked deferred after a `*`.
fn listed(w: &super::World) -> Vec<String> {
    let request = w.provider.requests().pop().unwrap();
    let mut names: Vec<String> = request
        .tools
        .iter()
        .map(|t| {
            format!(
                "{}{}",
                dotted_name(&t.name),
                if t.deferred { "*" } else { "" }
            )
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_with_upfront_tools_defers_the_others_but_those_their_plugin_marks() {
    let (mut w, files) = with_agents();
    files
        .0
        .lock()
        .unwrap()
        .push(file(".papote/agents/scout.md", SCOUT));
    let marks = parse(
        &json!({ "id": "files", "name": "Files", "version": "1.0.0", "api": 1,
                 "tools": { "read": { "upfront": true }, "write": { "size": "medium" } } })
        .to_string(),
    )
    .unwrap();
    let git = crate::plugin::PluginHost::found(w.plugins.as_ref()).valid;
    w.plugins.set_found(Found {
        valid: [git, vec![marks]].concat(),
        refused: Default::default(),
    });
    w.plugins.set_tools(vec![
        tool("files__read"),
        tool("files__write"),
        tool("git__status"),
        tool("git__push"),
    ]);
    start_with(&mut w, "scout");
    w.provider.push_text("Ok.");
    w.send("Look.");
    let names = listed(&w);
    for upfront in ["papote.ask", "files.read", "git.status"] {
        assert!(names.contains(&upfront.to_owned()), "{upfront}: {names:?}");
    }
    for deferred in ["papote.confirm*", "files.write*", "git.push*"] {
        assert!(
            names.contains(&deferred.to_owned()),
            "{deferred}: {names:?}"
        );
    }

    // The same tools, none deferred, for an agent whose file has no `upfrontTools`.
    start_with(&mut w, "reviewer");
    w.provider.push_text("Ok.");
    w.send("Review.");
    assert!(
        listed(&w).iter().all(|n| !n.ends_with('*')),
        "{:?}",
        listed(&w)
    );
}

#[test]
fn the_assistant_keeps_its_essentials_upfront_and_is_still_offered_every_tool() {
    // A world with no agent files: the Assistant runs on its shipped file, which names
    // `upfrontTools`; no manifest marks a tool here.
    let w = world();
    w.plugins
        .set_tools(vec![tool("files__read"), tool("git__push")]);
    w.provider.push_text("Ok.");
    w.send("Hi");
    let names = listed(&w);
    for upfront in ["papote.ask", "papote.call_agent", "papote.list_agents"] {
        assert!(names.contains(&upfront.to_owned()), "{upfront}: {names:?}");
    }
    for deferred in ["papote.confirm*", "files.read*", "git.push*"] {
        assert!(
            names.contains(&deferred.to_owned()),
            "{deferred}: {names:?}"
        );
    }
    // Every tool its filter lets through is still listed: deferring offers nothing less.
    let filter = assistant_agent().filter();
    let request = w.provider.requests().pop().unwrap();
    assert!(
        request
            .tools
            .iter()
            .all(|t| filter.allows(&dotted_name(&t.name)))
    );
}
