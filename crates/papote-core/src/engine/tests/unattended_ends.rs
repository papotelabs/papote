//! How an unattended run ends when it gives no note (wiki: Automated notes › Unattended runs,
//! Caps, Output): a cap, a failed model call, the monthly budget, an empty answer, a stop, a
//! restart; and the purge of its hidden conversation.

use super::unattended::{assert_over, failed, open, run};
use super::{both, engine_over, world};
use crate::automation::MonthBudget;
use crate::automation::unattended::{EMPTY_ANSWER, MONTHLY_BUDGET_REACHED, STOPPED};
use crate::conversation::{SettingsPatch, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::{Script, block_on};
use crate::ids::WorkspaceSlug;
use crate::provider::{ProviderError, ProviderErrorKind, ProviderEvent};
use crate::store::Store;
use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;

fn unknown_call(n: u32) -> Script {
    Script::Stream(vec![
        Ok(ProviderEvent::ToolCall {
            id: format!("toolu_{n}"),
            name: "nope__x".into(),
            input: json!({}),
        }),
        Ok(ProviderEvent::Finished("tool_use".into())),
    ])
}

#[test]
fn the_step_cap_ends_the_run_failed_with_no_continue() {
    let mut w = world();
    let patch = SettingsPatch {
        max_steps_per_turn: Some(2),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    w.provider.push(unknown_call(1));
    w.provider.push(unknown_call(2));
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    assert_eq!(outcome, failed("Turn cap reached: 2 of 2 steps"));
    assert_eq!(w.provider.requests().len(), 2);
    assert_over(&w, &opened);
}

#[test]
fn with_no_cap_a_run_goes_past_100_steps_and_is_not_failed() {
    let mut w = world();
    let usage = crate::provider::Usage {
        input_tokens: 1_000_000,
        ..Default::default()
    };
    // 110 steps at $1 each: past the old 100 steps and $5.
    for n in 1..=110 {
        w.provider.push(Script::Stream(vec![
            Ok(ProviderEvent::ToolCall {
                id: format!("toolu_{n}"),
                name: "nope__x".into(),
                input: json!({}),
            }),
            Ok(ProviderEvent::Usage(usage)),
            Ok(ProviderEvent::Finished("tool_use".into())),
        ]));
    }
    w.provider.push_text("The note.");
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    let done = crate::automation::RunOutcome::Done {
        text: "The note.".into(),
    };
    assert_eq!(outcome, done);
    assert_eq!(w.turn(&opened.run).steps, 111);
}

#[test]
fn the_cost_cap_ends_the_run_failed_too() {
    let mut w = world();
    // 100 input tokens at $1/MTok = 100 micros; the cap is 50 micros.
    let patch = SettingsPatch {
        max_cost_per_turn: Some(0.00005),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    let usage = crate::provider::Usage {
        input_tokens: 100,
        ..Default::default()
    };
    w.provider.push(Script::Stream(vec![
        Ok(ProviderEvent::ToolCall {
            id: "toolu_1".into(),
            name: "nope__x".into(),
            input: json!({}),
        }),
        Ok(ProviderEvent::Usage(usage)),
        Ok(ProviderEvent::Finished("tool_use".into())),
    ]));
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    let crate::automation::RunOutcome::Failed { error } = outcome else {
        panic!("not failed: {outcome:?}");
    };
    assert!(error.starts_with("Turn cap reached: "), "{error}");
    assert!(
        error.ends_with(" USD"),
        "no Continue, no full stop: {error}"
    );
    assert_eq!(w.provider.requests().len(), 1);
    assert_over(&w, &opened);
}

#[test]
fn a_failed_model_call_ends_the_run_failed_with_its_reason() {
    let mut w = world();
    let limited = ProviderError::new(ProviderErrorKind::RateLimit, "Slow down.");
    w.provider.push(Script::Refuse(limited));
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    assert_eq!(outcome, failed("Turn failed: rate-limit. Slow down."));
    assert_over(&w, &opened);
}

struct Spent(WorkspaceSlug);

#[async_trait]
impl MonthBudget for Spent {
    async fn reached(&self, workspace: &WorkspaceSlug) -> bool {
        workspace == &self.0
    }
}

#[test]
fn a_run_past_the_monthly_budget_calls_no_model() {
    let mut w = world();
    w.engine = engine_over(&w.store, &w.provider, &w.sink, &w.ids, &w.clock, &w.plugins)
        .with_month_budget(Arc::new(Spent(w.slug.clone())));
    w.provider.push_text("Never asked for.");
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    assert_eq!(MONTHLY_BUDGET_REACHED, "Monthly budget reached");
    assert_eq!(outcome, failed(MONTHLY_BUDGET_REACHED));
    assert!(w.provider.requests().is_empty(), "no model was called");
    assert_eq!(w.turn(&opened.run).steps, 0);
    assert_over(&w, &opened);
}

#[test]
fn an_answer_with_no_text_fails_the_run() {
    let mut w = world();
    w.provider.push_text("  \n");
    let opened = open(&mut w);
    let outcome = run(&w, &opened);

    assert_eq!(outcome, failed("The agent answered nothing"));
    assert_eq!(EMPTY_ANSWER, "The agent answered nothing");
    assert_eq!(w.turn(&opened.run).status, TurnStatus::Completed);
}

#[test]
fn a_stop_ends_the_run_as_stopped() {
    let mut w = world();
    let half = Script::Hang(vec![Ok(ProviderEvent::TextDelta("Half a no".into()))]);
    w.provider.push(half);
    let opened = open(&mut w);
    let id = opened.conversation.clone();

    let (outcome, stopped) = both(w.engine.run_unattended(&opened), w.engine.stop(&id));
    assert_eq!(stopped.unwrap(), Some(opened.run.clone()));
    assert_eq!(outcome, failed(STOPPED));
    assert_eq!(STOPPED, "Stopped");
    assert_over(&w, &opened);
    // A run stopped before it was driven ends the same way.
    let second = open(&mut w);
    block_on(w.engine.stop(&second.conversation)).unwrap();
    assert_eq!(run(&w, &second), failed(STOPPED));
    assert_eq!(w.provider.requests().len(), 1, "no second model call");
}

#[test]
fn a_purge_removes_the_hidden_conversation_and_no_other() {
    let mut w = world();
    let listed = w.conv.clone();
    w.provider.push_text("Note.");
    let opened = open(&mut w);
    run(&w, &opened);
    let id = opened.conversation.clone();

    // A listed conversation is never purged this way.
    assert_eq!(block_on(w.engine.purge_unattended(&listed)), Ok(false));
    assert!(block_on(w.store.conversation(&listed)).unwrap().is_some());

    assert_eq!(block_on(w.engine.purge_unattended(&id)), Ok(true));
    assert!(block_on(w.store.conversation(&id)).unwrap().is_none());
    assert!(block_on(w.store.messages(&id)).unwrap().is_empty());
    assert!(block_on(w.store.turns(&id)).unwrap().is_empty());
    // Not through the trash: nothing is left to restore.
    let trashed = block_on(w.store.deleted_conversations()).unwrap();
    assert!(trashed.is_empty());
    assert!(block_on(w.engine.conversation_snapshot(&id)).is_err());
    assert_eq!(block_on(w.engine.purge_unattended(&id)), Ok(false));
}

#[test]
fn a_workspace_with_a_run_going_is_not_deleted() {
    let mut w = world();
    let opened = open(&mut w);
    // No listing shows the run's conversation, yet its turn is in progress there.
    let refused = block_on(w.engine.delete_workspace(&w.slug, false));
    let Err(EngineError::WorkspaceRunning { conversations, .. }) = refused else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(conversations, std::slice::from_ref(&opened.conversation));
    // Once the run is over, nothing holds the workspace.
    block_on(w.engine.stop(&opened.conversation)).unwrap();
    assert_eq!(run(&w, &opened), failed(STOPPED));
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
}

#[test]
fn an_abandoned_run_holds_nothing_back_and_its_turn_is_closed_later() {
    let mut w = world();
    let opened = open(&mut w);
    // Its driver went away (a panic) before the run returned.
    w.engine.abandon_unattended(&opened);
    assert!(w.engine.unattended_going_in(&w.slug).is_empty());
    assert_eq!(w.turn(&opened.run).status, TurnStatus::Running);
    // The upkeep's close ends its turn as a stop would.
    block_on(w.engine.close_unattended_left());
    assert_over(&w, &opened);
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
}

#[test]
fn a_run_cut_off_by_a_restart_is_ended_with_no_card() {
    let mut w = world();
    let opened = open(&mut w);
    // Papote closed with the turn still running.
    let again = w.restarted();
    assert_eq!(block_on(again.recover()), Ok(1));
    assert_over(&w, &opened);
}
