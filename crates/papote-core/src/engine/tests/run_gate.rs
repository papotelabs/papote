//! The Runner plugin's gate: an agent's `run.start` (and its `run.stop` of another's run)
//! follows the conversation's approval mode, as `terminal.create` does. `ask-every` holds each
//! call that starts on the gate's card, `ask-large` the first of the turn, `important-only` and
//! `never` none; a confirmed terminal card does not stand for a run's.
//!
//! The fake host plays the real one's part during the call: it asks the engine's run desk, as
//! `requests_run` does, and records what the desk answered.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::fake::DuringCall;
use crate::plugin::hold_desk::HoldVerdict;
use crate::plugin::manifest::parse;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::run::{RUN_START, RUN_STOP, RunAction, RunHold};
use serde_json::json;
use std::sync::{Arc, Mutex};

pub(super) type Verdicts = Arc<Mutex<Vec<HoldVerdict>>>;

fn said(text: &str) -> ToolOutcome {
    ToolOutcome {
        content: text.into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

fn hold(action: RunAction) -> RunHold {
    match action {
        RunAction::Start => RunHold {
            action,
            script: "dev".into(),
            argv: vec!["pnpm".into(), "dev".into()],
            cwd: "web".into(),
            run: None,
            started_by: None,
        },
        RunAction::Restart => RunHold {
            action,
            script: "dev".into(),
            argv: vec!["pnpm".into(), "dev".into()],
            cwd: String::new(),
            run: Some("x_01JD3X9A2K0000000000000000".into()),
            started_by: Some("you".into()),
        },
        RunAction::Stop => RunHold {
            action,
            script: "dev".into(),
            argv: Vec::new(),
            cwd: String::new(),
            run: Some("x_01JD3X9A2K0000000000000000".into()),
            started_by: Some("you".into()),
        },
    }
}

/// The Runner plugin with its `start` tool, in a conversation set to `mode`, whose agent calls
/// it `calls` times, one step each, then says "Done."; each call asks the desk for `action`.
fn runner_world(mode: ApprovalMode, calls: usize, action: RunAction) -> (World, Verdicts) {
    runner_world_in(world(), mode, calls, action)
}

/// [`runner_world`] in the world `w`.
pub(super) fn runner_world_in(
    w: World,
    mode: ApprovalMode,
    calls: usize,
    action: RunAction,
) -> (World, Verdicts) {
    let m = parse(
        &json!({ "id": "runner", "name": "Runner", "version": "0.1.0", "api": 1,
            "tools": ["start"] })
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
    let desk = w.engine.run_desk();
    let verdicts = Verdicts::default();
    let seen = verdicts.clone();
    w.plugins
        .set_during_call(DuringCall(Arc::new(move |conv, plugin, _tool| {
            let verdict = desk.ask(conv, plugin, hold(action));
            seen.lock().unwrap().push(verdict);
        })));
    for i in 0..calls * 2 {
        w.plugins.push(Ok(said(&format!("run x_{i}"))));
    }
    for i in 1..=calls {
        w.provider.push_tool_call(
            &format!("toolu_{i}"),
            "runner__start",
            json!({ "script": "dev" }),
        );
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

pub(super) fn verdicts(v: &Verdicts) -> Vec<HoldVerdict> {
    v.lock().unwrap().clone()
}

#[test]
fn important_only_and_never_start_without_asking() {
    for mode in [ApprovalMode::ImportantOnly, ApprovalMode::Never] {
        let (w, seen) = runner_world(mode.clone(), 2, RunAction::Start);
        let run = w.send("Start dev twice.");
        assert_eq!(w.turn(&run).status, TurnStatus::Completed, "{mode:?}");
        assert_eq!(verdicts(&seen), [HoldVerdict::Go, HoldVerdict::Go]);
        assert!(w.cards().is_empty(), "{mode:?}");
    }
}

#[test]
fn ask_every_asks_before_each_call_and_that_yes_covers_its_start() {
    // *Ask every* asks about every act, a plugin's tool call included: the card is the call's
    // own, and the start it makes is not asked a second time.
    let (w, seen) = runner_world(ApprovalMode::AskEvery, 2, RunAction::Start);
    let run = w.send("Start dev twice.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some("runner.start"));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "the second too");
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(verdicts(&seen), [HoldVerdict::Go, HoldVerdict::Go]);
}

#[test]
fn ask_for_shells_holds_the_start_on_the_gate_card() {
    let (w, seen) = runner_world(ApprovalMode::AskLarge, 1, RunAction::Start);
    let run = w.send("Start dev.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.tool.as_deref(), Some(RUN_START));
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert_eq!(data.action, "Start the script dev");
    assert!(data.details.contains("pnpm dev"), "{}", data.details);
    assert!(data.details.contains("In ` web `."), "{}", data.details);
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(verdicts(&seen), [HoldVerdict::Held, HoldVerdict::Go]);
}

#[test]
fn ask_large_asks_for_the_first_start_of_a_turn_only() {
    let (w, seen) = runner_world(ApprovalMode::AskLarge, 2, RunAction::Start);
    let run = w.send("Start dev twice.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    use HoldVerdict::{Go, Held};
    assert_eq!(verdicts(&seen), [Held, Go, Go]);
    assert_eq!(w.cards().len(), 1);
    assert_eq!(
        result_of(&w, "toolu_1").0,
        "run x_1",
        "the run after the yes"
    );
}

#[test]
fn a_held_restart_is_one_start_card_that_says_it_stops_the_live_run() {
    let (w, seen) = runner_world(ApprovalMode::AskLarge, 1, RunAction::Restart);
    let run = w.send("Restart dev.");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some(RUN_START));
    assert_eq!(data.action, "Restart the script dev");
    assert!(
        data.details.contains("first stops the run"),
        "{}",
        data.details
    );
    assert!(data.details.contains("pnpm dev"), "{}", data.details);
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(verdicts(&seen), [HoldVerdict::Held, HoldVerdict::Go]);
}

/// A world on the person's own level "stops": *Ask for shells* with `capability:run` → Ask on
/// top, so a stop, which runs no program, asks by the capability it is judged by.
fn asking_capability_run() -> (World, ApprovalMode) {
    use crate::approval_levels::{LevelStore, MemoryLevels};
    use crate::permission_items::{ApprovalLevel, Item, Preset, Rule, SizeCondition, State};
    let levels = Arc::new(MemoryLevels::default());
    let mut w = world();
    let mut mine = ApprovalLevel::preset(Preset::AskForShells);
    mine.id = "stops".into();
    mine.name = "Stops".into();
    mine.rules.insert(
        0,
        Rule {
            item: Item::parse("capability:run").unwrap(),
            size: SizeCondition::Any,
            state: State::Ask,
            once_a_turn: false,
        },
    );
    block_on(levels.save_level(&w.scope(), &mine)).unwrap();
    w.engine = w.restarted().with_levels(levels);
    (w, ApprovalMode::new("stops").unwrap())
}

#[test]
fn a_stop_runs_no_program_and_is_judged_by_the_capability_alone() {
    // *Ask for shells* asks before a shell, not before `capability:run`: a stop, which starts
    // no program, is not judged as one (`program:bash`) and goes ahead.
    let (w, seen) = runner_world(ApprovalMode::AskLarge, 1, RunAction::Stop);
    let run = w.send("Stop dev.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert_eq!(verdicts(&seen), [HoldVerdict::Held, HoldVerdict::Go]);
}

#[test]
fn a_held_stop_of_anothers_run_is_carded_as_run_stop_and_may_be_declined() {
    let (w, mode) = asking_capability_run();
    let (w, seen) = runner_world_in(w, mode, 1, RunAction::Stop);
    let run = w.send("Stop dev.");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some(RUN_STOP));
    assert_eq!(data.action, "Stop the script dev");
    assert!(
        data.details.contains("which you started"),
        "{}",
        data.details
    );
    answer(&w, ConfirmChoice::Decline, Some("keep it"));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(verdicts(&seen), [HoldVerdict::Held], "not run again");
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && text.contains("keep it"), "{text}");
}
