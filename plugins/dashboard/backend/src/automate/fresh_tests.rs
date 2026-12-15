//! What keeps the core's list fresh, on a temporary folder with the core faked: entries it refused
//! sent again on a refresh, the hash the view approves, `automation.current` right before a run,
//! a run's end kept only for the automation it ran, and an output read whatever the limit now.

use super::tests::{entry, finished};
use super::{RESYNC, RETRY};
use crate::store::FILE;
use crate::tests::{Core, P, automation, call, folder, note, plugin_with, tell, write_file};
use papote_plugin_sdk::TimerChange;
use serde_json::{Value, json};

fn ghost(key: &str, row: u32) -> Value {
    note(
        key,
        row,
        json!({ "automation": { "prompt": "x", "agent": "ghost", "trigger": { "kind": "manual" } } }),
    )
}

#[test]
fn entries_the_core_refused_are_sent_again_on_a_refresh_and_a_list_taken_whole_is_not() {
    let dir = folder();
    let core = Core::default();
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") })), ghost("p_g", 2)]));
    let mut p = plugin_with(&dir, &core);
    // Listed once at the first message, though it is a refresh too.
    call(&mut p, "dashboards.read", json!({}));
    assert_eq!(core.synced().len(), 1);
    // Still refused: the view's ask sends it again, and is told so.
    let still = call(&mut p, "automation.state", json!({}))["result"].clone();
    assert_eq!(core.synced().len(), 2);
    assert_eq!(still["refused"][0]["key"], "p_g");
    // The agent was added since: the tab shown again sends the same list, and the core takes it.
    core.ghost.set(true);
    call(&mut p, "dashboards.read", json!({}));
    assert_eq!(core.synced().len(), 3);
    assert_eq!(core.synced()[2], core.synced()[0], "the file did not change");
    // Taken whole: neither a refresh nor an ask sends it again.
    call(&mut p, "dashboards.read", json!({}));
    let all = call(&mut p, "automation.state", json!({}))["result"].clone();
    assert!(all.get("refused").is_none(), "{all}");
    assert_eq!(core.synced().len(), 3);
}

#[test]
fn a_listing_the_core_refused_is_tried_again_with_no_view_open() {
    let dir = folder();
    let core = Core::default();
    core.down.set(true);
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") })), ghost("p_g", 2)]));
    let mut p = plugin_with(&dir, &core);
    // Woken at Papote's start, before the grant is read: refused, and tried again on a timer.
    tell(&mut p, "notifications/initialized", json!({}));
    assert_eq!(core.synced().len(), 1);
    let every = |every_ms| TimerChange::Every { id: RETRY.into(), every_ms };
    let stop = || TimerChange::Stop { id: RETRY.into() };
    assert_eq!(p.outbox().take_timers(), [every(30_000)]);
    // Still refused: the same file sent again, the next try twice as far.
    tell(&mut p, "papote/timer", json!({ "id": RETRY }));
    assert_eq!(core.synced().len(), 2);
    assert_eq!(p.outbox().take_timers(), [stop(), every(60_000)]);
    // Granted since, with an entry the core still refuses alone (its agent not there yet).
    core.down.set(false);
    tell(&mut p, "papote/timer", json!({ "id": RETRY }));
    assert_eq!(core.synced().len(), 3);
    assert_eq!(p.outbox().take_timers(), [stop(), every(120_000)]);
    // The agent came: taken whole, and no more tries.
    core.ghost.set(true);
    tell(&mut p, "papote/timer", json!({ "id": RETRY }));
    assert_eq!(core.synced().len(), 4);
    assert_eq!(core.synced()[3], core.synced()[0], "the file did not change");
    assert_eq!(p.outbox().take_timers(), [stop()]);
    // Five tries at most after a refusal (of an edit, here).
    core.down.set(true);
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Edited") }))]));
    call(&mut p, "dashboards.read", json!({}));
    for n in 0..5u32 {
        assert_eq!(p.outbox().take_timers().last(), Some(&every(30_000 << n)));
        tell(&mut p, "papote/timer", json!({ "id": RETRY }));
    }
    assert_eq!(p.outbox().take_timers(), [stop()]);
}

#[test]
fn a_file_that_could_not_be_read_to_list_the_automations_is_read_again() {
    let dir = folder();
    let core = Core::default();
    // A merge left the file unreadable when Papote woke the plugin: nothing is listed.
    std::fs::write(dir.join(FILE), "<<<<<<< HEAD").unwrap();
    let mut p = plugin_with(&dir, &core);
    tell(&mut p, "notifications/initialized", json!({}));
    assert!(core.synced().is_empty());
    let every = |every_ms| TimerChange::Every { id: RETRY.into(), every_ms };
    assert_eq!(p.outbox().take_timers(), [every(30_000)]);
    // Still unreadable at the tick: tried again later.
    tell(&mut p, "papote/timer", json!({ "id": RETRY }));
    assert!(core.synced().is_empty());
    assert_eq!(p.outbox().take_timers().last(), Some(&every(60_000)));
    // Resolved: the next tick lists it, and no more tries.
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    tell(&mut p, "papote/timer", json!({ "id": RETRY }));
    assert_eq!(core.synced(), [json!([entry("p_n", "Recap", 32)])]);
    assert_eq!(p.outbox().take_timers(), [TimerChange::Stop { id: RETRY.into() }]);
}

#[test]
fn the_view_gets_the_hash_of_each_automation_it_shows_and_saves() {
    use crate::model::automation::hash;
    let dir = folder();
    let core = Core::default();
    write_file(
        &dir,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap") })),
            note("p_m", 2, json!({ "text": "hi" }))
        ]),
    );
    let mut p = plugin_with(&dir, &core);
    let recap = hash(automation("Recap").as_object().unwrap());
    let read = call(&mut p, "dashboards.read", json!({}))["result"].clone();
    assert_eq!(read["hashes"], json!({ "p_n": recap }));
    // The save answers the hash of what it saved, the one the view then approves.
    let mut d = read["dashboards"][0].clone();
    d["panels"][1]["config"] = json!({ "automation": automation("Weather") });
    let saved = call(&mut p, "dashboard.save", json!({ "version": read["version"], "dashboard": d }))["result"].clone();
    assert_eq!(
        saved["hashes"],
        json!({ "p_n": recap, "p_m": hash(automation("Weather").as_object().unwrap()) })
    );
    assert!(saved["version"].is_string());
}

#[test]
fn the_core_reads_an_automation_as_the_file_holds_it_right_before_a_run() {
    let dir = folder();
    let core = Core::default();
    let todos = json!({ "id": "p_t", "plugin": "dashboard", "panel": "todos", "title": "T", "width": 2, "height": "fit", "column": 1, "row": 3,
        "config": { "automation": automation("Not a note") } });
    write_file(
        &dir,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap") })),
            note("p_m", 2, json!({ "text": "hi" })),
            todos
        ]),
    );
    let mut p = plugin_with(&dir, &core);
    call(&mut p, "dashboards.read", json!({}));
    p.outbox().take_timers();
    // Exactly the entry `automation.sync` sent, the output limit with it.
    let now = call(&mut p, "automation.current", json!({ "key": "p_n" }))["result"].clone();
    assert_eq!(now, json!({ "automation": entry("p_n", "Recap", 32) }));
    assert_eq!(now["automation"], core.synced()[0][0]);
    assert!(p.outbox().timer_changes().is_empty(), "the list did not change");
    // Not a Note, not automated, gone, or no panel id: none.
    for key in ["p_t", "p_m", "p_gone", "../x"] {
        let none = call(&mut p, "automation.current", json!({ "key": key }));
        assert_eq!(none["result"], json!({ "automation": null }), "{key}");
    }

    // A teammate's edit the core was not told of yet: answered as it is now, and the list is
    // sent again once this is answered, never while the core waits.
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Edited") }))]));
    let synced = core.synced().len();
    let edited = call(&mut p, "automation.current", json!({ "key": "p_n" }))["result"].clone();
    assert_eq!(edited, json!({ "automation": entry("p_n", "Edited", 32) }));
    assert_eq!(core.synced().len(), synced);
    assert_eq!(
        p.outbox().take_timers(),
        [TimerChange::Every {
            id: RESYNC.into(),
            every_ms: 200
        }]
    );
    tell(&mut p, "papote/timer", json!({ "id": RESYNC }));
    assert_eq!(core.synced().last().unwrap(), &json!([entry("p_n", "Edited", 32)]));

    // A file that cannot be read holds no automation to run.
    std::fs::write(dir.join(FILE), "<<<<<<< HEAD").unwrap();
    assert_eq!(
        call(&mut p, "automation.current", json!({ "key": "p_n" }))["result"],
        json!({ "automation": null })
    );
    for bad in [json!({}), json!({ "key": "p_n", "more": 1 })] {
        assert!(call(&mut p, "automation.current", bad.clone())["error"]["message"].is_string(), "{bad}");
    }
}

/// The text of `p_n`'s last output, as the views read it.
fn last_output(p: &mut P) -> Value {
    call(p, "outputs.read", json!({ "panels": ["p_n"] }))["result"]["outputs"]["p_n"]["text"].clone()
}

#[test]
fn a_runs_end_is_kept_only_for_the_automation_it_ran() {
    use crate::model::automation::hash;
    let dir = folder();
    let core = Core::default();
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    let mut p = plugin_with(&dir, &core);
    let recap = hash(automation("Recap").as_object().unwrap());
    let mut run = finished("p_n", "r_1", "Out");
    run["hash"] = json!(recap);
    assert_eq!(call(&mut p, "automation.finished", run)["result"], json!({ "written": true }));
    // Its prompt edited during the next run: that run's output is dropped, the last one kept.
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Edited") }))]));
    let mut late = finished("p_n", "r_2", "Of the old prompt");
    late["hash"] = json!(recap);
    assert_eq!(call(&mut p, "automation.finished", late)["result"], json!({ "written": true, "dropped": true }));
    assert_eq!(last_output(&mut p), "Out");
    // A core that does not say the hash it ran: the output is kept.
    let unsaid = finished("p_n", "r_3", "Unsaid");
    assert_eq!(call(&mut p, "automation.finished", unsaid)["result"], json!({ "written": true }));
    assert_eq!(last_output(&mut p), "Unsaid");
}

#[test]
fn an_output_written_under_a_higher_limit_is_still_read_once_it_is_lowered() {
    let dir = folder();
    let core = Core::default();
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    let mut p = plugin_with(&dir, &core);
    let long = "x".repeat(8 * 1024);
    let run = finished("p_n", "r_1", &long);
    assert_eq!(call(&mut p, "automation.finished", run)["result"], json!({ "written": true }));
    tell(&mut p, "papote/settings.changed", json!({ "settings": { "maxOutputKB": 4 } }));
    assert_eq!(last_output(&mut p), json!(long));
}
