//! The automations listed for the core, a run's output written, and what the views ask, on a
//! temporary folder with the core faked ([`Core`]).

use super::RESYNC;
use crate::outputs::{DIR, IGNORE};
use crate::store::FILE;
use crate::tests::{Core, automation, call, events, folder, note, plugin_with, tell, tool, write_file};
use papote_plugin_sdk::TimerChange;
use serde_json::{Value, json};
use std::path::Path;

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_unstable();
    names
}

pub(super) fn finished(key: &str, run: &str, text: &str) -> Value {
    json!({ "key": key, "run": run, "conversation": "c_1", "ok": true, "text": text })
}

pub(super) fn entry(key: &str, prompt: &str, max: u32) -> Value {
    let mut e = automation(prompt);
    e["key"] = json!(key);
    e["title"] = json!(format!("Note {key}"));
    e["maxOutputKB"] = json!(max);
    e
}

#[test]
fn the_automated_notes_are_listed_at_the_first_message_and_after_each_change_of_them() {
    let dir = folder();
    let local = dir.join(DIR);
    write_file(
        &dir,
        json!([
            note("p_auto", 1, json!({ "automation": automation("Recap") })),
            note("p_plain", 2, json!({ "text": "hi" }))
        ]),
    );
    std::fs::create_dir(&local).unwrap();
    for left in ["p_auto.json", "p_plain.json", "p_gone.json", "notes.txt", ".p_auto.json.w_dead.tmp"] {
        std::fs::write(local.join(left), "{}").unwrap();
    }
    let core = Core::default();
    let mut p = plugin_with(&dir, &core);

    // The core wakes the plugin: `initialize` carries the settings, and the list goes then, with
    // every automated note, its title and the output limit.
    let woken = call(&mut p, "initialize", json!({ "_meta": { "papote/settings": { "maxOutputKB": 64 } } }));
    assert_eq!(woken["result"]["serverInfo"]["name"], "dashboard");
    assert_eq!(core.synced(), [json!([entry("p_auto", "Recap", 64)])]);
    // The outputs of a panel that is gone, or not automated, went with it; nothing else did.
    assert_eq!(names(&local), ["notes.txt", "p_auto.json"]);
    let sent = events(&mut p);
    assert_eq!(sent[0].0, "limits");
    // A view showing an output that went reads it again.
    assert_eq!(
        sent[1..3],
        [
            ("output".to_owned(), json!({ "panel": "p_gone" })),
            ("output".to_owned(), json!({ "panel": "p_plain" }))
        ]
    );
    assert_eq!(
        sent[3],
        (
            "automation".to_owned(),
            json!({ "states": [{ "key": "p_auto", "approved": false, "hash": "h" }] })
        )
    );

    // A change that leaves the automations as they were sends the core nothing.
    tell(&mut p, "notifications/initialized", json!({}));
    let (made, err) = tool(&mut p, "create_dashboard", json!({ "name": "Two" }));
    assert!(!err, "{made}");
    call(&mut p, "dashboards.read", json!({}));
    assert_eq!(core.synced().len(), 1);

    // A title, a prompt, a note automated, a panel removed: each is a new list, the whole of it.
    let read = call(&mut p, "dashboards.read", json!({}))["result"].clone();
    let mut d = read["dashboards"][0].clone();
    d["panels"][0]["title"] = json!("Markets");
    d["panels"][1]["config"] = json!({ "automation": automation("Weather") });
    let saved = call(&mut p, "dashboard.save", json!({ "version": read["version"], "dashboard": d }));
    assert!(saved["result"]["version"].is_string(), "{saved}");
    let mut markets = entry("p_auto", "Recap", 64);
    markets["title"] = json!("Markets");
    assert_eq!(core.synced().last().unwrap(), &json!([markets, entry("p_plain", "Weather", 64)]));
    tool(&mut p, "remove_panel", json!({ "panel": "p_auto" }));
    assert_eq!(core.synced().last().unwrap(), &json!([entry("p_plain", "Weather", 64)]));
    assert_eq!(
        names(&local),
        [".gitignore", "notes.txt", "p_plain.json"],
        "the text of p_plain was moved, p_auto's output removed"
    );

    // The output limit goes with each entry (the agent is told it): changed, the list is sent again.
    tell(&mut p, "papote/settings.changed", json!({ "settings": { "maxOutputKB": 8 } }));
    assert_eq!(core.synced().last().unwrap(), &json!([entry("p_plain", "Weather", 8)]));
    assert_eq!(core.synced().len(), 4);
    assert!(core.calls.borrow().iter().all(|(method, _)| method == "automation.sync"));
}

#[test]
fn a_pull_or_a_hand_edit_is_noticed_when_the_file_is_read() {
    let dir = folder();
    let core = Core::default();
    let mut p = plugin_with(&dir, &core);
    // No file yet: the empty list is still sent, so the core forgets what it held.
    call(&mut p, "dashboards.read", json!({}));
    assert_eq!(core.synced(), [json!([])]);

    write_file(&dir, json!([note("p_a", 1, json!({ "automation": automation("Pulled") }))]));
    call(&mut p, "dashboards.read", json!({}));
    assert_eq!(core.synced().last().unwrap(), &json!([entry("p_a", "Pulled", 32)]));
    call(&mut p, "automation.finished", finished("p_a", "r_1", "out"));

    // An unreadable file lists nothing and deletes nothing: the core keeps what it had.
    std::fs::write(dir.join(FILE), "<<<<<<< HEAD").unwrap();
    assert_eq!(call(&mut p, "dashboards.read", json!({}))["result"]["state"], "unreadable");
    let (_, err) = tool(&mut p, "list_dashboards", json!({}));
    assert!(err);
    assert_eq!(core.synced().len(), 2);
    assert!(dir.join(DIR).join("p_a.json").exists());

    // Read by a tool, an edit is noticed too: the note is gone, and its output with it.
    write_file(&dir, json!([note("p_b", 1, json!({ "automation": automation("Edited") }))]));
    let (list, err) = tool(&mut p, "list_dashboards", json!({}));
    assert!(!err, "{list}");
    assert_eq!(core.synced().last().unwrap(), &json!([entry("p_b", "Edited", 32)]));
    assert!(!dir.join(DIR).join("p_a.json").exists());
}

#[test]
fn a_runs_output_is_written_beside_the_file_which_is_never_written() {
    let dir = folder();
    let local = dir.join(DIR);
    let core = Core::default();
    write_file(
        &dir,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap") })),
            note("p_plain", 2, json!({ "text": "hi" }))
        ]),
    );
    let shared = std::fs::read(dir.join(FILE)).unwrap();
    let mut p = plugin_with(&dir, &core);

    // The first message may be the run's end (the core starts an idle backend for it).
    assert_eq!(
        call(&mut p, "automation.finished", finished("p_n", "r_1", "# Today\n[[conversation:c_1]]"))["result"],
        json!({ "written": true })
    );
    assert_eq!(names(&local), [".gitignore", "p_n.json"]);
    assert_eq!(std::fs::read_to_string(local.join(IGNORE)).unwrap(), "*\n");
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(local.join("p_n.json")).unwrap()).unwrap();
    assert_eq!(
        (kept["version"].clone(), kept["text"].clone(), kept["run"].clone()),
        (json!(1), json!("# Today\n[[conversation:c_1]]"), json!("r_1"))
    );
    assert_eq!(kept["writtenAt"].as_str().unwrap().len(), 20);
    assert_eq!(events(&mut p).last().unwrap(), &("output".to_owned(), json!({ "panel": "p_n" })));

    // The .gitignore is written again when missing; the next output replaces the last.
    std::fs::remove_file(local.join(IGNORE)).unwrap();
    assert_eq!(
        call(&mut p, "automation.finished", finished("p_n", "r_2", "Second"))["result"],
        json!({ "written": true })
    );
    assert_eq!(names(&local), [".gitignore", "p_n.json"]);
    // One that does not end with `*` (empty, comments only, a `!` after it) gets it added.
    for (held, made) in [("", "*\n"), ("# mine\n", "# mine\n*\n"), ("*\n!p_n.json", "*\n!p_n.json\n*\n"), ("*\n", "*\n")] {
        std::fs::write(local.join(IGNORE), held).unwrap();
        call(&mut p, "automation.finished", finished("p_n", "r_2", "Second"));
        assert_eq!(std::fs::read_to_string(local.join(IGNORE)).unwrap(), made, "{held:?}");
    }

    // An empty answer and a failed run write nothing; the note keeps its text.
    for (run, error) in [
        (finished("p_n", "r_3", " \n"), "The agent answered nothing"),
        (
            json!({ "key": "p_n", "run": "r_3", "conversation": "c_1", "ok": true }),
            "The agent answered nothing",
        ),
        (
            json!({ "key": "p_n", "run": "r_3", "conversation": "c_1", "ok": false, "error": "Stopped" }),
            "Stopped",
        ),
        (
            json!({ "key": "p_n", "run": "r_3", "conversation": "c_1", "ok": false, "text": "half" }),
            "The run failed",
        ),
    ] {
        assert_eq!(call(&mut p, "automation.finished", run)["result"], json!({ "error": error }));
    }
    // Too long: nothing is written and nothing is cut.
    tell(&mut p, "papote/settings.changed", json!({ "settings": { "maxOutputKB": 1 } }));
    assert_eq!(
        call(&mut p, "automation.finished", finished("p_n", "r_4", &"x".repeat(1024)))["result"],
        json!({ "written": true })
    );
    let long = call(&mut p, "automation.finished", finished("p_n", "r_5", &"é".repeat(1024)));
    assert_eq!(long["result"], json!({ "error": "Too large: 2 KB, at most 1 KB" }));
    let read = call(&mut p, "outputs.read", json!({ "panels": ["p_n"] }))["result"].clone();
    assert_eq!(read["outputs"]["p_n"]["text"].as_str().unwrap().len(), 1024);

    // A note that is not automated (made manual during the run), a panel that is gone, a key
    // that is no panel's: the output is dropped, and the run is done.
    events(&mut p);
    for key in ["p_plain", "p_gone", "../dashboards"] {
        assert_eq!(
            call(&mut p, "automation.finished", finished(key, "r_6", "late"))["result"],
            json!({ "written": true, "dropped": true }),
            "{key}"
        );
    }
    assert!(events(&mut p).is_empty());
    assert_eq!(names(&local), [".gitignore", "p_n.json"]);
    assert_eq!(std::fs::read(dir.join(FILE)).unwrap(), shared, "dashboards.json is never written by a run");
}

#[test]
fn a_file_changed_during_a_run_is_listed_again_once_the_run_is_answered() {
    let dir = folder();
    let core = Core::default();
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    let mut p = plugin_with(&dir, &core);
    call(&mut p, "dashboards.read", json!({}));
    assert!(p.outbox().timer_changes().is_empty());

    // The note was removed by a pull while its run went: dropped, and nothing is asked of the
    // core while it waits for this answer.
    write_file(&dir, json!([]));
    assert_eq!(
        call(&mut p, "automation.finished", finished("p_n", "r_1", "late"))["result"],
        json!({ "written": true, "dropped": true })
    );
    assert_eq!(core.synced().len(), 1);
    assert_eq!(
        p.outbox().take_timers(),
        [TimerChange::Every {
            id: RESYNC.into(),
            every_ms: 200
        }]
    );
    // The tick: the core hears the note is gone, once.
    tell(&mut p, "papote/timer", json!({ "id": RESYNC }));
    assert_eq!(core.synced().last().unwrap(), &json!([]));
    assert_eq!(p.outbox().take_timers(), [TimerChange::Stop { id: RESYNC.into() }]);

    // An unreadable file: the output cannot be placed, and the run says so.
    std::fs::write(dir.join(FILE), "{").unwrap();
    let lost = call(&mut p, "automation.finished", finished("p_n", "r_2", "late"))["result"]["error"].clone();
    assert!(
        lost.as_str().unwrap().starts_with("The dashboards file cannot be read (it is not valid JSON"),
        "{lost}"
    );
}

#[test]
fn the_views_read_the_outputs_as_untrusted() {
    let dir = folder();
    let local = dir.join(DIR);
    let core = Core::default();
    write_file(&dir, json!([note("p_ok", 1, json!({ "automation": automation("A") }))]));
    let mut p = plugin_with(&dir, &core);
    call(&mut p, "automation.finished", finished("p_ok", "r_1", "Fine"));
    let good = std::fs::read_to_string(local.join("p_ok.json")).unwrap();
    std::fs::write(local.join("p_key.json"), good.replace("\"run\"", "\"html\": \"<b>\",\n  \"run\"")).unwrap();
    std::fs::write(local.join("p_type.json"), good.replace("\"Fine\"", "[\"Fine\"]")).unwrap();
    // Longer than any output may be, whatever the setting: one over the setting alone is read.
    let over = "x".repeat(crate::outputs::MAX_OUTPUT_KB * 1024 + 1);
    std::fs::write(local.join("p_long.json"), good.replace("Fine", &over)).unwrap();
    std::fs::write(local.join("p_json.json"), "<<<<<<< HEAD").unwrap();

    let asked = json!({ "panels": ["p_ok", "p_key", "p_type", "p_long", "p_json", "p_none", "p_ok"] });
    let read = call(&mut p, "outputs.read", asked)["result"].clone();
    let outputs = read["outputs"].as_object().unwrap();
    assert_eq!(outputs.len(), 5, "a panel with no output is left out: {read}");
    assert_eq!(outputs["p_ok"]["text"], "Fine");
    assert_eq!(outputs["p_ok"]["writtenAt"].as_str().unwrap().len(), 20);
    assert_eq!(outputs["p_ok"].as_object().unwrap().len(), 2);
    for bad in ["p_key", "p_type", "p_long", "p_json"] {
        assert_eq!(outputs[bad], json!({ "unreadable": true }), "{bad}");
    }
    assert!(read.get("later").is_none());
    for bad in [
        json!({}),
        json!({ "panels": "p_ok" }),
        json!({ "panels": ["../dashboards"] }),
        json!({ "panels": [3] }),
    ] {
        assert!(call(&mut p, "outputs.read", bad.clone())["error"]["message"].is_string(), "{bad}");
    }
    // The next run writes over one that cannot be read.
    write_file(&dir, json!([note("p_json", 1, json!({ "automation": automation("A") }))]));
    call(&mut p, "automation.finished", finished("p_json", "r_2", "Again"));
    assert_eq!(
        call(&mut p, "outputs.read", json!({ "panels": ["p_json"] }))["result"]["outputs"]["p_json"]["text"],
        "Again"
    );
}

#[test]
fn many_long_outputs_are_answered_in_parts() {
    let dir = folder();
    let core = Core::default();
    let ids: Vec<String> = (0..9).map(|i| format!("p_{i}")).collect();
    let notes: Vec<Value> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| note(id, i as u32 + 1, json!({ "automation": automation("A") })))
        .collect();
    write_file(&dir, json!(notes));
    let mut p = plugin_with(&dir, &core);
    tell(&mut p, "papote/settings.changed", json!({ "settings": { "maxOutputKB": 512 } }));
    for id in &ids {
        let done = call(&mut p, "automation.finished", finished(id, "r_1", &"x".repeat(512 * 1024)));
        assert_eq!(done["result"], json!({ "written": true }));
    }
    let answer = call(&mut p, "outputs.read", json!({ "panels": ids }));
    assert!(answer.to_string().len() < 4 * 1024 * 1024);
    let read = &answer["result"];
    assert_eq!(read["outputs"].as_object().unwrap().len(), 6);
    assert_eq!(read["later"], json!(["p_6", "p_7", "p_8"]));
    let rest = call(&mut p, "outputs.read", json!({ "panels": read["later"] }))["result"].clone();
    assert_eq!(rest["outputs"].as_object().unwrap().len(), 3);
}

#[test]
fn the_views_hear_the_states_ask_for_them_and_stop_a_run() {
    let dir = folder();
    let core = Core::default();
    write_file(
        &dir,
        json!([
            note("p_n", 1, json!({ "automation": automation("Recap") })),
            note(
                "p_ghost",
                2,
                json!({ "automation": { "prompt": "x", "agent": "ghost", "trigger": { "kind": "manual" } } })
            )
        ]),
    );
    let mut p = plugin_with(&dir, &core);
    // The entry the core refused alone is told with the states.
    let all = call(&mut p, "automation.state", json!({}))["result"].clone();
    assert_eq!(all["states"][0]["key"], "p_all");
    assert_eq!(all["refused"][0]["key"], "p_ghost");
    assert_eq!(all["refused"][0]["reason"], "unknown-agent");
    let one = call(&mut p, "automation.state", json!({ "keys": ["p_n"] }))["result"].clone();
    assert_eq!(one["states"], json!([{ "key": "p_n", "approved": false, "hash": "h" }]));
    assert!(call(&mut p, "automation.state", json!({ "keys": ["../x"] }))["error"]["message"].is_string());
    events(&mut p);

    // The core's notification is relayed as it came.
    let states = json!([{ "key": "p_n", "approved": true, "hash": "h", "running": { "startedAt": "2026-12-13T06:30:00Z" } }]);
    tell(&mut p, "automation.changed", json!({ "states": states }));
    tell(&mut p, "automation.changed", json!({ "states": "all" }));
    assert_eq!(events(&mut p), [("automation".to_owned(), json!({ "states": states }))]);

    assert_eq!(call(&mut p, "automation.stop", json!({ "key": "p_n" }))["result"], json!({ "stopped": true }));
    assert_eq!(core.calls.borrow().last().unwrap(), &("automation.stop".to_owned(), json!({ "key": "p_n" })));
    assert!(call(&mut p, "automation.stop", json!({}))["error"]["message"].is_string());
}

#[test]
fn a_plugin_without_the_grant_says_so_and_lists_again_once_it_has_it() {
    let dir = folder();
    let core = Core::default();
    core.down.set(true);
    write_file(&dir, json!([note("p_n", 1, json!({ "automation": automation("Recap") }))]));
    let mut p = plugin_with(&dir, &core);
    // Refused at the start; a change that leaves the list as it was does not ask again.
    call(&mut p, "dashboards.read", json!({}));
    tool(&mut p, "create_dashboard", json!({ "name": "Two" }));
    assert_eq!(core.calls.borrow().len(), 1);
    assert!(events(&mut p).iter().all(|(name, _)| name != "automation"));
    // The view asks for the states: tried again, and told why there is none.
    let none = call(&mut p, "automation.state", json!({}))["result"].clone();
    assert_eq!(none["states"], json!([]));
    assert!(none["unavailable"].as_str().unwrap().contains("is not granted automations"), "{none}");
    assert!(
        call(&mut p, "automation.stop", json!({ "key": "p_n" }))["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not granted")
    );
    // Outputs are still read and written without the grant: they are files of the workspace.
    assert_eq!(
        call(&mut p, "automation.finished", finished("p_n", "r_1", "out"))["result"],
        json!({ "written": true })
    );

    // Granted since: the next ask lists the automations, then answers the states.
    core.down.set(false);
    let before = core.synced().len();
    let some = call(&mut p, "automation.state", json!({ "keys": ["p_n"] }))["result"].clone();
    assert_eq!(some["states"][0]["key"], "p_n");
    assert!(some.get("unavailable").is_none());
    assert_eq!(core.synced().len(), before + 1);
}
