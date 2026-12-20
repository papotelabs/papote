//! `papote.request_tool` and the live layer of a conversation's tools (wiki: Core tools and
//! cards › `papote.request_tool`): a request the level denies, or that a locked row holds,
//! changes nothing without the person; a tool added mid-turn is offered and used from the same
//! turn's next step; a call of a tool not offered names the way to get it; the person adds and
//! removes; a called agent never gets more than its caller, and what it gets lasts its call.

use super::World;
use super::agents::{Files, file, start_with, tool, with_agents};
use super::call_agent::call;
use super::confirm_notify::result_of;
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::conversation_tools::{ToolAction, ToolChanger, ToolOrigin, ToolScope};
use crate::fakes::block_on;
use crate::permission_items::{
    ApprovalLevel, Item, Preset, RiskSizes, Rule, Size, SizeCondition, State,
};
use crate::provider::ModelRequest;
use crate::tools::dotted_name;
use serde_json::{Value, json};
use std::sync::Arc;

const READ: &str = "papote.read_conversation";

/// `with_agents` plus `helper` (every tool), `narrow` (`files.read`, `papote.call_agent`,
/// `papote.request_tool`), `asker` (`files.read`, `papote.request_tool`) and `wide` (those of
/// `narrow` and `git.push`); the plugins offer `files.read` and `git.push`; a conversation of
/// `agent` on the level `mode`, whose custom levels are `levels`. A called agent may request
/// only what its caller has, `papote.request_tool` included.
pub(super) fn world_of(agent: &str, mode: &str, levels: &[ApprovalLevel]) -> (World, Arc<Files>) {
    let (mut w, files) = with_agents();
    let agent_file = |name: &str, tools: &str| {
        file(
            &format!(".papote/agents/{name}.md"),
            &format!("---\nname: {name}\ndescription: Works.\n{tools}---\nWork."),
        )
    };
    files.0.lock().unwrap().extend([
        agent_file("helper", ""),
        agent_file(
            "narrow",
            "tools: [files.read, papote.call_agent, papote.request_tool]\n",
        ),
        agent_file("asker", "tools: [files.read, papote.request_tool]\n"),
        agent_file(
            "wide",
            "tools: [files.read, git.push, papote.call_agent, papote.request_tool]\n",
        ),
    ]);
    let store = Arc::new(MemoryLevels::default());
    for level in levels {
        block_on(store.save_level(&super::dev_scope(), level)).unwrap();
    }
    w.engine = w
        .restarted()
        .with_agent_files(files.clone())
        .with_levels(store);
    w.plugins
        .set_tools(vec![tool("files__read"), tool("git__push")]);
    start_with(&mut w, agent);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new(mode).unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    (w, files)
}

/// A level of the person's own, `custom`: *Only most important* (Allow, but for a host) with
/// `rules` first. It asks at all, so the locked rows answer before its rules.
pub(super) fn custom(rules: &[(&str, State)]) -> ApprovalLevel {
    let mut level = ApprovalLevel::preset(Preset::OnlyMostImportant);
    level.id = "custom".into();
    level.name = "Custom".into();
    level.rules = rules
        .iter()
        .map(|(item, state)| Rule {
            item: Item::parse(item).unwrap(),
            size: SizeCondition::Any,
            state: *state,
            once_a_turn: false,
        })
        .chain(level.rules)
        .collect();
    level
}

pub(super) fn request(tool: &str) -> Value {
    json!({ "tool": tool, "reason": "to check the writer's report" })
}

pub(super) fn offered(request: &ModelRequest) -> Vec<String> {
    request.tools.iter().map(|t| dotted_name(&t.name)).collect()
}

fn confirmations(w: &World) -> usize {
    w.cards()
        .iter()
        .filter(|c| matches!(c.body, CardBody::Confirmation(_)))
        .count()
}

/// Another conversation of the workspace, with an answer to read; the conversation of the
/// world stays the world's.
fn other_conversation(w: &mut World) -> crate::ids::ConversationId {
    let mine = w.conv.clone();
    start_with(w, "helper");
    w.provider.push_text("The writer's report: all done.");
    w.send("Write the report.");
    std::mem::replace(&mut w.conv, mine)
}

#[test]
fn a_request_the_level_denies_shows_no_card_and_adds_nothing() {
    // Adding denied; calls denied, by `tool:` for a plugin's tool and by its own act for a
    // core tool.
    for (rule, tool) in [
        ("tool.add:*", READ),
        ("tool:git.push", "git.push"),
        ("settings.change:*", "papote.set_settings"),
    ] {
        let level = custom(&[(rule, State::Deny)]);
        let (w, _) = world_of("narrow", "custom", &[level]);
        w.provider
            .push_tool_call("t1", "papote__request_tool", request(tool));
        w.provider.push_text("Cannot.");
        let run = w.send("Check the writer.");

        assert_eq!(w.turn(&run).status, TurnStatus::Completed, "{rule}");
        assert_eq!(
            result_of(&w, "t1"),
            (
                format!(
                    "refused by the agent's approval level: it may not add {tool}. Only the \
                     person can change the level."
                ),
                true
            ),
            "{rule}"
        );
        assert_eq!(confirmations(&w), 0, "{rule}");
        assert!(w.conversation().tool_changes.is_empty(), "{rule}");
        assert!(!offered(&w.provider.requests()[1]).contains(&tool.to_owned()));
    }
}

#[test]
fn a_large_tool_asks_the_person_even_where_the_level_allows_adding() {
    // The locked row `tool.add:*` · large answers before the level's rules.
    let level = custom(&[("tool.add:*", State::Allow)]);
    let (w, _) = world_of("narrow", "custom", &[level]);
    w.provider
        .push_tool_call("t1", "papote__request_tool", request("papote.set_settings"));
    w.provider.push_text("Waiting.");
    let run = w.send("Change a setting.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some("papote.request_tool"));
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert!(data.details.contains("large"), "{}", data.details);
    assert!(w.conversation().tool_changes.is_empty());
}

#[test]
fn a_tool_added_mid_turn_is_offered_and_used_on_the_next_step() {
    let level = custom(&[("tool.add:*", State::Allow)]);
    let (mut w, _) = world_of("narrow", "custom", &[level]);
    let other = other_conversation(&mut w);
    let before = w.provider.requests().len();
    w.provider
        .push_tool_call("t1", "papote__request_tool", request(READ));
    w.provider.push_tool_call(
        "t2",
        "papote__read_conversation",
        json!({ "conversation": other.to_string() }),
    );
    w.provider.push_text("The report says it is done.");
    let run = w.send("Check the writer's report.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(confirmations(&w), 0, "the level lets it through");
    assert_eq!(
        result_of(&w, "t1"),
        (
            "Added: papote.read_conversation. It is available from your next step. (Not \
             asked: your approval level lets this through.)"
                .into(),
            false
        )
    );
    let requests = w.provider.requests();
    assert!(!offered(&requests[before]).contains(&READ.to_owned()));
    assert!(offered(&requests[before + 1]).contains(&READ.to_owned()));
    let (text, is_error) = result_of(&w, "t2");
    assert!(!is_error, "{text}");
    assert!(text.contains("all done"), "{text}");
    let changes = w.conversation().tool_changes;
    assert_eq!(changes.len(), 1);
    assert_eq!(
        (changes[0].tool.as_str(), changes[0].action, changes[0].by),
        (READ, ToolAction::Add, ToolChanger::Agent)
    );
    assert_eq!(changes[0].scope, ToolScope::Conversation);
    assert_eq!(
        changes[0].reason.as_deref(),
        Some("to check the writer's report")
    );
}

#[test]
fn a_confirmed_card_adds_the_tool_from_the_same_turns_next_step() {
    let (mut w, _) = world_of("narrow", "ask-large", &[]);
    let other = other_conversation(&mut w);
    w.provider
        .push_tool_call("t1", "papote__request_tool", request(READ));
    w.provider.push_tool_call(
        "t2",
        "papote__read_conversation",
        json!({ "conversation": other.to_string() }),
    );
    w.provider.push_text("Read it.");
    let run = w.send("Check the writer's report.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(
        data.action,
        "Add papote.read_conversation to this conversation"
    );
    assert!(data.details.contains("medium"), "{}", data.details);

    let answer = CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let resumed = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&resumed)).unwrap();

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        result_of(&w, "t1").0,
        "Added: papote.read_conversation. It is available from your next step."
    );
    let (text, is_error) = result_of(&w, "t2");
    assert!(!is_error && text.contains("all done"), "{text}");
}

#[test]
fn a_call_of_a_tool_not_offered_names_the_way_to_get_it() {
    let (w, _) = world_of("narrow", "ask-large", &[]);
    w.provider.push_tool_call(
        "t1",
        "papote__read_conversation",
        json!({ "conversation": "c_1" }),
    );
    w.provider
        .push_tool_call("t2", "papote__no_such_tool", json!({}));
    w.provider.push_text("Noted.");
    w.send("Check the writer.");
    assert_eq!(
        result_of(&w, "t1"),
        (
            "papote.read_conversation exists but is not available to this conversation. \
             papote__request_tool asks the person on a card."
                .into(),
            true
        )
    );
    assert_eq!(
        result_of(&w, "t2"),
        ("unknown tool: papote.no_such_tool".into(), true)
    );
}

#[test]
fn the_person_adds_and_removes_and_an_agent_cannot_undo_a_removal() {
    let (w, _) = world_of("narrow", "never", &[]);
    let view = block_on(w.engine.set_conversation_tools(
        &w.conv,
        &["git.push".into()],
        &["files.read".into()],
        false,
    ))
    .unwrap();
    let push = view.offered.iter().find(|e| e.name == "git.push").unwrap();
    assert_eq!(push.origin, Some(ToolOrigin::Added));
    assert!(view.not_offered.iter().any(|e| e.name == "files.read"));
    assert!(
        block_on(
            w.engine
                .set_conversation_tools(&w.conv, &[], &["papote.ask".into()], false)
        )
        .is_err(),
        "always present"
    );

    w.provider.push_tool_call("t1", "files__read", json!({}));
    w.provider
        .push_tool_call("t2", "papote__request_tool", request("files.read"));
    w.provider.push_text("Done.");
    w.send("Read and push.");
    assert!(offered(&w.provider.requests()[0]).contains(&"git.push".to_owned()));
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error);
    assert!(
        text.starts_with("files.read was removed from this conversation by the person at ")
            && text.ends_with("Only they can add it again."),
        "{text}"
    );
    let (text, is_error) = result_of(&w, "t2");
    assert!(
        is_error && text.starts_with("removed by the person at "),
        "{text}"
    );
}

#[test]
fn a_nested_agent_is_refused_a_tool_its_caller_lacks() {
    let (w, _) = world_of("narrow", "never", &[]);
    w.provider.push_tool_call(
        "c1",
        "papote__call_agent",
        call("asker", "Push it.", "nested"),
    );
    w.provider
        .push_tool_call("t1", "papote__request_tool", request("git.push"));
    w.provider.push_text("My caller cannot push either.");
    w.provider.push_text("Not pushed.");
    let run = w.send("Push it.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        result_of(&w, "t1"),
        (
            "git.push is not available to the agent that called you: a called agent never \
             gets more than its caller. Ask the person, or tell your caller."
                .into(),
            true
        )
    );
    assert_eq!(confirmations(&w), 0);
    assert!(w.conversation().tool_changes.is_empty());
}

#[test]
fn a_nested_agent_gets_a_tool_its_caller_has_for_that_call_only() {
    let (w, _) = world_of("wide", "never", &[]);
    // Each `asker` call: a request, a use, then an answer.
    w.provider.push_tool_call(
        "c1",
        "papote__call_agent",
        call("asker", "Push it.", "nested"),
    );
    w.provider
        .push_tool_call("t1", "papote__request_tool", request("git.push"));
    w.provider.push_tool_call("p1", "git__push", json!({}));
    w.provider.push_text("Pushed.");
    w.provider.push_tool_call(
        "c2",
        "papote__call_agent",
        call("asker", "Again.", "nested"),
    );
    w.provider.push_tool_call("p2", "git__push", json!({}));
    w.provider.push_text("Could not.");
    w.provider.push_text("Done.");
    w.send("Push twice.");

    let requests = w.provider.requests();
    assert!(
        offered(&requests[2]).contains(&"git.push".to_owned()),
        "the call's next step"
    );
    let calls = w.plugins.calls();
    assert_eq!(
        calls.len(),
        1,
        "the first call reached the plugin, the second did not"
    );
    assert_eq!((calls[0].0.as_str(), calls[0].1.as_str()), ("git", "push"));
    let changes = w.conversation().tool_changes;
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].scope, ToolScope::Turn);
    // The second call is another turn: the tool is gone.
    assert!(!offered(&requests[5]).contains(&"git.push".to_owned()));
    let (text, is_error) = result_of(&w, "p2");
    assert!(
        is_error && text.starts_with("git.push exists but"),
        "{text}"
    );
}

#[test]
fn papote_ships_sizes_for_core_tools_and_its_levels_ask_before_adding_one() {
    let sizes = RiskSizes::shipped();
    let size = |t: &str| sizes.size_of(&Item::parse(t).unwrap());
    assert_eq!(size("tool:papote.read_conversation"), Size::Medium);
    assert_eq!(size("tool.add:papote.read_conversation"), Size::Medium);
    assert_eq!(size("tool:papote.set_settings"), Size::Large);
    assert_eq!(size("tool:papote.set_agent_defaults"), Size::Large);
    assert_eq!(
        size("tool:papote.get_agent_defaults"),
        Size::Small,
        "a read"
    );
    assert_eq!(size("tool:papote.set_global_settings"), Size::Large);
    assert_eq!(size("tool:papote.set_security_settings"), Size::Large);
    assert_eq!(
        size("tool:papote.get_security_settings"),
        Size::Small,
        "a read"
    );
    assert_eq!(
        size("tool:papote.get_global_settings"),
        Size::Small,
        "a read"
    );
    assert_eq!(size("tool:papote.restart_plugin"), Size::Small, "unchanged");
    let add = Item::parse("tool.add:papote.read_conversation").unwrap();
    for preset in [Preset::AskEvery, Preset::AskForShells] {
        let state = ApprovalLevel::preset(preset)
            .decide_item(&add, &[], Size::Medium)
            .state;
        assert_eq!(state, State::Ask, "{preset:?}");
    }
    let important = ApprovalLevel::preset(Preset::OnlyMostImportant);
    assert_eq!(
        important.decide_item(&add, &[], Size::Medium).state,
        State::Allow
    );
    assert_eq!(
        important.decide_item(&add, &[], Size::Large).state,
        State::Ask,
        "locked"
    );
    // Never ask has no locked row: a large tool is added at once too.
    let never = ApprovalLevel::preset(Preset::NeverAsk);
    assert_eq!(
        never.decide_item(&add, &[], Size::Large).state,
        State::Allow
    );
}
