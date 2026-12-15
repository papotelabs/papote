//! What the timer keeps right besides the due times: the start that admits nothing until the
//! runs left open are failed, the wake tried again, an end or a cleanup the store could not
//! write tried again, the facts told again when they change, and the schedules kept when the
//! store could not write them. The world they run in is `automation_scheduler_world.rs`.

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::flaky::Op;
use super::world::*;
use papote_core::automation::{AutomationError, AutomationStore};
use papote_core::time::Timestamp;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use std::time::Duration;

fn manual(key: &str) -> Value {
    entry(key, json!({ "kind": "manual" }))
}

/// Waits, in real time, until `done` holds.
async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..1_000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("never: {what}");
}

#[tokio::test]
async fn nothing_is_admitted_until_the_runs_left_open_are_failed() {
    let world = World::new();
    world.flaky.fail(Op::FailOpen, usize::MAX);
    let papote = world.start();
    papote.sync(&[manual("m")]).await;
    papote.approve("m").await;
    let refused = papote.run_now("m").await.unwrap_err();
    assert!(
        matches!(&refused, AutomationError::Unavailable(why) if why.contains("not ready")),
        "{refused:?}"
    );
    assert_eq!(papote.tick().await, None);
    assert_eq!(world.launcher.launched(), [""; 0]);

    // The store answers again after two more failures: the start, tried again, gets through.
    world.flaky.fail(Op::FailOpen, 2);
    let begun = papote.scheduler.begin_until_done();
    tokio::time::timeout(Duration::from_secs(5), begun)
        .await
        .unwrap();
    assert!(papote.run_now("m").await.unwrap());
    assert_eq!(world.launcher.launched(), ["m"]);
}

#[tokio::test]
async fn a_wake_that_failed_is_tried_again_until_the_plugin_starts() {
    let world = World::new();
    *held(&world.facts.1) = vec![world.pair()];
    world.plugin.wake_fails.store(2, Ordering::SeqCst);
    let papote = world.start();
    papote.scheduler.wake_plugins().await;
    let wakes = || world.plugin.wakes.load(Ordering::SeqCst);
    until("the third wake", || wakes() == 3).await;
    // Started: never woken again.
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(wakes(), 3);
}

#[tokio::test]
async fn holders_that_could_not_be_read_at_the_start_are_read_again_and_woken() {
    let world = World::new();
    *held(&world.facts.1) = vec![world.pair()];
    // The workspaces cannot be read twice: no holder is known yet, and none is woken.
    world.facts.3.store(2, Ordering::SeqCst);
    let papote = world.start();
    papote.scheduler.wake_plugins().await;
    let wakes = || world.plugin.wakes.load(Ordering::SeqCst);
    until("a wake once the holders are read", || wakes() == 1).await;
    assert_eq!(world.facts.3.load(Ordering::SeqCst), 0);
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(wakes(), 1, "woken once");
}

#[tokio::test]
async fn a_failing_wake_stops_once_the_plugin_listed_or_lost_its_grant() {
    let world = World::new();
    *held(&world.facts.1) = vec![world.pair()];
    world.plugin.wake_fails.store(usize::MAX, Ordering::SeqCst);
    let wakes = || world.plugin.wakes.load(Ordering::SeqCst);

    // A view opened it meanwhile, and it listed its automations.
    let papote = world.start();
    papote.scheduler.wake_plugins().await;
    until("a wake", || wakes() >= 1).await;
    papote.sync(&[manual("a")]).await;
    let listed = wakes();
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(wakes() <= listed + 1, "{} after {listed}", wakes());

    // Its grant lost `capability:automation`.
    world.plugin.wakes.store(0, Ordering::SeqCst);
    let papote = world.start();
    papote.scheduler.wake_plugins().await;
    until("a wake", || wakes() >= 1).await;
    held(&world.facts.1).clear();
    let granted = wakes();
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(wakes() <= granted + 1, "{} after {granted}", wakes());
}

#[tokio::test]
async fn a_grant_that_cannot_be_read_does_not_stop_the_wake() {
    let world = World::new();
    *held(&world.facts.1) = vec![world.pair()];
    world.plugin.wake_fails.store(usize::MAX, Ordering::SeqCst);
    let wakes = || world.plugin.wakes.load(Ordering::SeqCst);
    // The next three reads of its grant fail: no answer, so the wake is tried again.
    world.facts.2.store(3, Ordering::SeqCst);
    let papote = world.start();
    papote.scheduler.wake_plugins().await;
    until("five wakes", || wakes() >= 5).await;
    assert_eq!(world.facts.2.load(Ordering::SeqCst), 0);
    // A read that answers the grant gone stops it.
    held(&world.facts.1).clear();
    let granted = wakes();
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(wakes() <= granted + 1, "{} after {granted}", wakes());
}

#[tokio::test]
async fn an_end_the_store_could_not_record_is_written_again_without_a_second_finished() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[manual("a")]).await;
    papote.approve("a").await;
    world.flaky.fail(Op::End, 1);
    assert!(papote.run_now("a").await.unwrap());
    // The plugin has the output; the store still holds the run as going.
    assert_eq!(held(&world.plugin.finished).len(), 1);
    assert!(world.runs("a").await[0].end.is_none());

    papote.tick().await;
    let end = world.runs("a").await[0].end.clone().unwrap();
    assert!(end.ok);
    assert_eq!(held(&world.plugin.finished).len(), 1, "not sent again");
    let state = papote.state("a").await;
    assert!(state.running.is_none() && state.last.is_some());
}

#[tokio::test]
async fn a_cleanup_that_failed_is_tried_again_at_the_next_tick() {
    let mut world = World::new();
    world.general.automation_runs_kept = Some(1);
    let papote = world.start();
    papote.sync(&[manual("a")]).await;
    papote.approve("a").await;
    assert!(papote.run_now("a").await.unwrap());
    // The second run purges the first, whose conversation cannot be disposed of now.
    world.plugin.forget_fails.store(1, Ordering::SeqCst);
    world.pass(1000);
    assert!(papote.run_now("a").await.unwrap());
    assert_eq!(world.store.automation_cleanups().await.unwrap().len(), 1);
    assert!(held(&world.plugin.forgotten).is_empty());

    papote.tick().await;
    assert!(world.store.automation_cleanups().await.unwrap().is_empty());
    assert_eq!(held(&world.plugin.forgotten).len(), 1);
    // The engine's runs left unclosed are closed on the same tick.
    assert!(world.launcher.closed_left.load(Ordering::SeqCst) >= 1);
}

/// How many `automation.changed` the plugin got with `key` blocked.
fn told_blocked(world: &World, key: &str) -> usize {
    let changed = held(&world.plugin.changed);
    let blocked = |c: &&Value| {
        c["states"]
            .as_array()
            .is_some_and(|s| s.iter().any(|s| s["key"] == key && !s["blocked"].is_null()))
    };
    changed.iter().filter(blocked).count()
}

#[tokio::test]
async fn the_states_are_told_again_when_what_holds_a_run_back_changed() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 6)]).await;
    papote.approve("a").await;
    papote.tick().await;
    assert_eq!(told_blocked(&world, "a"), 0);
    // The grant loses the capability: seen at once when told it moved.
    held(&world.facts.0).capability = false;
    papote.scheduler.facts_moved();
    papote.tick().await;
    assert_eq!(told_blocked(&world, "a"), 1);
    // A provider removed without a word: seen at the timer's next read of the facts.
    held(&world.facts.0).providers.clear();
    papote.tick().await;
    assert_eq!(
        told_blocked(&world, "a"),
        1,
        "read again only after a while"
    );
    world.pass(11_000);
    papote.tick().await;
    assert_eq!(told_blocked(&world, "a"), 2);
}

#[tokio::test]
async fn states_that_could_not_be_read_on_a_change_are_told_at_the_next_tick() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 6)]).await;
    papote.approve("a").await;
    papote.tick().await;
    // The grant loses the capability, and the states cannot be read when that is seen.
    held(&world.facts.0).capability = false;
    papote.scheduler.facts_moved();
    world.store.fail_runs_read_after(0);
    papote.tick().await;
    assert_eq!(told_blocked(&world, "a"), 0);
    // The facts taken in are the same at the next tick, which still tells the plugin.
    papote.tick().await;
    assert_eq!(told_blocked(&world, "a"), 1);
    // Told once: not again while nothing changes.
    papote.tick().await;
    assert_eq!(told_blocked(&world, "a"), 1);
}

#[tokio::test]
async fn a_skip_the_store_could_not_write_is_never_run_later() {
    let world = World::new();
    let gate = world.launcher.hold_runs();
    let papote = world.start();
    papote.sync(&[every("a", 1)]).await;
    papote.approve("a").await;
    world.pass(HOUR);
    papote.tick().await;
    assert_eq!(world.launcher.launched(), ["a"]);
    // Due again while it still runs: skipped, and the store fails to write that.
    world.pass(HOUR);
    let skipped = world.now();
    world.flaky.fail(Op::Schedule, 1);
    papote.tick().await;
    assert_eq!(world.schedule("a").await.last_skipped, None);

    // The run ends; the skipped due time is not taken again, and the skip is written.
    gate.add_permits(1);
    settle().await;
    papote.tick().await;
    assert_eq!(world.launcher.launched(), ["a"]);
    let kept = world.schedule("a").await;
    assert_eq!(kept.last_skipped, Some(skipped));
    assert_eq!(kept.next_due, Some(Timestamp(skipped.0 + HOUR)));
}

#[tokio::test]
async fn a_schedule_the_store_could_not_write_is_forgotten_with_its_revoke() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 1)]).await;
    // Approved, its first due time not written.
    world.flaky.fail(Op::Schedule, 1);
    papote.approve("a").await;
    assert_eq!(world.schedule("a").await.next_due, None);
    // Turned off, then approved again (the same definition) half an hour later, before any
    // tick: it counts from the new approval, not the one turned off.
    papote.automations.revoke(&world.at("a")).await.unwrap();
    world.pass(HOUR / 2);
    papote.approve("a").await;
    let next = Timestamp(world.now().0 + HOUR);
    assert_eq!(world.schedule("a").await.next_due, Some(next));
}

#[tokio::test]
async fn a_run_counts_its_next_due_time_only_under_the_approval_that_launched_it() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 1)]).await;
    papote.approve("a").await;
    let at = world.at("a");
    let automation = papote.automations.listed(&at).unwrap();
    let before = world.schedule("a").await;
    let started = Timestamp(world.now().0 + 5 * HOUR);
    // Launched under an approval since replaced: the schedule of the new one stands.
    let older = "an approval since replaced";
    let trigger = &automation.trigger;
    papote
        .scheduler
        .count_from(
            &at,
            trigger,
            older,
            papote.scheduler.generation(&at),
            started,
        )
        .await;
    assert_eq!(world.schedule("a").await, before);
    // Under the approval standing: counted from the run's own start.
    let hash = automation.hash();
    papote
        .scheduler
        .count_from(
            &at,
            trigger,
            &hash,
            papote.scheduler.generation(&at),
            started,
        )
        .await;
    let next = Timestamp(started.0 + HOUR);
    assert_eq!(world.schedule("a").await.next_due, Some(next));
}

#[tokio::test]
async fn a_due_time_counted_from_a_start_that_could_not_read_the_store_is_taken_at_the_next_look() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 1)]).await;
    papote.approve("a").await;
    let at = world.at("a");
    let automation = papote.automations.listed(&at).unwrap();
    let before = world.schedule("a").await;
    let started = Timestamp(world.now().0 + HOUR / 2);
    world.flaky.fail(Op::Approvals, 1);
    let (trigger, hash) = (&automation.trigger, automation.hash());
    papote
        .scheduler
        .count_from(
            &at,
            trigger,
            &hash,
            papote.scheduler.generation(&at),
            started,
        )
        .await;
    assert_eq!(world.schedule("a").await, before, "not written yet");
    // The next look takes it, so the first due time is not run early.
    papote.tick().await;
    let next = Timestamp(started.0 + HOUR);
    assert_eq!(world.schedule("a").await.next_due, Some(next));
    world.pass(HOUR);
    papote.tick().await;
    assert!(
        world.launcher.launched().is_empty(),
        "not due before {next:?}"
    );
}

#[tokio::test]
async fn what_an_approval_turned_off_left_waiting_neither_runs_nor_counts_once_approved_again() {
    let world = World::new();
    let gate = world.launcher.hold_runs();
    let papote = world.start();
    papote
        .sync(&[manual("b"), manual("c"), manual("m"), every("a", 1)])
        .await;
    for key in ["b", "c", "m", "a"] {
        papote.approve(key).await;
    }
    // Both places taken: Run now on `m` waits for one.
    assert!(papote.run_now("b").await.unwrap());
    assert!(papote.run_now("c").await.unwrap());
    assert!(papote.run_now("m").await.unwrap());
    // Turned off, then approved again as it was, before a place frees.
    papote.automations.revoke(&world.at("m")).await.unwrap();
    papote.approve("m").await;
    gate.add_permits(3);
    settle().await;
    assert_eq!(
        world.launcher.launched(),
        ["b", "c"],
        "the old job does not run"
    );
    assert!(world.runs("m").await.is_empty());
    // A due time a run of the old approval counts comes too late as well.
    papote.automations.revoke(&world.at("a")).await.unwrap();
    papote.approve("a").await;
    let fresh = world.schedule("a").await;
    let automation = papote.automations.listed(&world.at("a")).unwrap();
    let late = Timestamp(world.now().0 + 5 * HOUR);
    let (at, hash) = (world.at("a"), automation.hash());
    papote
        .scheduler
        .count_from(&at, &automation.trigger, &hash, 0, late)
        .await;
    assert_eq!(world.schedule("a").await, fresh);
}

#[tokio::test]
async fn a_schedule_a_look_wrote_after_a_revoke_is_not_kept_by_a_new_approval() {
    let world = World::new();
    let papote = world.start();
    papote.sync(&[every("a", 1)]).await;
    papote.approve("a").await;
    let stale = world.schedule("a").await;
    assert!(stale.next_due.is_some());
    // Turned off; a look going on writes the schedule it computed before, after the revoke.
    papote.automations.revoke(&world.at("a")).await.unwrap();
    world
        .store
        .set_automation_schedule(&world.at("a"), stale)
        .await
        .unwrap();
    // Approved again half an hour later: it counts from the new approval.
    world.pass(HOUR / 2);
    papote.approve("a").await;
    let next = Timestamp(world.now().0 + HOUR);
    assert_eq!(world.schedule("a").await.next_due, Some(next));
    // Not approved again: the next look drops what the look wrote.
    papote.automations.revoke(&world.at("a")).await.unwrap();
    world
        .store
        .set_automation_schedule(&world.at("a"), stale)
        .await
        .unwrap();
    papote.tick().await;
    assert_eq!(world.schedule("a").await.next_due, None);
}

#[tokio::test]
async fn a_broken_run_whose_history_could_not_be_read_is_failed_at_the_next_tick() {
    let world = World::new();
    let gate = world.launcher.hold_runs();
    world.launcher.panics.store(true, Ordering::SeqCst);
    let papote = world.start();
    papote.sync(&[manual("a")]).await;
    papote.approve("a").await;
    assert!(papote.run_now("a").await.unwrap());
    // The launcher breaks, and the history cannot be read then: the run stays open.
    world.flaky.fail(Op::Runs, 1);
    gate.add_permits(1);
    settle().await;
    assert!(world.runs("a").await[0].end.is_none());
    papote.tick().await;
    let end = world.runs("a").await[0].end.clone().unwrap();
    assert_eq!(end.error.as_deref(), Some("The run ended unexpectedly"));
    // Nothing holds it back now.
    world.launcher.panics.store(false, Ordering::SeqCst);
    gate.add_permits(1);
    assert!(papote.run_now("a").await.unwrap());
}

#[tokio::test]
async fn the_retry_of_a_broken_run_fails_that_run_alone_never_a_later_one() {
    let world = World::new();
    let gate = world.launcher.hold_runs();
    world.launcher.panics.store(true, Ordering::SeqCst);
    let papote = world.start();
    papote.sync(&[manual("a")]).await;
    papote.approve("a").await;
    assert!(papote.run_now("a").await.unwrap());
    world.flaky.fail(Op::Runs, 1);
    gate.add_permits(1);
    settle().await;
    // Turned off (its run with it) and approved again: a new run starts before the next tick.
    papote.automations.revoke(&world.at("a")).await.unwrap();
    papote.approve("a").await;
    world.launcher.panics.store(false, Ordering::SeqCst);
    assert!(papote.run_now("a").await.unwrap());
    papote.tick().await;
    let runs = world.runs("a").await;
    assert_eq!(runs.len(), 1);
    assert!(runs[0].end.is_none(), "the new run goes on");
    gate.add_permits(1);
    settle().await;
    assert!(world.runs("a").await[0].end.as_ref().is_some_and(|e| e.ok));
}

#[tokio::test]
async fn a_broken_runs_end_the_store_could_not_write_is_written_again() {
    let world = World::new();
    world.launcher.panics.store(true, Ordering::SeqCst);
    let papote = world.start();
    papote.sync(&[manual("a")]).await;
    papote.approve("a").await;
    world.flaky.fail(Op::End, 1);
    assert!(papote.run_now("a").await.unwrap());
    settle().await;
    assert!(world.runs("a").await[0].end.is_none());
    papote.tick().await;
    let end = world.runs("a").await[0].end.clone().unwrap();
    assert!(!end.ok);
    assert!(
        held(&world.plugin.finished).is_empty(),
        "no output was sent"
    );
}
