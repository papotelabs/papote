//! What keeps the core's list fresh, on a temporary folder with the core faked: entries it refused
//! sent again on a refresh, the hash the view approves, `automation.current` right before a run,
//! and a run's end carrying the hash it ran.

use super::RESYNC;
use super::tests::{entry, finished};
use crate::store::FILE;
use crate::tests::{Core, automation, call, folder, note, plugin_with, tell, write_file};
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

#[test]
fn a_runs_end_may_carry_the_hash_it_ran() {
    let dir = folder();
    let core = Core::default();
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    let mut p = plugin_with(&dir, &core);
    let mut run = finished("p_n", "r_1", "Out");
    run["hash"] = json!("07a1ca4dd88cf97043c02954f7d1b5922f54cafd73d6aeacfbf270d9809631a7");
    assert_eq!(call(&mut p, "automation.finished", run)["result"], json!({ "written": true }));
}
