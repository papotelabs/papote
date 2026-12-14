//! When the scheduler starts a run: the catch-up at start, the skip, the start trigger, Run
//! now, and a daily time after a zone or clock change. The world they run in is
//! `automation_scheduler_world.rs`; the places and what a run records are tested in
//! `automation_lanes_tests.rs`.

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::world::*;
use papote_core::time::Timestamp;
use serde_json::json;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn every_n_hours_missed_while_closed_is_caught_up_once() {
    let world = World::new();
    let list = [every("a", 6)];
    let papote = world.start();
    papote.sync(&list).await;
    papote.approve("a").await;
    // Just approved: due in six hours, and nothing runs before.
    let due = Timestamp(world.now().0 + 6 * HOUR);
    assert_eq!(world.schedule("a").await.next_due, Some(due));
    assert_eq!(papote.state("a").await.next_due, Some(due));
    assert_eq!(papote.tick().await, Some(due));
    assert_eq!(world.launcher.launched(), [""; 0]);

    // Papote stays closed for four days, sixteen periods.
    world.pass(100 * HOUR);
    let papote = world.start();
    papote.sync(&list).await;
    assert_eq!(world.launcher.launched(), ["a"], "one run, not sixteen");
    let runs = world.runs("a").await;
    assert_eq!(runs[0].started_at, world.now());
    assert!(runs[0].end.as_ref().is_some_and(|end| end.ok));
    // The next is six hours after that run started.
    let next = Timestamp(world.now().0 + 6 * HOUR);
    assert_eq!(world.schedule("a").await.next_due, Some(next));
    // Later looks and a plugin reload start nothing more.
    papote.tick().await;
    papote.sync(&list).await;
    assert_eq!(world.launcher.launched().len(), 1);
}

#[tokio::test]
async fn a_daily_time_missed_while_closed_is_caught_up_once() {
    let world = World::new();
    let list = [entry("a", json!({ "kind": "daily", "at": "07:30" }))];
    let papote = world.start();
    papote.sync(&list).await;
    papote.approve("a").await;
    // 06:00 here: today's 07:30 is ahead.
    let today = t("2026-01-10T06:30:00Z");
    assert_eq!(world.schedule("a").await.next_due, Some(today));

    // Opened again at 09:00: today's passed without a run.
    world
        .clock
        .0
        .store(t("2026-01-10T08:00:00Z").0, Ordering::SeqCst);
    let papote = world.start();
    papote.sync(&list).await;
    assert_eq!(world.launcher.launched(), ["a"]);
    let tomorrow = t("2026-01-11T06:30:00Z");
    assert_eq!(world.schedule("a").await.next_due, Some(tomorrow));
    papote.tick().await;
    assert_eq!(world.launcher.launched().len(), 1);

    // Closed over the 11th, opened on the 12th at 06:00: yesterday's passed, today's is
    // still ahead. One run now, and today's is the next.
    world
        .clock
        .0
        .store(t("2026-01-12T05:00:00Z").0, Ordering::SeqCst);
    let papote = world.start();
    papote.sync(&list).await;
    assert_eq!(world.launcher.launched().len(), 2);
    let next = world.schedule("a").await.next_due;
    assert_eq!(next, Some(t("2026-01-12T06:30:00Z")));
    assert_eq!(papote.tick().await, next);
    assert_eq!(world.launcher.launched().len(), 2);
}

#[tokio::test]
async fn a_run_due_while_the_last_one_still_goes_is_skipped() {
    let world = World::new();
    let gate = world.launcher.hold_runs();
    let papote = world.start();
    papote.sync(&[every("a", 6)]).await;
    papote.approve("a").await;
    world.pass(6 * HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched(), ["a"]);
    let first = world.now();
    assert_eq!(
        papote.state("a").await.running.map(|r| r.started_at),
        Some(first)
    );

    // Six hours on it still runs: the due run is skipped, never queued.
    world.pass(6 * HOUR);
    let due = world.now();
    papote.tick().await;
    assert_eq!(world.launcher.launched().len(), 1);
    let kept = world.schedule("a").await;
    assert_eq!(kept.last_skipped, Some(due));
    // The next due time is as if it had run.
    assert_eq!(kept.next_due, Some(Timestamp(due.0 + 6 * HOUR)));
    assert_eq!(papote.state("a").await.skipped, Some(due));
    // Run now does nothing either while it runs.
    assert!(!papote.run_now("a").await.unwrap());

    // The run ends: nothing was queued behind it.
    gate.add_permits(1);
    settle().await;
    assert_eq!(world.launcher.launched().len(), 1);
    let state = papote.state("a").await;
    assert!(state.running.is_none() && state.last.is_some());
    assert_eq!(
        state.skipped,
        Some(due),
        "the skip is the last thing that happened"
    );

    // At the next due time it runs again, and the skip is no longer told.
    gate.add_permits(1);
    world.pass(6 * HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched().len(), 2);
    assert_eq!(papote.state("a").await.skipped, None);
}

#[tokio::test]
async fn the_start_trigger_runs_once_per_start_of_the_server() {
    let world = World::new();
    let list = [entry("a", json!({ "kind": "start" }))];
    let papote = world.start();
    papote.sync(&list).await;
    papote.approve("a").await;
    // Approved while Papote runs: it runs at the next start, and has no due time.
    papote.tick().await;
    assert_eq!(world.launcher.launched(), [""; 0]);
    assert_eq!(papote.state("a").await.next_due, None);

    let papote = world.start();
    papote.sync(&list).await;
    assert_eq!(world.launcher.launched(), ["a"]);
    // A plugin reload lists again, a window reload reads the states, the timer looks:
    // none of them is a start of the server.
    papote.sync(&list).await;
    papote.state("a").await;
    world.pass(48 * HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched().len(), 1);

    let papote = world.start();
    papote.sync(&list).await;
    assert_eq!(world.launcher.launched().len(), 2);
}

#[tokio::test]
async fn run_now_starts_a_run_and_moves_no_due_time() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 6)]).await;
    papote.approve("a").await;
    let due = world.schedule("a").await.next_due;
    world.pass(HOUR);
    held(&world.plugin.changed).clear();
    assert!(papote.run_now("a").await.unwrap());
    assert_eq!(world.launcher.launched(), ["a"]);
    assert_eq!(world.schedule("a").await.next_due, due);
    // The plugin heard of the run starting, then of its end.
    let told = held(&world.plugin.changed).clone();
    let state = |i: usize| told[i]["states"][0].clone();
    assert!(told.iter().any(|p| p["states"][0]["running"].is_object()));
    assert!(state(told.len() - 1)["last"]["ok"] == json!(true));
    assert!(state(told.len() - 1).get("running").is_none());
    // And was sent the output to write, before the end was recorded.
    let finished = held(&world.plugin.finished).clone();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0]["key"], "a");
    assert_eq!(finished[0]["ok"], true);
    assert_eq!(finished[0]["text"], "out");
    // The due run still comes at its time.
    world.pass(5 * HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched().len(), 2);
}

#[tokio::test]
async fn a_daily_time_follows_the_zone_and_a_clock_set_past_it_runs_it() {
    let world = World::new();
    let papote = world.start();
    papote
        .sync(&[entry("a", json!({ "kind": "daily", "at": "07:30" }))])
        .await;
    papote.approve("a").await;
    assert_eq!(
        papote.tick().await,
        Some(t("2026-01-10T06:30:00Z")),
        "07:30 at UTC+1"
    );
    // The computer moves to UTC: 07:30 is an hour later, kept and told to the plugin.
    world.zone.0.store(0, Ordering::SeqCst);
    world.pass(30_000);
    held(&world.plugin.changed).clear();
    let moved = t("2026-01-10T07:30:00Z");
    assert_eq!(papote.tick().await, Some(moved));
    assert_eq!(world.schedule("a").await.next_due, Some(moved));
    assert_eq!(held(&world.plugin.changed).len(), 1);
    assert_eq!(world.launcher.launched(), [""; 0]);

    // The clock is set to 09:00, over 07:30: it runs at the first look after it.
    world
        .clock
        .0
        .store(t("2026-01-10T09:00:00Z").0, Ordering::SeqCst);
    papote.tick().await;
    assert_eq!(world.launcher.launched(), ["a"]);
    let tomorrow = t("2026-01-11T07:30:00Z");
    assert_eq!(world.schedule("a").await.next_due, Some(tomorrow));

    // Set back to 07:00 the same day: 07:30 comes again.
    world
        .clock
        .0
        .store(t("2026-01-10T07:00:00Z").0, Ordering::SeqCst);
    assert_eq!(papote.tick().await, Some(moved));
    assert_eq!(world.launcher.launched().len(), 1);
}
