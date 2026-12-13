//! The person's side of a conversation's tools (wiki: Conversations and agents › Tools of a
//! conversation), the cases a review found: a change handed to a running loop is seen by the
//! next one, a write to the agent's file is all or none, the origin of an added tool is the
//! conversation's own change, and what the list says of a core tool's calls is the check the
//! engine runs on them.

use super::World;
use super::agents::{start_with, tool, with_agents};
use super::both;
use super::call_agent::call;
use super::learn::Disk;
use super::request_tool::{custom, offered, request, world_of};
use crate::card::CardBody;
use crate::conversation_tools::{ToolAction, ToolChanger, ToolOrigin, ToolScope};
use crate::fakes::{Script, block_on};
use crate::permission_items::{Item, Rule, SizeCondition, State};
use crate::provider::ProviderEvent;
use serde_json::json;
use std::sync::Arc;

const NARROW: &str = ".papote/agents/narrow.md";
const SET_SETTINGS: &str = "papote.set_settings";

#[test]
fn removing_a_tool_added_while_a_turn_runs_undoes_the_add() {
    let (w, _) = world_of("narrow", "never", &[]);
    // The first step waits once before answering: both changes get in then.
    w.provider.push(Script::Paused(vec![
        Ok(ProviderEvent::ToolCall {
            id: "f1".into(),
            name: "files__read".into(),
            input: json!({}),
        }),
        Ok(ProviderEvent::Finished("tool_use".into())),
    ]));
    w.provider.push_text("Read.");
    let run = block_on(w.engine.send(&w.conv, "Read it.")).unwrap();
    let push = || vec!["git.push".to_owned()];
    let (driven, views) = both(w.engine.drive(&run), async {
        let added = w
            .engine
            .set_conversation_tools(&w.conv, &push(), &[], false)
            .await;
        let removed = w
            .engine
            .set_conversation_tools(&w.conv, &[], &push(), false)
            .await;
        (added, removed)
    });
    driven.unwrap();
    let (added, removed) = (views.0.unwrap(), views.1.unwrap());
    assert!(added.offered.iter().any(|e| e.name == "git.push"));
    assert!(
        !removed.offered.iter().any(|e| e.name == "git.push"),
        "the list after reads the add handed to the loop"
    );

    let requests = w.provider.requests();
    assert!(!offered(&requests[1]).contains(&"git.push".to_owned()));
    let changes = w.conversation().tool_changes;
    let actions: Vec<_> = changes
        .iter()
        .map(|c| (c.tool.as_str(), c.action))
        .collect();
    assert_eq!(
        actions,
        [
            ("git.push", ToolAction::Add),
            ("git.push", ToolAction::Remove)
        ]
    );
    let after = block_on(w.engine.conversation_tools(&w.conv)).unwrap();
    assert!(!after.offered.iter().any(|e| e.name == "git.push"));
}

/// The world's workspace with `narrow`'s file on `disk`, the plugins offering `files.read`,
/// `files.write` and `git.push`, and a conversation of `narrow`.
fn on_disk(narrow: &str) -> (World, Arc<Disk>) {
    let (mut w, _) = with_agents();
    let disk = Arc::new(Disk::default());
    disk.0.lock().unwrap().insert(NARROW.into(), narrow.into());
    w.engine = w.restarted().with_agent_files(disk.clone());
    w.plugins.set_tools(vec![
        tool("files__read"),
        tool("files__write"),
        tool("git__push"),
    ]);
    start_with(&mut w, "narrow");
    (w, disk)
}

#[test]
fn a_file_edit_refused_for_one_tool_writes_none() {
    let text = "---\nname: narrow\ndescription: Works.\ntools: [files.read, \
                papote.request_tool]\ndisallowedTools: [git.*]\n---\nWork.";
    let (w, disk) = on_disk(text);
    let before = block_on(w.engine.conversation_tools(&w.conv)).unwrap();
    assert!(before.file_writable);

    let result = block_on(w.engine.set_conversation_tools(
        &w.conv,
        &["files.write".into(), "git.push".into()],
        &[],
        true,
    ));
    let err = result.unwrap_err().to_string();
    assert!(err.contains("through a pattern"), "{err}");
    assert_eq!(
        disk.0.lock().unwrap().get(NARROW).map(String::as_str),
        Some(text),
        "files.write was not written either"
    );
    assert!(w.conversation().tool_changes.is_empty());

    // Each alone: the file gives `files.write`.
    block_on(
        w.engine
            .set_conversation_tools(&w.conv, &["files.write".into()], &[], true),
    )
    .unwrap();
    let after = disk.0.lock().unwrap().get(NARROW).cloned().unwrap();
    assert!(after.contains("files.write"), "{after}");
}

#[test]
fn a_called_agents_add_for_its_turn_does_not_name_who_added_the_tool() {
    let (w, _) = world_of("narrow", "never", &[]);
    block_on(
        w.engine
            .set_conversation_tools(&w.conv, &["git.push".into()], &[], false),
    )
    .unwrap();
    w.provider.push_tool_call(
        "c1",
        "papote__call_agent",
        call("asker", "Push it.", "nested"),
    );
    w.provider
        .push_tool_call("t1", "papote__request_tool", request("git.push"));
    w.provider.push_text("Added.");
    w.provider.push_text("Done.");
    w.send("Push it.");

    let scopes: Vec<_> = w
        .conversation()
        .tool_changes
        .iter()
        .map(|c| (c.by, c.scope))
        .collect();
    assert_eq!(
        scopes,
        [
            (ToolChanger::Person, ToolScope::Conversation),
            (ToolChanger::Agent, ToolScope::Turn)
        ]
    );
    let view = block_on(w.engine.conversation_tools(&w.conv)).unwrap();
    let push = view.offered.iter().find(|e| e.name == "git.push").unwrap();
    assert_eq!(push.origin, Some(ToolOrigin::Added));
    let change = push.change.as_ref().unwrap();
    assert_eq!(
        (change.by, change.scope),
        (ToolChanger::Person, ToolScope::Conversation)
    );
}

#[test]
fn a_core_tools_calls_are_judged_by_its_own_act_not_by_tool() {
    // Every `tool:` call allowed, every change of a setting asked.
    let level = custom(&[("tool:*", State::Allow), ("settings.change:*", State::Ask)]);
    let (w, _) = world_of("narrow", "custom", &[level]);
    let view = block_on(w.engine.conversation_tools(&w.conv)).unwrap();
    let entry = |name: &str| {
        view.not_offered
            .iter()
            .chain(&view.offered)
            .find(|e| e.name == name)
            .unwrap()
            .call
    };
    assert_eq!(entry(SET_SETTINGS), State::Ask, "settings.change asks");
    assert_eq!(entry("git.push"), State::Allow, "tool:*");
    assert_eq!(entry("papote.get_settings"), State::Allow, "not judged");

    // The request card says what judges the calls: the locked row asks before adding a
    // large tool.
    w.provider
        .push_tool_call("t1", "papote__request_tool", request(SET_SETTINGS));
    w.provider.push_text("Waiting.");
    w.send("Change a setting.");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert!(
        data.details.contains(
            "At your approval level each call is judged by what it does (`settings.change:…`)."
        ),
        "{}",
        data.details
    );
    assert!(!data.details.contains("without asking"), "{}", data.details);
}

#[test]
fn a_level_denying_large_tool_calls_does_not_deny_a_large_core_tool() {
    // `tool:*` · large → Deny: `papote.set_settings` is large, but its calls are judged as
    // `settings.change`, which this level allows.
    let mut level = custom(&[]);
    level.rules.insert(
        0,
        Rule {
            item: Item::parse("tool:*").unwrap(),
            size: SizeCondition::Large,
            state: State::Deny,
            once_a_turn: false,
        },
    );
    let (w, _) = world_of("narrow", "custom", &[level]);
    let view =
        block_on(
            w.engine
                .set_conversation_tools(&w.conv, &[SET_SETTINGS.into()], &[], false),
        )
        .unwrap();
    let entry = view
        .offered
        .iter()
        .find(|e| e.name == SET_SETTINGS)
        .unwrap();
    assert_eq!(entry.call, State::Allow);
    assert_eq!(entry.origin, Some(ToolOrigin::Added));
}
