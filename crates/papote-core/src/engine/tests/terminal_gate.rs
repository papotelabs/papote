//! The Terminal plugin's creation gate (Decision 3): an agent's `terminal.create` follows the
//! conversation's approval mode. `ask-every` holds each call that creates on the gate's card,
//! `ask-large` the first of the turn, `important-only` (the default) and `never` none.
//!
//! The fake host plays the real one's part during the call: it asks the engine's desk, as
//! `requests_terminal` does, and records what the desk answered.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::fake::DuringCall;
use crate::plugin::manifest::parse;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::terminal::{CreateHold, CreateVerdict, TERMINAL_CREATE};
use serde_json::json;
use std::sync::{Arc, Mutex};

type Verdicts = Arc<Mutex<Vec<CreateVerdict>>>;

fn said(text: &str) -> ToolOutcome {
    ToolOutcome {
        content: text.into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

/// The Terminal plugin with its `create_session` tool, in a conversation set to `mode`, whose
/// agent calls it `calls` times, one step each, then says "Done.".
fn terminal_world(mode: ApprovalMode, calls: usize) -> (World, Verdicts) {
    let w = world();
    let m = parse(
        &json!({ "id": "terminal", "name": "Terminal", "version": "0.1.0", "api": 1,
            "tools": ["create_session"] })
        .to_string(),
    )
    .unwrap();
    w.plugins.set_found(Found {
        valid: vec![m],
        refused: Default::default(),
    });
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    let desk = w.engine.terminal_desk();
    let verdicts = Verdicts::default();
    let seen = verdicts.clone();
    w.plugins
        .set_during_call(DuringCall(Arc::new(move |conv, plugin, _tool| {
            let hold = CreateHold {
                profile: "pwsh".into(),
                profile_name: "PowerShell".into(),
                argv: vec!["pwsh.exe".into(), "-NoLogo".into()],
                cwd: "C:\\work".into(),
            };
            let verdict = desk.ask(conv, plugin, hold);
            seen.lock().unwrap().push(verdict);
        })));
    for i in 0..calls * 2 {
        w.plugins.push(Ok(said(&format!("session t_{i}"))));
    }
    for i in 1..=calls {
        w.provider
            .push_tool_call(&format!("toolu_{i}"), "terminal__create_session", json!({}));
    }
    w.provider.push_text("Done.");
    (w, verdicts)
}

fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

fn verdicts(v: &Verdicts) -> Vec<CreateVerdict> {
    v.lock().unwrap().clone()
}

#[test]
fn important_only_and_never_create_without_asking() {
    for mode in [ApprovalMode::ImportantOnly, ApprovalMode::Never] {
        let (w, seen) = terminal_world(mode.clone(), 2);
        let run = w.send("Start two shells.");
        assert_eq!(w.turn(&run).status, TurnStatus::Completed, "{mode:?}");
        assert_eq!(verdicts(&seen), [CreateVerdict::Go, CreateVerdict::Go]);
        assert!(w.cards().is_empty(), "{mode:?}");
    }
}

#[test]
fn ask_every_asks_before_each_call_and_that_yes_covers_its_creation() {
    // *Ask every* asks about every act, a plugin's tool call included: the card is the call's
    // own, and the creation it makes is not asked a second time.
    let (w, seen) = terminal_world(ApprovalMode::AskEvery, 2);
    let run = w.send("Start two shells.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some("terminal.create_session"));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(
        w.turn(&run).status,
        TurnStatus::Waiting,
        "the second call asks too"
    );
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        verdicts(&seen),
        [CreateVerdict::Go, CreateVerdict::Go],
        "the call's card was the yes"
    );
}

#[test]
fn ask_for_shells_holds_the_creation_on_the_gate_card() {
    let (w, seen) = terminal_world(ApprovalMode::AskLarge, 1);
    let run = w.send("Start a shell.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some(TERMINAL_CREATE));
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert_eq!(data.action, "Open a terminal: PowerShell");
    assert!(
        data.details.contains("pwsh.exe -NoLogo"),
        "{}",
        data.details
    );
    assert!(data.details.contains("C:\\work"), "{}", data.details);
    assert!(data.host.is_none() && !data.first_use);
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    use CreateVerdict::{Go, Held};
    assert_eq!(verdicts(&seen), [Held, Go]);
}

#[test]
fn ask_large_asks_for_the_first_creation_of_a_turn_only() {
    let (w, seen) = terminal_world(ApprovalMode::AskLarge, 2);
    let run = w.send("Start two shells.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    use CreateVerdict::{Go, Held};
    assert_eq!(verdicts(&seen), [Held, Go, Go]);
    assert_eq!(w.cards().len(), 1);
    assert_eq!(
        result_of(&w, "toolu_1").0,
        "session t_1",
        "the run after the yes"
    );
}

#[test]
fn a_declined_creation_ends_the_call_with_the_reason() {
    let (w, seen) = terminal_world(ApprovalMode::AskLarge, 1);
    let run = w.send("Start a shell.");
    answer(&w, ConfirmChoice::Decline, Some("not now"));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(verdicts(&seen), [CreateVerdict::Held], "not run again");
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(
        text.contains("declined") && text.contains("not now"),
        "{text}"
    );
}
