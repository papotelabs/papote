//! Who has `papote.send_message` and what stands before a call of it: offered only where it is
//! named (never through a glob, nor where no turn it starts would be driven), to a called
//! agent only when its caller has it; large, so every level that asks at all asks before each
//! call and before adding it to a conversation, and Never ask does neither.

use super::agents::{Files, file, start_with};
use super::call_agent::call;
use super::confirm_notify::result_of;
use super::request_tool::{offered, request};
use super::send_message::{
    SEND, answer, idle_target, messages_of, send_card, send_to, settle, text_of, world_of,
};
use crate::card::{CardBody, CardStatus};
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::permission_items::{Item, RiskSizes, Size};
use crate::send_message::SELF_REFUSED;
use crate::tool_gate::{CallGate, call_gate};
use std::sync::Arc;

#[test]
fn it_is_offered_only_where_named_never_through_a_glob() {
    for (agent, has) in [("globber", false), ("helper", false), ("sender", true)] {
        let (w, _) = world_of(agent, "important-only");
        w.provider
            .push_tool_call("t1", "papote__send_message", send_to(&w.conv));
        w.provider.push_text("Done.");
        w.send("Go.");
        let requests = w.provider.requests();
        assert_eq!(
            offered(&requests[0]).contains(&SEND.to_owned()),
            has,
            "{agent}"
        );
        let (text, is_error) = result_of(&w, "t1");
        assert!(is_error, "{agent}: {text}");
        if has {
            assert_eq!(
                text, SELF_REFUSED,
                "{agent}: it ran, and refused the target"
            );
        } else {
            assert_eq!(
                text,
                "papote.send_message exists but is not available to this conversation. \
                 papote__request_tool asks the person on a card.",
                "{agent}"
            );
        }
    }
}

#[test]
fn without_a_turn_starter_it_is_neither_offered_nor_served() {
    let (mut w, _) = world_of("sender", "never");
    let files = Arc::new(Files::default());
    *files.0.lock().unwrap() = vec![file(
        ".papote/agents/sender.md",
        "---\nname: sender\ndescription: Works.\ntools: [papote.send_message]\n---\nWork.",
    )];
    w.engine = w.restarted().with_agent_files(files);
    start_with(&mut w, "sender");
    w.provider
        .push_tool_call("t1", "papote__send_message", send_to(&w.conv));
    w.provider.push_text("Done.");
    w.send("Go.");
    assert!(!offered(&w.provider.requests()[0]).contains(&SEND.to_owned()));
    assert_eq!(
        result_of(&w, "t1"),
        ("unknown tool: papote.send_message".into(), true)
    );
}

#[test]
fn it_is_large_so_every_level_that_asks_asks_before_a_call_and_before_adding_it() {
    let sizes = RiskSizes::shipped();
    let size = |t: &str| sizes.size_of(&Item::parse(t).unwrap());
    assert_eq!(size("tool:papote.send_message"), Size::Large);
    assert_eq!(size("tool.add:papote.send_message"), Size::Large);
    assert_eq!(call_gate(SEND), CallGate::Card);

    for mode in ["ask-every", "ask-large", "important-only"] {
        let (mut w, started) = world_of("sender", mode);
        let target = idle_target(&mut w);
        let before = messages_of(&w, &target).len();
        w.provider
            .push_tool_call("t1", "papote__send_message", send_to(&target));
        w.provider.push_text("Not sent.");
        let run = w.send("Tell it.");
        assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "{mode}");
        let (card, ..) = send_card(&w);
        assert_eq!(card.status, Some(CardStatus::Pending), "{mode}");

        // Declined: nothing reaches the other conversation.
        settle(&w, &card, &answer(ConfirmChoice::Decline, Some("not now")));
        assert_eq!(
            result_of(&w, "t1"),
            (
                "The person declined to run papote.send_message. Reason: not now.".into(),
                true
            ),
            "{mode}"
        );
        assert_eq!(messages_of(&w, &target).len(), before, "{mode}");
        assert!(started.turns().is_empty(), "{mode}");
    }

    // Adding it asks the person on *Only most important*: the locked row `tool.add:*` · large.
    let (w, _) = world_of("requester", "important-only");
    w.provider
        .push_tool_call("r1", "papote__request_tool", request(SEND));
    w.provider.push_text("Waiting.");
    let run = w.send("Get the tool.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some("papote.request_tool"));
    assert!(data.details.contains("large tool"), "{}", data.details);
    assert!(
        data.details.contains(
            "Each call asks you on its own card, at every approval level that asks at all."
        ),
        "{}",
        data.details
    );
    assert!(w.conversation().tool_changes.is_empty());
}

#[test]
fn never_ask_sends_at_once_and_adds_the_tool_at_once() {
    let (mut w, started) = world_of("sender", "never");
    let target = idle_target(&mut w);
    let before = messages_of(&w, &target).len();
    w.provider
        .push_tool_call("t1", "papote__send_message", send_to(&target));
    w.provider.push_text("Sent.");
    let run = w.send("Tell it.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "no card on Never ask");
    assert_eq!(messages_of(&w, &target).len(), before + 1);
    assert_eq!(started.turns().len(), 1);
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(text.ends_with(crate::engine::unasked::NOT_ASKED), "{text}");

    // Adding the large tool: no locked row on Never ask.
    let (w, _) = world_of("requester", "never");
    w.provider
        .push_tool_call("r1", "papote__request_tool", request(SEND));
    w.provider.push_text("Added.");
    let run = w.send("Get the tool.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty());
    assert_eq!(w.conversation().tool_changes.len(), 1);
}

#[test]
fn a_called_agent_has_it_only_when_its_caller_has_it() {
    // `helper` has every tool but this one, which nothing names for it: `sender`, called by
    // it, is not offered the tool its own file names.
    let (w, started) = world_of("helper", "never");
    w.provider.push_tool_call(
        "c1",
        "papote__call_agent",
        call("sender", "Tell it.", "nested"),
    );
    w.provider
        .push_tool_call("t1", "papote__send_message", send_to(&w.conv));
    w.provider.push_text("I could not.");
    w.provider.push_text("Not sent.");
    w.send("Have it told.");
    assert!(!offered(&w.provider.requests()[1]).contains(&SEND.to_owned()));
    assert_eq!(
        result_of(&w, "t1"),
        (
            "papote.send_message exists but is not available to this conversation. The agent \
             that called you does not have it either."
                .into(),
            true
        )
    );
    assert!(started.turns().is_empty());

    // `boss` names it: the agent it calls has it, behind the same card, and the message says
    // which agent sent it.
    let (mut w, started) = world_of("boss", "important-only");
    let target = idle_target(&mut w);
    let first = w.provider.requests().len();
    w.provider.push_tool_call(
        "c1",
        "papote__call_agent",
        call("sender", "Tell it.", "nested"),
    );
    w.provider
        .push_tool_call("t1", "papote__send_message", send_to(&target));
    w.provider.push_text("Told.");
    w.provider.push_text("Done.");
    let run = w.send("Have it told.");
    assert!(offered(&w.provider.requests()[first + 1]).contains(&SEND.to_owned()));
    let (card, ..) = send_card(&w);
    settle(&w, &card, &answer(ConfirmChoice::Confirm, None));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(started.turns().len(), 1);
    let there = messages_of(&w, &target);
    let text = text_of(there.last().unwrap());
    assert!(
        text.starts_with("[message from another conversation: sent by the agent sender of"),
        "{text}"
    );
}
