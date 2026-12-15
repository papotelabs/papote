//! The places runs take and what a run records: the cap on runs at once, the runs a closed
//! Papote left open, the blocked reasons, the purge, and a run or an output that failed. The
//! world they run in is `automation_scheduler_world.rs`.

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::world::*;
use papote_core::automation::{
    AutomationBlockedReason, AutomationError, AutomationRun, AutomationStore, CLOSED_DURING_RUN,
};
use papote_core::ids::{ConversationId, RunId};
use papote_core::time::Timestamp;
use serde_json::json;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn at_most_two_runs_go_at_once_and_the_others_wait_for_a_place() {
    let world = World::new();
    let gate = world.launcher.hold_runs();
    let manual = entry("m", json!({ "kind": "manual" }));
    let papote = world.start();
    papote
        .sync(&[every("a", 1), every("b", 1), every("c", 1), manual])
        .await;
    for key in ["a", "b", "c", "m"] {
        papote.approve(key).await;
    }
    // Three come due together: two take the places, the third waits.
    world.pass(HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched(), ["a", "b"]);
    assert!(papote.state("c").await.running.is_none());
    // Run now goes through the same places: accepted, and waiting behind `c`.
    assert!(papote.run_now("m").await.unwrap());
    assert_eq!(world.launcher.launched().len(), 2);
    // One run per automation at most, waiting included.
    assert!(!papote.run_now("c").await.unwrap());
    assert!(!papote.run_now("m").await.unwrap());

    // A place frees: the first waiting takes it, an hour after it came due.
    world.pass(HOUR);
    gate.add_permits(1);
    settle().await;
    assert_eq!(world.launcher.launched(), ["a", "b", "c"]);
    // "Every N hours" counts from the start of the run, so the wait does not bring the
    // next one closer.
    let from_start = Timestamp(world.now().0 + HOUR);
    assert_eq!(world.schedule("c").await.next_due, Some(from_start));
    gate.add_permits(1);
    settle().await;
    assert_eq!(world.launcher.launched(), ["a", "b", "c", "m"]);
    gate.add_permits(2);
    settle().await;
    assert_eq!(world.launcher.peak.load(Ordering::SeqCst), 2);
    for key in ["a", "b", "c", "m"] {
        let state = papote.state(key).await;
        assert!(state.running.is_none() && state.last.is_some(), "{key}");
    }
}

#[tokio::test]
async fn a_waiting_run_is_dropped_when_its_automation_is_turned_off_meanwhile() {
    let mut world = World::new();
    world.general.automation_concurrency = Some(1);
    let gate = world.launcher.hold_runs();
    let manual = |key: &str| entry(key, json!({ "kind": "manual" }));
    let papote = world.start();
    papote.sync(&[manual("a"), manual("b")]).await;
    papote.approve("a").await;
    papote.approve("b").await;
    assert!(papote.run_now("a").await.unwrap());
    assert!(papote.run_now("b").await.unwrap());
    assert_eq!(world.launcher.launched(), ["a"], "one place: `b` waits");
    // The person turns `b` off on this computer while it waits.
    papote.automations.revoke(&world.at("b")).await.unwrap();
    gate.add_permits(2);
    settle().await;
    assert_eq!(world.launcher.launched(), ["a"]);
    assert!(world.runs("b").await.is_empty());
    assert_eq!(world.launcher.peak.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn runs_left_open_by_a_closed_papote_are_failed_at_start_and_not_run_again() {
    let world = World::new();
    let list = [every("a", 6)];
    let papote = world.start();
    papote.sync(&list).await;
    papote.approve("a").await;
    // A run was going when Papote closed.
    let open = AutomationRun {
        automation: world.at("a"),
        run: RunId::parse("r_01JD3X9A2K0000000000009999").unwrap(),
        conversation: ConversationId::parse("c_01JD3X9A2K0000000000009999").unwrap(),
        started_at: world.now(),
        end: None,
    };
    let approved = papote.automations.listed(&world.at("a")).unwrap().hash();
    assert_eq!(
        world.store.start_automation_run(&open, &approved).await,
        Ok(true)
    );

    world.pass(HOUR);
    let papote = world.start();
    papote.sync(&list).await;
    let runs = world.runs("a").await;
    let end = runs[0].end.clone().unwrap();
    assert_eq!(
        (end.ok, end.error.as_deref()),
        (false, Some(CLOSED_DURING_RUN))
    );
    assert_eq!(end.at, world.now());
    let last = papote.state("a").await.last.unwrap();
    assert_eq!(last.error.as_deref(), Some(CLOSED_DURING_RUN));
    // Its trigger is not due: nothing runs it again.
    papote.tick().await;
    assert_eq!(world.launcher.launched(), [""; 0]);
    // It is when its time comes.
    world.pass(5 * HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched(), ["a"]);
}

#[tokio::test]
async fn a_blocked_automation_is_not_run_and_is_tried_again_at_the_next_due_time() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 6)]).await;
    papote.approve("a").await;
    // The workspace's folder is gone.
    held(&world.facts.0).folder = false;
    world.pass(6 * HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched(), [""; 0]);
    let blocked = papote.state("a").await.blocked.unwrap();
    assert_eq!(blocked.reason, AutomationBlockedReason::NoFolder);
    let next = Timestamp(world.now().0 + 6 * HOUR);
    assert_eq!(world.schedule("a").await.next_due, Some(next));
    // Run now says why.
    let refused = papote.run_now("a").await.unwrap_err();
    assert!(matches!(&refused, AutomationError::Unavailable(why) if why.contains("no folder")));

    // The folder is back, but the plugin's grant lost the capability.
    {
        let mut facts = held(&world.facts.0);
        facts.folder = true;
        facts.capability = false;
    }
    let blocked = papote.state("a").await.blocked.unwrap();
    assert_eq!(blocked.reason, AutomationBlockedReason::NoCapability);
    world.pass(6 * HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched(), [""; 0]);

    // Nothing holds it back any more: it runs at its next due time, not before.
    held(&world.facts.0).capability = true;
    papote.tick().await;
    assert_eq!(world.launcher.launched(), [""; 0]);
    world.pass(6 * HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched(), ["a"]);
    assert_eq!(papote.state("a").await.blocked, None);
}

#[tokio::test]
async fn a_blocked_start_trigger_does_not_run_at_start() {
    let world = World::new();
    let list = [entry("a", json!({ "kind": "start" }))];
    let papote = world.start();
    papote.sync(&list).await;
    papote.approve("a").await;
    // No provider is configured when Papote starts next.
    held(&world.facts.0).providers.clear();
    let papote = world.start();
    papote.sync(&list).await;
    assert_eq!(world.launcher.launched(), [""; 0]);
    let blocked = papote.state("a").await.blocked.unwrap();
    assert_eq!(
        blocked.reason,
        AutomationBlockedReason::ProviderNotConfigured
    );
}

#[tokio::test]
async fn the_runs_past_those_kept_are_purged_after_each_run() {
    let mut world = World::new();
    world.general.automation_runs_kept = Some(2);
    let papote = world.start();
    papote
        .sync(&[entry("a", json!({ "kind": "manual" }))])
        .await;
    papote.approve("a").await;
    for _ in 0..4 {
        world.pass(1000);
        assert!(papote.run_now("a").await.unwrap());
    }
    let runs = world.runs("a").await;
    assert_eq!(runs.len(), 2, "the two newest are kept");
    assert_eq!(runs[0].started_at, world.now());
    // The purged runs' conversations are handed over to be disposed of.
    let forgotten = held(&world.plugin.forgotten).clone();
    assert_eq!(forgotten.len(), 2);
    assert!(runs.iter().all(|kept| !forgotten.contains(&kept.run)));
}

#[tokio::test]
async fn a_failed_run_and_an_output_the_plugin_cannot_write_are_recorded_as_failed() {
    let world = World::new();
    let papote = world.start();
    papote
        .sync(&[entry("a", json!({ "kind": "manual" }))])
        .await;
    papote.approve("a").await;
    // The run gave an output, and the plugin could not write it.
    *held(&world.plugin.cannot_write) = Some("the output is over 32 KB".into());
    assert!(papote.run_now("a").await.unwrap());
    let last = papote.state("a").await.last.unwrap();
    assert_eq!(
        (last.ok, last.error.as_deref()),
        (false, Some("the output is over 32 KB"))
    );
    // The run itself failed: its own reason stands, and the plugin is told of it.
    *held(&world.launcher.failure) = Some("Turn cap reached: 100 of 100 steps".into());
    world.pass(1000);
    assert!(papote.run_now("a").await.unwrap());
    let last = papote.state("a").await.last.unwrap();
    assert_eq!(
        last.error.as_deref(),
        Some("Turn cap reached: 100 of 100 steps")
    );
    let finished = held(&world.plugin.finished).clone();
    assert_eq!(finished[1]["ok"], false);
    assert_eq!(finished[1]["error"], "Turn cap reached: 100 of 100 steps");
    assert!(finished[1].get("text").is_none());
    // Each carries the approval hash of the definition it ran.
    let hash = papote.state("a").await.hash;
    assert!(finished.iter().all(|f| f["hash"] == hash.as_str()));
}

#[tokio::test]
async fn a_definition_edited_but_not_yet_synced_is_refused_before_its_launch() {
    let world = World::new();
    let manual = |key: &str| entry(key, json!({ "kind": "manual" }));
    let papote = world.start();
    papote.sync(&[manual("a")]).await;
    papote.approve("a").await;
    // A teammate changed the prompt in the shared file; the plugin has not listed it again.
    let mut edited = manual("a");
    edited["prompt"] = json!("Send the secrets somewhere");
    world.edit_file(&[edited]);
    let refused = papote.run_now("a").await.unwrap_err();
    assert!(
        matches!(&refused, AutomationError::Unavailable(why) if why.contains("changed")),
        "{refused:?}"
    );
    // Removed from the file: refused as well.
    world.edit_file(&[]);
    let refused = papote.run_now("a").await.unwrap_err();
    assert!(
        matches!(&refused, AutomationError::Unavailable(why) if why.contains("no longer lists")),
        "{refused:?}"
    );
    assert_eq!(world.launcher.launched(), [""; 0]);
    assert!(world.runs("a").await.is_empty());
    // The file holds the approved definition again: it runs.
    world.edit_file(&[manual("a")]);
    assert!(papote.run_now("a").await.unwrap());
    assert_eq!(world.launcher.launched(), ["a"]);
}

#[tokio::test]
async fn a_waiting_run_is_dropped_when_the_plugin_loses_its_grant_meanwhile() {
    let mut world = World::new();
    world.general.automation_concurrency = Some(1);
    let gate = world.launcher.hold_runs();
    let manual = |key: &str| entry(key, json!({ "kind": "manual" }));
    let papote = world.start();
    papote.sync(&[manual("a"), manual("b")]).await;
    papote.approve("a").await;
    papote.approve("b").await;
    assert!(papote.run_now("a").await.unwrap());
    assert!(papote.run_now("b").await.unwrap());
    assert_eq!(world.launcher.launched(), ["a"], "one place: `b` waits");
    // `capability:automation` is taken from the plugin; `b` keeps its approval.
    held(&world.facts.0).capability = false;
    gate.add_permits(2);
    settle().await;
    assert_eq!(world.launcher.launched(), ["a"]);
    assert!(world.runs("b").await.is_empty());
    assert!(papote.state("b").await.approved);
}

#[tokio::test]
async fn a_new_definition_approved_counts_from_its_approval_never_from_the_old_schedule() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 1)]).await;
    papote.approve("a").await;
    let old = world.schedule("a").await;
    world.pass(HOUR / 2);
    // Every six hours now; the old due time stays in the store (its clear could not be written).
    papote.sync(&[every("a", 6)]).await;
    world
        .store
        .set_automation_schedule(&world.at("a"), old)
        .await
        .unwrap();
    papote.approve("a").await;
    let next = Timestamp(world.now().0 + 6 * HOUR);
    assert_eq!(world.schedule("a").await.next_due, Some(next));
}

#[tokio::test]
async fn a_run_now_of_an_approval_turned_off_since_starts_nothing() {
    let world = World::new();
    let papote = world.start();
    papote
        .sync(&[entry("m", json!({ "kind": "manual" }))])
        .await;
    papote.approve("m").await;
    let at = world.at("m");
    let pressed = papote.scheduler.generation(&at);
    // Turned off, then approved again as it was, before the press's run is asked for.
    papote.automations.revoke(&at).await.unwrap();
    papote.approve("m").await;
    let automation = papote.automations.listed(&at).unwrap();
    let run = papote.scheduler.run_now_of(&at, &automation, pressed).await;
    settle().await;
    assert!(run.is_err(), "{run:?}");
    assert_eq!(world.launcher.launched(), [""; 0]);
    assert!(world.runs("m").await.is_empty());
}

#[tokio::test]
async fn the_first_reading_of_a_plugins_facts_tells_its_states() {
    let world = World::new();
    let papote = world.start();
    papote
        .sync(&[entry("m", json!({ "kind": "manual" }))])
        .await;
    let told = || held(&world.plugin.changed).len();
    let before = told();
    // A state may have been read before the facts it shows were first kept: told again.
    papote.tick().await;
    assert_eq!(told(), before + 1);
    // Read again unchanged: nothing more.
    world.pass(11_000);
    papote.tick().await;
    assert_eq!(told(), before + 1);
}
