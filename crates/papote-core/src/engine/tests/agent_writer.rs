//! Papote's own agent writer in the engine: listed right after the Assistant in every workspace
//! and offered by the chip there (never on Home), run on its shipped file (its body, its tier
//! and effort, its tools as its filter), reached by `papote.call_agent` in its three modes, and
//! replaced by the workspace's override, which Customize first writes as the shipped file.

use super::agents::{start_with, tool, with_agents};
use super::confirm_notify::result_of;
use super::learn::setup;
use super::{World, world};
use crate::agent_file::{AgentOrigin, Tier, agent_writer_agent, settings_agent};
use crate::agents::{AGENT_WRITER, AGENT_WRITER_FILE, agent_writer};
use crate::card::{CardBody, TurnFailedReason};
use crate::choice::{ApprovalMode, ChoicePatch, Effort};
use crate::conversation::{Turn, TurnStatus};
use crate::fakes::block_on;
use crate::provider::ModelRequest;
use crate::store::Store;
use crate::tiers::SavedTier;
use crate::tools::dotted_name;
use serde_json::{Value, json};

/// The workspace's override of the agent writer.
const OVERRIDE: &str = ".papote/agents/overrides/papote.agent-writer.md";

fn call(task: &str, mode: &str) -> Value {
    json!({ "agent": AGENT_WRITER, "task": task, "mode": mode })
}

/// What the step `request` was offered, as dotted names.
fn offered(request: &ModelRequest) -> Vec<String> {
    request.tools.iter().map(|t| dotted_name(&t.name)).collect()
}

/// The tools of the plugins, some the agent writer's file names and some it does not.
fn plugin_tools(w: &World) {
    let names = [
        "files__read",
        "files__write",
        "git__diff",
        "git__push",
        "terminal__run",
    ];
    w.plugins.set_tools(names.map(tool).to_vec());
}

/// Maps the tier its file asks for, `best`, on the provider: without any tier mapped a turn of
/// an agent whose file names a tier waits on the `no-tier-mapped` card.
fn map_best(w: &World) {
    w.engine.provider_set().replace_saved_tiers(vec![SavedTier {
        provider: "fake".into(),
        tier: Tier::Best,
        model: "fake-model".into(),
    }]);
}

/// The layer 4 a step of the agent writer ends with, as shipped.
fn shipped_instructions() -> String {
    format!("## Your own instructions\n{}", agent_writer().body)
}

#[test]
fn every_workspace_lists_it_second_and_home_offers_the_assistant_alone() {
    // A workspace with no folder, no agent file and no plugin.
    let w = world();
    let snapshot = block_on(w.engine.agents_snapshot(&w.slug)).unwrap();
    let names: Vec<&str> = snapshot.agents.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator"
        ]
    );
    assert_eq!(snapshot.agents[2], settings_agent().entry);
    assert_eq!(
        snapshot.agents[3],
        crate::agent_file::workspace_configurator_agent().entry
    );
    let entry = &snapshot.agents[1];
    assert_eq!(entry, &agent_writer_agent().entry);
    assert_eq!(entry.origin, AgentOrigin::Papote);
    assert_eq!(entry.path, None);
    assert!(entry.loaded());

    let chip = |options: crate::choice::ChoiceOptions| -> Vec<(String, String)> {
        let pairs = options.agents.into_iter().map(|a| (a.name, a.label));
        pairs.collect()
    };
    let here = chip(block_on(w.engine.choice_options_in(Some(&w.slug))).unwrap());
    assert_eq!(
        here,
        [
            ("assistant".to_owned(), "Assistant".to_owned()),
            ("papote.agent-writer".to_owned(), "Agent writer".to_owned()),
            ("papote.settings".to_owned(), "Settings".to_owned()),
            (
                "papote.workspace-configurator".to_owned(),
                "Workspace configurator".to_owned()
            ),
        ]
    );
    // Settings › Agents: its row, resolved through its file.
    let rows = block_on(w.engine.agent_defaults(&w.slug)).unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(
        (rows[3].name.as_str(), rows[3].label.as_str()),
        ("papote.workspace-configurator", "Workspace configurator")
    );
    assert_eq!(rows[3].resolved.effort, Some(Effort::High));
    assert_eq!(
        (rows[2].name.as_str(), rows[2].label.as_str()),
        ("papote.settings", "Settings")
    );
    assert_eq!(rows[2].resolved.effort, Some(Effort::Low));
    assert_eq!(
        (rows[1].name.as_str(), rows[1].label.as_str()),
        ("papote.agent-writer", "Agent writer")
    );
    assert_eq!(rows[1].resolved.effort, Some(Effort::High));

    // Outside any workspace: the Assistant alone, and no conversation of the agent writer.
    let home = chip(block_on(w.engine.choice_options_in(None)).unwrap());
    assert_eq!(home, [("assistant".to_owned(), "Assistant".to_owned())]);
    let patch = ChoicePatch {
        agent: Some(AGENT_WRITER.into()),
        ..Default::default()
    };
    assert!(block_on(w.engine.create_conversation(None, &patch)).is_err());
}

#[test]
fn a_run_of_it_gets_its_files_body_effort_and_tools() {
    let (mut w, _) = with_agents();
    map_best(&w);
    start_with(&mut w, AGENT_WRITER);
    let conv = w.conversation();
    assert_eq!(conv.agent, "papote.agent-writer");
    assert_eq!(conv.model, "fake-model", "the tier its file names");
    assert_eq!(conv.effort, Some(Effort::High), "the file's effort");

    plugin_tools(&w);
    w.provider.push_tool_call("t1", "git__push", json!({}));
    w.provider.push_text("Written.");
    let run = w.send("Write an agent that reviews migrations.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    let request = w.provider.requests().pop().unwrap();
    assert!(
        request.system.ends_with(&shipped_instructions()),
        "{}",
        request.system
    );
    let offered = offered(&request);
    for name in [
        "files.read",
        "files.write",
        "git.diff",
        "papote.list_agents",
        "papote.guide",
        "papote.search_plugins",
        "papote.propose_plugin",
        "papote.ask",
        "papote.confirm",
        "papote.notify",
    ] {
        assert!(offered.contains(&name.to_owned()), "{name}: {offered:?}");
    }
    for name in [
        "git.push",
        "terminal.run",
        "papote.call_agent",
        "papote.run_trimmed",
        "papote.set_settings",
        "papote.read_instructions",
    ] {
        assert!(!offered.contains(&name.to_owned()), "{name}: {offered:?}");
    }
    // What its file does not name cannot be called either.
    assert!(w.plugins.calls().is_empty(), "never reached the plugin");
    let (text, is_error) = result_of(&w, "t1");
    assert!(
        is_error && text.starts_with("git.push exists but is not available to this conversation."),
        "{text}"
    );
}

#[test]
fn call_agent_reaches_it_nested_by_handoff_and_in_a_new_conversation() {
    let (mut w, _) = with_agents();
    map_best(&w);
    start_with(&mut w, "assistant");
    let never = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &never)).unwrap();

    // Nested: its own instructions, the task alone, and its last message answers the call.
    w.provider.push_tool_call(
        "t1",
        "papote__call_agent",
        call("Write a reviewer.", "nested"),
    );
    w.provider.push_text("Written: .papote/agents/reviewer.md.");
    w.provider.push_text("The agent writer wrote it.");
    let run = w.send("I need a reviewer agent.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        result_of(&w, "t1"),
        (
            "Outcome: completed\n\nWritten: .papote/agents/reviewer.md.".into(),
            false
        )
    );
    let turns = block_on(w.store.turns(&w.conv)).unwrap();
    let nested: Vec<&Turn> = turns.iter().filter(|t| t.is_nested()).collect();
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].parent.as_ref().unwrap().agent, AGENT_WRITER);
    let requests = w.provider.requests();
    assert!(
        requests[1].system.ends_with(&shipped_instructions()),
        "{}",
        requests[1].system
    );
    assert_eq!(requests[1].messages.len(), 1, "the task alone");

    // New: a conversation of it, prepared and unsent.
    w.provider.push_tool_call(
        "t2",
        "papote__call_agent",
        call("Shorten the reviewer.", "new"),
    );
    w.provider.push_text("Prepared.");
    w.send("Later, have the reviewer shortened.");
    let (text, is_error) = result_of(&w, "t2");
    assert!(!is_error, "{text}");
    let prepared = block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .find(|c| c.id != w.conv && c.agent == AGENT_WRITER)
        .expect("a conversation of the agent writer");
    assert_eq!(
        prepared.next_message.as_deref(),
        Some("Shorten the reviewer.")
    );
    assert_eq!(prepared.effort, Some(Effort::High), "the file's effort");
    // The card the person reads names it by its label; the result, read by an agent, by its name.
    let card = w
        .cards()
        .into_iter()
        .find(|c| c.tool_call_id.as_ref().is_some_and(|id| id.0 == "t2"))
        .expect("the prepared card");
    let CardBody::Notification(data) = &card.body else {
        panic!("not a notification: {card:?}")
    };
    assert_eq!(data.title, "Conversation prepared with Agent writer");
    assert!(text.contains(AGENT_WRITER), "{text}");

    // Handoff: the conversation is the agent writer's from the next step on.
    w.provider.push_tool_call(
        "t3",
        "papote__call_agent",
        call("Split the reviewer.", "handoff"),
    );
    w.provider.push_text("Splitting it.");
    w.send("Split the reviewer in two.");
    let (text, is_error) = result_of(&w, "t3");
    assert!(!is_error, "{text}");
    assert!(text.contains("You are now papote.agent-writer"), "{text}");
    let conv = w.conversation();
    assert_eq!(conv.agent, AGENT_WRITER);
    assert_eq!(conv.effort, Some(Effort::High));
    let last = w.provider.requests().pop().unwrap();
    assert!(
        last.system.ends_with(&shipped_instructions()),
        "{}",
        last.system
    );
}

/// An ordinary agent in this too: its file's tier is asked of the provider as any agent file's
/// is, so where no tier is mapped its turn waits for the person to switch model.
#[test]
fn without_any_tier_mapped_its_turn_waits_on_the_no_tier_card() {
    let (mut w, _) = with_agents();
    start_with(&mut w, AGENT_WRITER);
    let run = w.send("Write an agent.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(w.provider.requests().is_empty(), "no model call was made");
    let card = w.pending_card();
    let CardBody::TurnFailed(data) = &card.body else {
        panic!("not turn-failed: {card:?}")
    };
    assert_eq!(data.reason, TurnFailedReason::NoTierMapped);
    // The person reads it: the agent by its label.
    assert!(
        data.message
            .starts_with("Agent writer asks for the best tier"),
        "{}",
        data.message
    );
}

#[test]
fn customize_seeds_its_override_verbatim_and_the_override_then_replaces_it() {
    let (mut w, disk) = setup();
    let file = |path: &str| disk.0.lock().unwrap().get(path).cloned();
    let writer = |w: &World| block_on(w.engine.agents(&w.slug)).unwrap().remove(1);

    // Customize: the shipped file, whole, at the override's path; nothing changes yet.
    let path = block_on(w.engine.agent_override(&w.slug, AGENT_WRITER)).unwrap();
    assert_eq!(path, OVERRIDE);
    assert_eq!(file(OVERRIDE).as_deref(), Some(AGENT_WRITER_FILE));
    let seeded = writer(&w);
    assert_eq!(seeded.entry.override_path.as_deref(), Some(OVERRIDE));
    assert_eq!(seeded.entry.override_problem, None);
    assert_eq!(seeded.instructions, agent_writer().body);
    assert_eq!(seeded.filter(), agent_writer_agent().filter());

    // The workspace's own text: its description, its tools and its body replace the file's.
    let ours = "---\ndescription: Ours.\ntools: [files.read]\n---\nWrite agents our way.\n";
    disk.0.lock().unwrap().insert(OVERRIDE.into(), ours.into());
    let replaced = writer(&w);
    assert_eq!(replaced.entry.name, AGENT_WRITER);
    assert_eq!(replaced.entry.origin, AgentOrigin::Papote);
    assert_eq!(replaced.entry.description, "Ours.");
    // Asked for again, the override is opened as it is, never written over.
    let again = block_on(w.engine.agent_override(&w.slug, AGENT_WRITER)).unwrap();
    assert_eq!(again, OVERRIDE);
    assert_eq!(file(OVERRIDE).as_deref(), Some(ours));

    start_with(&mut w, AGENT_WRITER);
    plugin_tools(&w);
    w.provider.push_text("Ok.");
    w.send("Write an agent.");
    let request = w.provider.requests().pop().unwrap();
    assert!(
        request
            .system
            .ends_with("## Your own instructions\nWrite agents our way."),
        "{}",
        request.system
    );
    let mut offered = offered(&request);
    offered.sort();
    assert_eq!(
        offered,
        [
            "files.read",
            "papote.ask",
            "papote.confirm",
            "papote.notify",
            // Offered to every list that does not deny it.
            "papote.request_tool"
        ]
    );
}
