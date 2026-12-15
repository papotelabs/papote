//! The service beyond a plugin's requests: what the person's presses tell, the order of a
//! removal against a run's admission, the cleanup tried again, the states told again when
//! what holds a run back changed, and the check of the plugin's file before a launch.

use super::*;

tests! {
    an_agent_gone_since_the_sync_blocks_its_automations => agent_gone,
    finished_is_written_or_says_why_not => finished,
    a_history_that_cannot_be_read_starts_nothing_and_the_approval_is_told => unreadable_history,
    approving_one_tells_another_whose_due_time_the_review_moved => review_moves_another,
    states_that_could_not_be_told_are_kept_for_a_later_telling => untold_kept,
    the_scheduler_hears_each_approval_lifetime_and_a_run_now_is_tied_to_its_own => lifetimes,
    revoke_turns_it_off_here_and_keeps_it_listed => revoke,
    an_entry_whose_key_cannot_be_read_removes_nothing => unnamed_entry,
    a_revoke_that_comes_first_refuses_the_runs_admission => revoke_wins,
    a_conversation_not_disposed_of_is_tried_again => cleanup_retried,
    a_change_of_what_holds_runs_back_tells_every_plugin => facts_changed,
    a_launch_needs_the_plugins_file_to_hold_the_approved_automation => still_current,
    a_plugin_or_workspace_gone_forgets_its_lists => lists_forgotten,
}

async fn agent_gone() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    assert_eq!(s.state("a").await.blocked, None);
    *held(&s.world.agents) = Some(BTreeSet::new());
    let blocked = s.state("a").await.blocked;
    assert_eq!(
        blocked.map(|b| (b.reason, b.name)),
        Some((
            AutomationBlockedReason::UnknownAgent,
            Some("assistant".to_owned())
        ))
    );
}

async fn finished() {
    let s = setup();
    let finished = AutomationFinished {
        key: "a".into(),
        run: RunId::parse(RUN_A).unwrap_or_else(|e| panic!("{e}")),
        conversation: ConversationId::parse("c_01JD3X9A2K0000000000000000")
            .unwrap_or_else(|e| panic!("{e}")),
        ok: true,
        text: Some("# Recap".into()),
        error: None,
        hash: Some("h1".into()),
    };
    assert_eq!(
        s.automations.finished(&s.ws, &s.plugin, &finished).await,
        Ok(())
    );
    assert_eq!(
        *held(&s.world.finished),
        [
            json!({ "key": "a", "run": RUN_A, "conversation": "c_01JD3X9A2K0000000000000000",
                 "ok": true, "text": "# Recap", "hash": "h1" })
        ]
    );
    for (answer, why) in [
        (
            Ok(json!({ "error": "the output is over 32 KB" })),
            "the output is over 32 KB",
        ),
        (
            Ok(json!({ "written": false })),
            "the plugin answered neither `written` nor an `error`",
        ),
        (
            Ok(json!({})),
            "the plugin answered neither `written` nor an `error`",
        ),
        (
            Err("plugin unavailable: it failed".to_owned()),
            "plugin unavailable: it failed",
        ),
    ] {
        *held(&s.world.answer) = Some(answer);
        let told = s.automations.finished(&s.ws, &s.plugin, &finished).await;
        assert_eq!(told, Err(why.to_owned()));
    }
}

async fn unreadable_history() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let hash = s.state("a").await.hash;
    let told = s.changes();
    // The states read before the approval pass; the history read after it fails.
    s.store.fail_runs_read_after(1);
    let ran = s.automations.run_now(&s.at("a"), &hash).await;
    assert!(matches!(ran, Err(AutomationError::Store(_))), "{ran:?}");
    assert!(
        held(&s.world.started).is_empty(),
        "no run on an unread history"
    );
    // The approval stands, and the plugin was told so.
    assert!(s.state("a").await.approved);
    assert_eq!(s.changes(), told + 1);
    let last = held(&s.world.changed).last().cloned().unwrap_or_default();
    assert_eq!(last["states"][0]["key"], "a");
    assert_eq!(last["states"][0]["approved"], true);
}

async fn untold_kept() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let told = s.changes();
    // A run's end whose states cannot be read: nothing is sent, the plugin is kept.
    s.store.fail_runs_read_after(0);
    let keys = ["a".to_owned()];
    s.automations.notify_changed(&s.ws, &s.plugin, &keys).await;
    assert_eq!(s.changes(), told);
    let untold = s.automations.take_untold();
    assert_eq!(untold, [(s.ws.clone(), s.plugin.clone())]);
    assert!(s.automations.take_untold().is_empty(), "handed over once");
    // Told later, with all of its states.
    assert!(s.automations.tell_states(&untold).await.is_empty());
    assert_eq!(s.changes(), told + 1);
    // An approval whose states cannot be read after it is kept the same way.
    let hash = s.state("a").await.hash;
    s.store.fail_runs_read_after(1);
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    assert_eq!(s.automations.take_untold().len(), 1);
}

async fn revoke() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let hash = s.state("a").await.hash;
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    assert_eq!(
        s.store
            .start_automation_run(&run(&s.at("a"), RUN_A, 10), &hash)
            .await,
        Ok(true)
    );
    let told = s.changes();
    assert_eq!(s.automations.revoke(&s.at("a")).await, Ok(()));
    let state = s.state("a").await;
    assert!(!state.approved && state.running.is_none() && state.last.is_none());
    assert_eq!(state.hash, hash, "still listed, as it was");
    assert_eq!(*held(&s.world.stopped), ["a"]);
    assert_eq!(held(&s.world.forgotten).len(), 1);
    assert_eq!(s.changes(), told + 1);
    // One not listed is revoked all the same, and nobody is told.
    assert_eq!(s.automations.revoke(&s.at("gone")).await, Ok(()));
    assert_eq!(s.changes(), told + 1);
}

async fn lifetimes() {
    let s = setup();
    s.sync(json!([entry("a", "One"), entry("b", "Two")])).await;
    let told = || held(&s.world.told_starter).clone();
    let hash = s.state("a").await.hash;
    // A first approval starts its schedule afresh; approving it again keeps it.
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    assert_eq!(told(), ["anew:a"]);
    // Run now is tied to the approval its press made.
    assert!(s.automations.run_now(&s.at("a"), &hash).await.is_ok());
    assert_eq!(told().last().map(String::as_str), Some("run:a@0"));
    // A revoke tells the scheduler first; the approval given again is a new lifetime.
    s.automations
        .revoke(&s.at("a"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(s.automations.run_now(&s.at("a"), &hash).await.is_ok());
    assert_eq!(told()[2..], ["revoked:a", "anew:a", "run:a@1"]);
    // The plugin removed: the scheduler hears of every automation it listed.
    held(&s.world.told_starter).clear();
    s.automations.plugin_removed(&s.ws, &s.plugin).await;
    assert_eq!(told(), ["revoked:a", "revoked:b"]);
}

async fn review_moves_another() {
    let s = setup();
    let mut every = entry("b", "Two");
    every["trigger"] = json!({ "kind": "every", "hours": 6 });
    s.sync(json!([entry("a", "One"), every])).await;
    // `b` approved, and periodic, so its due time is told.
    let b = s.state("b").await.hash;
    assert!(s.automations.approve(&s.at("b"), &b).await.is_ok());
    *held(&s.world.review_moves) = Some((s.store.clone(), s.at("b")));
    let hash = s.state("a").await.hash;
    let told = s.changes();
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    assert_eq!(s.changes(), told + 1);
    let last = held(&s.world.changed).last().cloned().unwrap_or_default();
    let keys: Vec<&str> = last["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|st| st["key"].as_str())
        .collect();
    assert_eq!(keys, ["a", "b"], "b's due time moved: {last}");
    assert_eq!(last["states"][1]["nextDue"], 4_200);
    // Approved again with nothing else moved: only `a` is told.
    *held(&s.world.review_moves) = None;
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    let last = held(&s.world.changed).last().cloned().unwrap_or_default();
    assert_eq!(last["states"].as_array().map(Vec::len), Some(1));
}

async fn unnamed_entry() {
    let s = setup();
    s.sync(json!([entry("a", "One"), entry("b", "Two")])).await;
    for key in ["a", "b"] {
        let hash = s.state(key).await.hash;
        assert!(s.automations.approve(&s.at(key), &hash).await.is_ok());
    }
    let mut odd_key = entry("b", "Two");
    odd_key["key"] = json!(7);
    for unreadable in [json!(5), json!(["b"]), odd_key] {
        let synced = s.sync(json!([entry("a", "One"), unreadable])).await;
        assert!(synced.removed.is_empty(), "{:?}", synced.removed);
        assert_eq!(synced.refused.len(), 1);
        assert_eq!(synced.refused[0].key, None);
        let approvals = s.store.automation_approvals(&s.ws, &s.plugin).await;
        assert_eq!(approvals.map(|a| a.len()), Ok(2), "b keeps its approval");
    }
    assert!(held(&s.world.stopped).is_empty());
    // A list whose every key reads removes what it does not name.
    let synced = s.sync(json!([entry("a", "One")])).await;
    assert_eq!(synced.removed, ["b"]);
}

async fn revoke_wins() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let hash = s.state("a").await.hash;
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    // A launch opened its conversation, then the person turned the automation off before
    // the run was recorded as started.
    assert_eq!(s.automations.revoke(&s.at("a")).await, Ok(()));
    let admitted = s
        .store
        .start_automation_run(&run(&s.at("a"), RUN_A, 10), &hash)
        .await;
    assert_eq!(
        admitted,
        Ok(false),
        "not admitted: the launcher disposes of it"
    );
    assert_eq!(*held(&s.world.stopped), ["a"]);
    // Approved again, under another hash than the launch named: still refused.
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    let stale = run(&s.at("a"), RUN_A, 10);
    assert_eq!(
        s.store.start_automation_run(&stale, "other").await,
        Ok(false)
    );
    assert_eq!(s.store.start_automation_run(&stale, &hash).await, Ok(true));
}

async fn cleanup_retried() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let hash = s.state("a").await.hash;
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    let first = run(&s.at("a"), RUN_A, 10);
    assert_eq!(s.store.start_automation_run(&first, &hash).await, Ok(true));
    *held(&s.world.keeps_conversations) = true;
    assert_eq!(s.automations.revoke(&s.at("a")).await, Ok(()));
    // Its conversation could not be disposed of: its marker stays.
    let marked = s.store.automation_cleanups().await;
    assert_eq!(marked.map(|m| m.len()), Ok(1));
    assert_eq!(s.automations.clean_up().await, 1);
    // Disposed of at the next try.
    *held(&s.world.keeps_conversations) = false;
    assert_eq!(s.automations.clean_up().await, 0);
    assert_eq!(*held(&s.world.forgotten), std::slice::from_ref(&first.run));
    assert_eq!(s.store.automation_cleanups().await, Ok(Vec::new()));
    assert_eq!(s.automations.clean_up().await, 0);
}

async fn facts_changed() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let told = s.changes();
    // A provider configured or removed: the plugin hears the states again.
    assert_eq!(s.automations.facts_changed().await, []);
    assert_eq!(s.changes(), told + 1);
    let last = held(&s.world.changed).last().cloned().unwrap_or_default();
    assert_eq!(last["states"][0]["key"], "a");
    // States that cannot be read are not told, and the plugin is named for a later try.
    s.store.fail_runs_read_after(0);
    let untold = s.automations.facts_changed().await;
    assert_eq!(untold, [(s.ws.clone(), s.plugin.clone())]);
    assert_eq!(s.changes(), told + 1);
    assert_eq!(s.automations.tell_states(&untold).await, []);
    assert_eq!(s.changes(), told + 2);
}

async fn still_current() {
    let s = setup();
    s.sync(json!([entry("a", "One")])).await;
    let approved = s.state("a").await.hash;
    let at = s.at("a");
    let answer = |value: Result<Value, String>| *held(&s.world.current) = Some(value);
    answer(Ok(json!({ "automation": entry("a", "One") })));
    assert_eq!(s.automations.still_current(&at, &approved).await, Ok(()));
    // A teammate's edit the core was not synced: the old prompt does not run.
    answer(Ok(json!({ "automation": entry("a", "Two") })));
    let changed = s.automations.still_current(&at, &approved).await;
    assert_eq!(
        changed,
        Err("the automation changed since it was approved".into())
    );
    answer(Ok(json!({ "automation": null })));
    let gone = s.automations.still_current(&at, &approved).await;
    assert_eq!(
        gone,
        Err("the plugin no longer lists the automation".into())
    );
    for bad in [
        Ok(json!({})),
        Ok(json!([])),
        Ok(json!({ "automation": entry("b", "One") })),
        Ok(json!({ "automation": { "key": "a" } })),
        Ok(json!({ "automation": 5 })),
        Err("the plugin is not running".to_owned()),
    ] {
        answer(bad.clone());
        let refused = s.automations.still_current(&at, &approved).await;
        assert!(refused.is_err(), "{bad:?}: {refused:?}");
    }
}

async fn lists_forgotten() {
    let s = setup();
    let approvals = || async {
        let held = s.store.automation_approvals(&s.ws, &s.plugin).await;
        held.unwrap_or_else(|e| panic!("{e}")).len()
    };
    s.sync(json!([entry("a", "One")])).await;
    // An approval written after the store dropped the plugin's rows (here: never dropped).
    let hash = s.state("a").await.hash;
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    s.automations.plugin_removed(&s.ws, &s.plugin).await;
    assert!(s.automations.listed_by(&s.ws, &s.plugin).is_empty());
    assert_eq!(
        approvals().await,
        0,
        "the plugin added again needs a new approval"
    );
    s.sync(json!([entry("a", "One")])).await;
    assert!(!s.state("a").await.approved);
    assert!(s.automations.approve(&s.at("a"), &hash).await.is_ok());
    assert_eq!(s.automations.listed_pairs().len(), 1);
    s.automations.workspace_deleted(&s.ws).await;
    assert!(s.automations.listed_pairs().is_empty());
    assert_eq!(approvals().await, 0);
}
