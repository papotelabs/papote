//! `papote.edit_conversation`: the title and the tags of any conversation of the workspace, by
//! id; refused for another workspace's, an unknown id, outside any workspace and a call that
//! changes nothing; medium, and offered only where an agent's file names it.

use super::agents::{file, start_with, with_agents};
use super::confirm_notify::result_of;
use super::request_tool::offered;
use super::tag_other::{new_conversation, other_workspace, result_in, saved, seed};
use super::{World, world};
use crate::agent_file::ToolFilter;
use crate::edit_conversation::EDIT_CONVERSATION;
use crate::permission_items::{Item, RiskSizes, Size};
use crate::tools::offered_to;
use serde_json::{Value, json};

const UNKNOWN: &str = "c_01JD3X9A2KZZZZZZZZZZZZZZZZ";

/// A conversation of the agent `agent` (`editor` names the tool, `globber` has `papote.*`,
/// `helper` every tool).
fn world_of(agent: &str) -> World {
    let (mut w, files) = with_agents();
    let agent_file = |name: &str, tools: &str| {
        file(
            &format!(".papote/agents/{name}.md"),
            &format!("---\nname: {name}\ndescription: Works.\n{tools}---\nWork."),
        )
    };
    files.0.lock().unwrap().extend([
        agent_file("editor", "tools: [papote.edit_conversation]\n"),
        agent_file("globber", "tools: [papote.*]\n"),
        agent_file("helper", ""),
    ]);
    start_with(&mut w, agent);
    w
}

fn edit(w: &World, call: &str, input: Value) {
    w.provider
        .push_tool_call(call, "papote__edit_conversation", input);
}

#[test]
fn it_changes_the_title_the_tags_or_both_of_an_unrelated_conversation() {
    let w = world_of("editor");
    let other = new_conversation(&w, Some(&w.slug));
    seed(&w, &other, "Old title", &["bug", "wip"]);
    let id = other.to_string();
    edit(
        &w,
        "t1",
        json!({ "conversation": id, "title": "Fix the runner" }),
    );
    edit(
        &w,
        "t2",
        json!({ "conversation": id, "add": ["PR merged"], "remove": ["wip"] }),
    );
    edit(
        &w,
        "t3",
        json!({ "conversation": id, "title": "Done", "add": ["done"] }),
    );
    w.provider.push_text("Edited.");
    w.send("Edit it.");

    assert_eq!(
        result_in(&w, &w.conv, "t1"),
        (
            format!("{other}: title: Fix the runner; tags: bug, wip"),
            false
        )
    );
    assert_eq!(
        result_in(&w, &w.conv, "t2"),
        (
            format!("{other}: title: Fix the runner; tags: bug, pr-merged"),
            false
        )
    );
    assert_eq!(
        result_in(&w, &w.conv, "t3"),
        (
            format!("{other}: title: Done; tags: bug, pr-merged, done"),
            false
        )
    );
    let conv = saved(&w, &other);
    assert_eq!(conv.title, "Done");
    assert_eq!(conv.tags, ["bug", "pr-merged", "done"]);
}

#[test]
fn a_call_that_changes_nothing_or_is_badly_formed_is_refused() {
    let w = world_of("editor");
    let other = new_conversation(&w, Some(&w.slug));
    seed(&w, &other, "Kept", &["a"]);
    let id = other.to_string();
    edit(&w, "t1", json!({ "conversation": id }));
    edit(&w, "t2", json!({ "conversation": id, "add": [] }));
    edit(&w, "t3", json!({ "title": "No id" }));
    edit(
        &w,
        "t4",
        json!({ "conversation": "not-an-id", "title": "x" }),
    );
    // A bad title or tag refuses the whole call: nothing is changed.
    edit(
        &w,
        "t5",
        json!({ "conversation": id, "title": "\"Quoted\"", "add": ["b"] }),
    );
    edit(
        &w,
        "t6",
        json!({ "conversation": id, "title": "Changed", "add": [" "] }),
    );
    w.provider.push_text("Refused.");
    w.send("Edit it.");

    for call in ["t1", "t2", "t3", "t4", "t5", "t6"] {
        let (text, is_error) = result_in(&w, &w.conv, call);
        assert!(
            is_error && text.contains("invalid params"),
            "{call}: {text}"
        );
    }
    let conv = saved(&w, &other);
    assert_eq!(
        (conv.title.as_str(), conv.tags.as_slice()),
        ("Kept", ["a".to_owned()].as_slice())
    );
}

#[test]
fn another_workspaces_and_unknown_conversations_are_refused_as_unknown() {
    let w = world_of("editor");
    let elsewhere = new_conversation(&w, Some(&other_workspace(&w)));
    let outside = new_conversation(&w, None);
    seed(&w, &elsewhere, "Kept", &[]);
    seed(&w, &outside, "Kept", &[]);
    let ids = [
        ("t1", elsewhere.to_string()),
        ("t2", outside.to_string()),
        ("t3", UNKNOWN.to_owned()),
    ];
    for (call, id) in &ids {
        edit(
            &w,
            call,
            json!({ "conversation": id, "title": "New", "add": ["x"] }),
        );
    }
    w.provider.push_text("Refused.");
    w.send("Edit them.");

    for (call, id) in &ids {
        let (text, is_error) = result_in(&w, &w.conv, call);
        assert!(is_error, "{call}: {text}");
        assert!(
            text.starts_with(&format!(
                "unknown conversation {id}: this workspace has none"
            )),
            "{call}: {text}"
        );
    }
    for other in [&elsewhere, &outside] {
        let conv = saved(&w, other);
        assert_eq!((conv.title.as_str(), conv.tags.len()), ("Kept", 0));
    }
}

#[test]
fn its_own_id_changes_the_calling_conversation_as_rename_and_tag_do() {
    let w = world_of("editor");
    edit(
        &w,
        "t1",
        json!({ "conversation": w.conv.to_string(), "title": "Mine", "add": ["Triage"] }),
    );
    w.provider.push_text("Edited.");
    w.send("Edit yourself.");

    assert_eq!(
        result_in(&w, &w.conv, "t1"),
        (format!("{}: title: Mine; tags: triage", w.conv), false)
    );
    let conv = w.conversation();
    assert_eq!(
        (conv.title.as_str(), conv.tags.as_slice()),
        ("Mine", ["triage".to_owned()].as_slice())
    );
}

#[test]
fn outside_any_workspace_it_is_not_offered_nor_served() {
    let w = world();
    let home = new_conversation(&w, None);
    edit(
        &w,
        "t1",
        json!({ "conversation": home.to_string(), "title": "Home" }),
    );
    w.provider.push_text("Done.");
    let run = crate::fakes::block_on(w.engine.send(&home, "Edit.")).unwrap();
    crate::fakes::block_on(w.engine.drive(&run)).unwrap();

    assert!(result_in(&w, &home, "t1").1);
    assert!(!offered(&w.provider.requests()[0]).contains(&EDIT_CONVERSATION.to_owned()));
    assert_ne!(saved(&w, &home).title, "Home");
}

#[test]
fn it_is_medium_and_offered_only_where_the_agents_file_names_it() {
    let sizes = RiskSizes::shipped();
    let size = |t: &str| sizes.size_of(&Item::parse(t).unwrap());
    assert_eq!(size("tool:papote.edit_conversation"), Size::Medium);
    assert_eq!(size("tool:papote.tag"), Size::Small);
    assert_eq!(size("tool:papote.rename"), Size::Small);

    let filter = |tools: Option<&[&str]>| {
        let tools = tools.map(|t| t.iter().map(|s| (*s).to_owned()).collect());
        ToolFilter::new(tools, Vec::new())
    };
    assert!(!offered_to(&filter(None), EDIT_CONVERSATION));
    assert!(!offered_to(&filter(Some(&["papote.*"])), EDIT_CONVERSATION));
    assert!(offered_to(
        &filter(Some(&[EDIT_CONVERSATION])),
        EDIT_CONVERSATION
    ));

    for (agent, has) in [("globber", false), ("helper", false), ("editor", true)] {
        let w = world_of(agent);
        edit(
            &w,
            "t1",
            json!({ "conversation": w.conv.to_string(), "title": "Mine" }),
        );
        w.provider.push_text("Done.");
        w.send("Go.");
        let requests = w.provider.requests();
        assert_eq!(
            offered(&requests[0]).contains(&EDIT_CONVERSATION.to_owned()),
            has,
            "{agent}"
        );
        let (text, is_error) = result_of(&w, "t1");
        assert_eq!(is_error, !has, "{agent}: {text}");
    }
}
