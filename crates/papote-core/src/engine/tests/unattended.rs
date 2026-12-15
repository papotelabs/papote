//! The unattended run of an automation (wiki: Automated notes › A run, Unattended runs): a
//! hidden conversation no list holds, what its agent is told and offered, and a turn that
//! never waits for the person: what would ask is refused. How a run ends without a note is
//! in [`super::unattended_ends`].

use super::confirm_notify::result_of;
use super::outside::cc;
use super::outside_fake::Do;
use super::plugin_gate::{dash_found, ran};
use super::{World, engine_over, world};
use crate::automation::unattended::{
    UNATTENDED_REFUSAL, WITHHELD_TOOLS, system_block, withheld_text,
};
use crate::automation::{Automation, AutomationRef, AutomationTag, OpenedRun, RunOutcome};
use crate::card::PluginCard;
use crate::conversation::{ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::message::{Block, Message, Role};
use crate::plugin::activity::{ActivityInterface, ActivityOutcome};
use crate::plugin::confirm_ask::{ConfirmAskAnswer, ConfirmAskParams};
use crate::plugin::mcp::{ToolCard, ToolOutcome};
use crate::plugin::names::PluginId;
use crate::provider::ToolSpec;
use crate::store::Store;
use crate::tools::wire_name;
use crate::view::Topic;
use serde_json::json;
use std::sync::{Arc, Mutex};

const TITLE: &str = "Markets · 13 Dec 07:30";

fn at(w: &World) -> AutomationRef {
    AutomationRef {
        workspace: w.slug.clone(),
        plugin: PluginId::parse("dashboard").unwrap(),
        key: "p_1".into(),
    }
}

fn automation() -> Automation {
    serde_json::from_value(json!({ "key": "p_1", "title": "Markets",
        "prompt": "Recap the markets.", "agent": "assistant",
        "trigger": { "kind": "manual" }, "maxOutputKB": 64 }))
    .unwrap()
}

/// Opens a run in `w`, whose helpers then read the run's conversation.
pub(super) fn open(w: &mut World) -> OpenedRun {
    let opened = block_on(w.engine.open_unattended(&at(w), &automation(), TITLE)).unwrap();
    w.conv = opened.conversation.clone();
    opened
}

pub(super) fn run(w: &World, opened: &OpenedRun) -> RunOutcome {
    block_on(w.engine.run_unattended(opened))
}

/// The text blocks of `message`, joined.
fn text_of(message: &Message) -> String {
    let texts = message.blocks.iter().filter_map(|b| match b {
        Block::Text { text } => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

pub(super) fn failed(error: &str) -> RunOutcome {
    RunOutcome::Failed {
        error: error.to_owned(),
    }
}

/// The run's turn ended failed: stopped, its conversation ended, nothing left to answer.
pub(super) fn assert_over(w: &World, opened: &OpenedRun) {
    assert_eq!(w.turn(&opened.run).status, TurnStatus::Stopped);
    assert_eq!(w.conversation().state, ConversationState::Ended);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert!(w.sink.notifications().is_empty());
}

#[test]
fn a_run_is_a_hidden_conversation_read_only_by_its_id() {
    let mut w = world();
    w.provider.push_text("# Markets\nAll flat.");
    let opened = open(&mut w);
    let id = opened.conversation.clone();
    // Opened: the prompt is the person's message, the turn is marked, and no model ran.
    assert!(w.provider.requests().is_empty());
    let turn = w.turn(&opened.run);
    assert!(turn.unattended && turn.status == TurnStatus::Running);
    let first = &w.messages()[0];
    assert_eq!(first.role, Role::User);
    assert_eq!(text_of(first), "Recap the markets.");

    let outcome = run(&w, &opened);
    let done = RunOutcome::Done {
        text: "# Markets\nAll flat.".into(),
    };
    assert_eq!(outcome, done);
    assert_eq!(w.turn(&opened.run).status, TurnStatus::Completed);

    // Its header: the automation, Papote's title, the workspace folder, over for good.
    let conv = w.conversation();
    let tag = AutomationTag {
        plugin: PluginId::parse("dashboard").unwrap(),
        key: "p_1".into(),
    };
    assert_eq!(conv.automation, Some(tag));
    assert_eq!(conv.title, TITLE);
    assert!(!conv.own_working_folder && conv.working_folder.is_none());
    assert_eq!(conv.state, ConversationState::Ended);
    assert_eq!(
        conv.approval_mode,
        Default::default(),
        "Only most important"
    );
    let wire = serde_json::to_value(&conv).unwrap();
    assert_eq!(
        wire["automation"],
        json!({ "plugin": "dashboard", "key": "p_1" })
    );
    // No model wrote the title: nothing was noted for one.
    assert_eq!(block_on(w.engine.auto_title(&opened.run)), Ok(None));
    assert_eq!(w.provider.requests().len(), 1);

    // In no list, no topic but its own, and nothing in the bell.
    let listed = block_on(w.store.conversations(&w.slug)).unwrap();
    assert!(listed.iter().all(|c| c.id != id));
    let all = block_on(w.store.all_conversations()).unwrap();
    assert!(all.iter().all(|c| c.id != id));
    let everywhere = block_on(w.engine.conversations_snapshot()).unwrap();
    assert!(!everywhere.conversations.contains_key(&id));
    let workspace = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(!workspace.conversations.contains_key(&id));
    for (topic, op) in w.sink.ops() {
        let named = serde_json::to_string(&op).unwrap().contains(id.as_str());
        if named {
            assert_eq!(topic, Topic::Conversation(id.clone()), "{op:?}");
        }
    }
    assert!(w.sink.notifications().is_empty());
    // Readable through `conversation/<id>`, with its messages and its turn.
    let snapshot = block_on(w.engine.conversation_snapshot(&id)).unwrap();
    assert!(snapshot.conversation.automation.is_some());
    assert_eq!(snapshot.messages.len(), 2);
    assert!(snapshot.turns[&opened.run].unattended);
    // Read only: the person sends it nothing and never reopens it.
    let sent = block_on(w.engine.send(&id, "And bonds?"));
    assert!(matches!(sent, Err(EngineError::Conflict(_))), "{sent:?}");
    let reopened = block_on(w.engine.set_state(&id, ConversationState::YourTurn));
    assert!(matches!(reopened, Err(EngineError::Conflict(_))));
    // Nor changes its agent, model or title.
    let chosen = block_on(w.engine.choose(&id, &Default::default()));
    assert!(
        matches!(chosen, Err(EngineError::Conflict(_))),
        "{chosen:?}"
    );
    let renamed = block_on(w.engine.rename_conversation(&id, "Mine"));
    assert!(
        matches!(renamed, Err(EngineError::Conflict(_))),
        "{renamed:?}"
    );
    assert_eq!(w.conversation().title, TITLE);
}

#[test]
fn the_agent_is_told_of_the_run_and_offered_no_withheld_tool() {
    let mut w = world();
    w.engine = engine_over(&w.store, &w.provider, &w.sink, &w.ids, &w.clock, &w.plugins)
        .with_dev_loop(true);
    w.provider.push_text("Note.");
    let opened = open(&mut w);
    run(&w, &opened);

    let request = &w.provider.requests()[0];
    // After the agent's own instructions, with the size its plugin named.
    let block = system_block(&opened.conversation, Some(64));
    assert!(
        request.system.trim_end().ends_with(&block),
        "{}",
        request.system
    );
    assert!(block.contains("under 64 KB"));
    let own = request.system.find("## Your own instructions").unwrap();
    assert!(own < request.system.find("## Unattended run").unwrap());
    // The prompt is the only message.
    assert_eq!(request.messages.len(), 1);
    assert_eq!(text_of(&request.messages[0]), "Recap the markets.");
    // The twelve are withheld; the others stay.
    let names: Vec<&str> = request.tools.iter().map(|t| t.name.as_str()).collect();
    for withheld in WITHHELD_TOOLS {
        assert!(!names.contains(&wire_name(withheld).as_str()), "{withheld}");
    }
    for kept in ["papote__rename", "papote__guide", "papote__list_agents"] {
        assert!(names.contains(&kept), "{kept}: {names:?}");
    }
}

#[test]
fn what_the_level_would_ask_about_is_refused_as_a_deny_and_logged() {
    let mut w = world();
    w.engine = engine_over(&w.store, &w.provider, &w.sink, &w.ids, &w.clock, &w.plugins)
        .with_activity_sink(w.sink.clone());
    dash_found(&w);
    w.plugins.push(Ok(ran("Removed t_1.")));
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({ "todo": "t_1" }));
    w.provider.push_text("Could not remove it.");
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    assert_eq!(
        UNATTENDED_REFUSAL,
        "Not run: this is an unattended run, and the approval level would ask first."
    );
    assert_eq!(
        result_of(&w, "toolu_1"),
        (UNATTENDED_REFUSAL.to_owned(), true)
    );
    assert!(w.plugins.calls().is_empty(), "the tool never ran");
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
    // The run goes on, and its last message is the note.
    let done = RunOutcome::Done {
        text: "Could not remove it.".into(),
    };
    assert_eq!(outcome, done);
    assert_eq!(w.turn(&opened.run).status, TurnStatus::Completed);
    let logged = w.sink.activities();
    let entry = logged
        .iter()
        .find(|a| a.interface == ActivityInterface::Automation)
        .unwrap();
    assert_eq!(entry.target, "dash.remove_todo");
    assert_eq!(entry.plugin.as_str(), "dash");
    assert_eq!(entry.outcome, ActivityOutcome::Refused);
    assert_eq!(entry.reason.as_deref(), Some(UNATTENDED_REFUSAL));
}

#[test]
fn a_withheld_tool_asked_for_anyway_answers_an_error_and_no_card() {
    let mut w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__ask", super::ask_input());
    w.provider.push_tool_call(
        "toolu_2",
        "papote__call_agent",
        json!({ "agent": "assistant", "task": "x", "mode": "nested" }),
    );
    w.provider.push_text("Wrote it alone.");
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    assert_eq!(
        result_of(&w, "toolu_1"),
        (withheld_text("papote.ask"), true)
    );
    assert_eq!(
        result_of(&w, "toolu_2"),
        (withheld_text("papote.call_agent"), true)
    );
    assert!(w.cards().is_empty());
    assert!(matches!(outcome, RunOutcome::Done { .. }), "{outcome:?}");
}

#[test]
fn a_withheld_tool_is_refused_to_request_tool_and_never_added() {
    let mut w = world();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_tool",
        super::request_tool::request("papote.call_agent"),
    );
    w.provider.push_text("Wrote it alone.");
    let opened = open(&mut w);
    run(&w, &opened);

    assert_eq!(
        result_of(&w, "toolu_1"),
        (withheld_text("papote.call_agent"), true)
    );
    assert!(w.conversation().tool_changes.is_empty(), "nothing added");
}

#[test]
fn an_outside_agent_asking_for_a_withheld_tool_gets_an_error_answer() {
    let w = cc();
    let listed = block_on(w.engine.conversation_snapshot(&w.conv)).unwrap();
    let at = AutomationRef {
        workspace: listed.conversation.workspace.unwrap(),
        plugin: PluginId::parse("dashboard").unwrap(),
        key: "p_1".into(),
    };
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("toolu_1", "papote__ask", super::ask_input()),
        Do::EndStep,
        Do::Ask("toolu_1"),
        Do::Step,
        Do::Text("The note."),
        Do::EndStep,
        Do::Finish,
    ]);
    let opened = block_on(w.engine.open_unattended(&at, &automation(), TITLE)).unwrap();
    let outcome = block_on(w.engine.run_unattended(&opened));

    // The answer a side call gives for a tool: an error text, and the agent goes on.
    assert_eq!(
        w.agent.replies(),
        [("toolu_1".to_owned(), withheld_text("papote.ask"), true)]
    );
    let done = RunOutcome::Done {
        text: "The note.".into(),
    };
    assert_eq!(outcome, done);
    let request = &w.agent.requests()[0];
    assert!(request.tools.iter().all(|t| t.name != "papote__ask"));
    assert!(request.system.contains("## Unattended run"));
    assert_eq!(request.prompt, "Recap the markets.");
}

fn deploy_tool(w: &World) {
    w.plugins.set_tools(vec![ToolSpec {
        name: "demo__deploy".into(),
        description: "Deploys.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
}

#[test]
fn a_plugins_own_question_is_refused_with_no_card() {
    let mut w = world();
    deploy_tool(&w);
    let answers: Arc<Mutex<Vec<ConfirmAskAnswer>>> = Arc::default();
    let params = ConfirmAskParams::parse(&json!({ "action": "Deploy main",
        "target": "acme/site", "details": "Runs `deploy.yml`." }))
    .unwrap();
    w.plugins
        .set_confirm_asking(w.engine.confirm_desk(), params, answers.clone());
    w.plugins.push(Ok(ran("not deployed")));
    w.provider
        .push_tool_call("toolu_1", "demo__deploy", json!({}));
    w.provider.push_text("Nothing was deployed.");
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    let answers = answers.lock().unwrap().clone();
    assert_eq!(answers, [ConfirmAskAnswer::unattended()]);
    assert!(answers[0].unattended, "the host answers it -32001");
    assert_eq!(
        answers[0].reason.as_deref(),
        Some("nobody can answer in an unattended run")
    );
    assert!(w.cards().is_empty());
    assert!(w.sink.notifications().is_empty());
    // The plugin decided what its tool then did: its result stands.
    assert_eq!(result_of(&w, "toolu_1"), ("not deployed".into(), false));
    assert!(matches!(outcome, RunOutcome::Done { .. }));
}

#[test]
fn a_card_in_a_tools_result_makes_no_card() {
    let mut w = world();
    deploy_tool(&w);
    w.plugins.push(Ok(ToolOutcome {
        card: Some(ToolCard {
            card: PluginCard {
                kind: "deploy".into(),
                data: json!({ "state": "queued" }),
            },
            fallback: "Deploy: queued".into(),
        }),
        ..ran("Queued the deploy.")
    }));
    w.provider
        .push_tool_call("toolu_1", "demo__deploy", json!({}));
    w.provider.push_text("Queued.");
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    assert_eq!(
        result_of(&w, "toolu_1"),
        ("Queued the deploy.".into(), false)
    );
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert_eq!(
        outcome,
        RunOutcome::Done {
            text: "Queued.".into()
        }
    );
}
