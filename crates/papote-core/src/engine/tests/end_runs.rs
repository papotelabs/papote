//! Ending a working folder stops the runs inside it first (`PluginHost::stop_runs_under`), on
//! both end paths: before the filler's `end` is called, and before the waiting card is
//! answered. A run still live does not block the end; the end's warnings name it.

use super::end::{calls_of, with_folder};
use super::end_card::{finishing, pending_plugin_card, while_card_waits};
use crate::card::CardStatus;
use crate::conversation::ConversationState;
use crate::fakes::block_on;
use crate::ids::ScriptRunId;
use crate::plugin::fake::StopRunsHook;
use crate::plugin::names::PluginId;
use crate::plugin::working_folder_runs::{FOLDER_RUNS_STOP_TIMEOUT, FolderRun, FolderRunsStopped};
use crate::store::Store;
use serde_json::json;
use std::sync::{Arc, Mutex};

fn run(script: &str, id: &str) -> FolderRun {
    FolderRun {
        plugin: PluginId::parse("runner").unwrap(),
        script: script.into(),
        run: ScriptRunId::parse(id).unwrap(),
    }
}

/// One run stopped, one still live when the bound ran out.
fn one_still_live() -> FolderRunsStopped {
    FolderRunsStopped {
        stopped: vec![run("web", "x_01JD3X9A2K0000000000000000")],
        still_live: vec![run("dev", "x_01JD3X9A2K0000000000000001")],
    }
}

#[test]
fn the_runs_inside_stop_before_the_filler_ends_and_a_live_one_only_warns() {
    let w = with_folder();
    w.plugins.answer_method(
        "wt",
        "worktree.end",
        Ok(json!({ "ok": true, "removed": true, "warnings": ["Branch kept"] })),
    );
    w.plugins.set_folder_runs(one_still_live());
    // How many `end` calls the filler had when the runs were stopped.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (plugins, record) = (Arc::downgrade(&w.plugins), seen.clone());
    w.plugins.on_stop_runs(StopRunsHook(Arc::new(move || {
        let ends = plugins.upgrade().map_or(0, |p| {
            p.handler_calls()
                .iter()
                .filter(|(_, m, _)| m == "worktree.end")
                .count()
        });
        record.lock().unwrap().push(ends);
    })));

    let (conv, done) = block_on(w.engine.end_conversation(&w.conv, "merge", None)).unwrap();
    assert_eq!(
        w.plugins.runs_stopped_under(),
        [(
            w.slug.clone(),
            ".papote/work/a".to_owned(),
            FOLDER_RUNS_STOP_TIMEOUT
        )]
    );
    assert_eq!(
        *seen.lock().unwrap(),
        [0],
        "stopped before `end` was called"
    );
    assert_eq!(calls_of(&w, "worktree.end").len(), 1, "the end went on");
    assert_eq!(conv.state, ConversationState::Ended);
    assert_eq!(done.warnings.len(), 2, "{:?}", done.warnings);
    assert!(
        done.warnings[0].contains("dev (x_01JD3X9A2K0000000000000001)"),
        "{:?}",
        done.warnings
    );
    assert!(
        !done.warnings[0].contains("web"),
        "a stopped run is not named"
    );
    assert_eq!(done.warnings[1], "Branch kept");
}

#[test]
fn an_end_refused_before_any_check_stops_nothing() {
    let w = with_folder();
    let r = block_on(w.engine.end_conversation(&w.conv, "push", None));
    assert!(r.is_err());
    assert!(w.plugins.runs_stopped_under().is_empty());
}

#[test]
fn the_runs_inside_stop_before_the_card_is_answered() {
    let (w, answers) = finishing(false);
    w.plugins.set_folder_runs(one_still_live());
    // Whether the plugin's card was still pending, and unanswered, when the runs were stopped.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (store, conv, answered, record) = (
        w.store.clone(),
        w.conv.clone(),
        answers.clone(),
        seen.clone(),
    );
    w.plugins.on_stop_runs(StopRunsHook(Arc::new(move || {
        let cards = block_on(store.cards(&conv)).unwrap_or_default();
        let pending = cards
            .iter()
            .any(|c| c.tool_call_id.is_some() && c.status == Some(CardStatus::Pending));
        record
            .lock()
            .unwrap()
            .push((pending, answered.lock().unwrap().len()));
    })));

    let (_, got, _) = while_card_waits(&w, |card| {
        assert!(pending_plugin_card(&w).is_some());
        block_on(
            w.engine
                .end_through_card(&w.conv, "merge", Some(&json!({})), card),
        )
    });
    let (_, warnings) = got.unwrap();
    assert_eq!(
        w.plugins.runs_stopped_under(),
        [(
            w.slug.clone(),
            ".papote/work/a".to_owned(),
            FOLDER_RUNS_STOP_TIMEOUT
        )]
    );
    assert_eq!(
        *seen.lock().unwrap(),
        [(true, 0)],
        "stopped while the card waited"
    );
    assert_eq!(answers.lock().unwrap().len(), 1, "then answered");
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0].contains("dev (x_01JD3X9A2K0000000000000001)"),
        "{warnings:?}"
    );
    assert_eq!(w.conversation().state, ConversationState::Ended);
}

#[test]
fn without_runs_inside_the_card_path_has_no_warning() {
    let (w, _) = finishing(false);
    let (_, got, _) = while_card_waits(&w, |card| {
        block_on(
            w.engine
                .end_through_card(&w.conv, "merge", Some(&json!({})), card),
        )
    });
    let (_, warnings) = got.unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(w.plugins.runs_stopped_under().len(), 1);
}
