//! The list a step is served and `papote.request_tool`'s "already available" never disagree:
//! one function cuts both from the tools of the place (`Engine::tools_split`). For
//! `papote.send_message`, with and without a turn starter, named and not named; for a name no
//! tool of the place has, which an agent with every tool was once told it already had (its
//! filter lets any name through); and on an outside agent, whose next segment lists a tool the
//! person confirmed.

use super::World;
use super::agents::{file, start_with, with_agents};
use super::confirm_notify::result_of;
use super::outside::cc;
use super::outside_fake::Do;
use super::request_tool::{offered, request};
use super::send_message::{SEND, Started, answer, settle};
use crate::approval_levels::MemoryLevels;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::request_tool::already_text;
use crate::tools::dotted_name;
use std::sync::Arc;

const ADDED: &str = "Added: papote.send_message. It is available from your next step.";

/// A conversation on *Only most important* of `named` (its file names the tool and
/// `papote.request_tool`), `unnamed` (`papote.request_tool` alone) or `helper` (every tool),
/// over an engine with a turn starter or without.
fn world_of(agent: &str, starter: bool) -> World {
    let (mut w, files) = with_agents();
    let agent_file = |name: &str, tools: &str| {
        file(
            &format!(".papote/agents/{name}.md"),
            &format!("---\nname: {name}\ndescription: Works.\n{tools}---\nWork."),
        )
    };
    files.0.lock().unwrap().extend([
        agent_file(
            "named",
            "tools: [papote.request_tool, papote.send_message]\n",
        ),
        agent_file("unnamed", "tools: [papote.request_tool]\n"),
        agent_file("helper", ""),
    ]);
    let engine = w
        .restarted()
        .with_agent_files(files)
        .with_levels(Arc::new(MemoryLevels::default()));
    w.engine = if starter {
        engine.with_turn_starter(Arc::new(Started::default()))
    } else {
        engine
    };
    start_with(&mut w, agent);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("important-only").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w
}

#[test]
fn the_served_list_and_request_tool_agree_on_send_message() {
    for (starter, agent) in [
        (true, "named"),
        (true, "unnamed"),
        (false, "named"),
        (false, "unnamed"),
    ] {
        let case = format!("starter: {starter}, agent: {agent}");
        let w = world_of(agent, starter);
        w.provider
            .push_tool_call("r1", "papote__request_tool", request(SEND));
        w.provider.push_text("Noted.");
        let run = w.send("Get the tool.");
        let served = offered(&w.provider.requests()[0]).contains(&SEND.to_owned());
        assert_eq!(served, starter && agent == "named", "{case}");

        match (starter, agent) {
            // Served, and said to be.
            (true, "named") => {
                assert_eq!(result_of(&w, "r1"), (already_text(SEND), true), "{case}");
            }
            // Not named: never "already available". The person is asked (a large tool), and
            // what they confirm is served from the next step, then said to be offered.
            (true, _) => {
                assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "{case}");
                let card = w.pending_card();
                settle(&w, &card, &answer(ConfirmChoice::Confirm, None));
                assert_eq!(result_of(&w, "r1"), (ADDED.into(), false), "{case}");
                assert!(
                    offered(&w.provider.requests()[1]).contains(&SEND.to_owned()),
                    "{case}: the next step"
                );
                let next = w.provider.requests().len();
                w.provider
                    .push_tool_call("r2", "papote__request_tool", request(SEND));
                w.provider.push_text("Have it.");
                w.send("Again.");
                assert!(offered(&w.provider.requests()[next]).contains(&SEND.to_owned()));
                assert_eq!(result_of(&w, "r2"), (already_text(SEND), true), "{case}");
            }
            // No turn it starts would be driven: the place has no such tool, whoever names it.
            (false, _) => {
                assert_eq!(
                    result_of(&w, "r1"),
                    ("unknown tool: papote.send_message".into(), true),
                    "{case}"
                );
                assert!(w.conversation().tool_changes.is_empty(), "{case}");
            }
        }
    }
}

#[test]
fn a_name_no_tool_of_the_place_has_is_never_said_to_be_offered() {
    // `helper` has every tool: its filter lets any name through; the list it is served holds
    // only the tools there are.
    let w = world_of("helper", true);
    let names = ["papote.no_such_tool", "git.no_such_tool"];
    for (i, name) in names.iter().enumerate() {
        w.provider
            .push_tool_call(&format!("r{i}"), "papote__request_tool", request(name));
    }
    w.provider.push_text("Noted.");
    let run = w.send("Get them.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    for (i, name) in names.iter().enumerate() {
        assert!(!offered(&w.provider.requests()[i]).contains(&(*name).to_owned()));
        assert_eq!(
            result_of(&w, &format!("r{i}")),
            (format!("unknown tool: {name}"), true)
        );
    }
    assert!(w.conversation().tool_changes.is_empty());
}

#[test]
fn on_an_outside_agent_the_segment_after_a_confirmed_add_lists_the_tool() {
    // The Assistant on Claude Code: every tool but those offered by name only.
    let w = cc().with_engine(|e| e.with_turn_starter(Arc::new(Started::default())));
    let listed = |segment: usize| -> Vec<String> {
        w.agent.requests()[segment]
            .tools
            .iter()
            .map(|t| dotted_name(&t.name))
            .collect()
    };
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "papote__request_tool", request(SEND)),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Hang,
    ]);
    let run = w.send("Get the tool.");
    assert!(!listed(0).contains(&SEND.to_owned()));
    assert!(
        w.agent.replies().is_empty(),
        "held on the card, not answered `already available`"
    );

    let card = w.pending_card();
    w.agent.script(vec![
        Do::Step,
        Do::Text("Have it."),
        Do::EndStep,
        Do::Finish,
    ]);
    block_on(
        w.engine
            .answer_card(&card.id, &answer(ConfirmChoice::Confirm, None)),
    )
    .unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    assert_eq!(
        block_on(w.engine.turn(&run)).unwrap().status,
        TurnStatus::Completed
    );
    assert!(listed(1).contains(&SEND.to_owned()), "{:?}", listed(1));
    assert!(
        w.agent.requests()[1]
            .prompt
            .contains(&format!("- papote.request_tool (call t1): result: {ADDED}")),
        "{}",
        w.agent.requests()[1].prompt
    );
}
