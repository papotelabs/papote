//! A download against a stand-in world: `ollama pull` started as the person's run, its output
//! read on the timer against the registry's sizes, the tray told, the end told in the bell, Cancel,
//! a failure, one download at a time, an update, and a run that is gone.

use crate::download::FILE;
use crate::host::Host;
use crate::runs::PULL;
use crate::testing::{Setup, Shared, events, notes, ok};
use serde_json::{Value, json};

const BIG: &str = "3e4cb14174460404e7a233e531675303b2fbf7749c02f91864fe311ab6344e4f";
const SMALL: &str = "2d54db2b9bb29ce7db54fea63a891f5859603813c555b1f88b5e0994652897f9";

fn registry(host: &Shared) {
    let manifest = json!({ "layers": [ { "digest": format!("sha256:{BIG}"), "size": 4_000_000_000u64 }, { "digest": format!("sha256:{SMALL}"), "size": 1_000_000_000u64 } ] });
    host.get(
        "https://registry.ollama.ai/v2/library/qwen3/manifests/8b",
        ok(&manifest.to_string()),
    );
}

fn started() -> (Shared, Setup) {
    let host = Shared::default();
    registry(&host);
    let mut setup = Setup::with(host.clone());
    let answer = setup.result("download.start", json!({ "name": "qwen3:8b" }));
    assert_eq!(
        (
            answer["model"].clone(),
            answer["state"].clone(),
            answer["total"].clone()
        ),
        (json!("qwen3:8b"), json!("running"), json!(5_000_000_000u64))
    );
    Setup::tray();
    (host, setup)
}

#[test]
fn a_download_runs_ollama_pull_and_is_followed_on_the_timer() {
    let (host, mut setup) = started();
    let (method, params) = host.0.borrow().run_calls.last().cloned().unwrap();
    assert_eq!(
        (
            method.as_str(),
            params["script"].clone(),
            params["args"].clone()
        ),
        ("run.start", json!(PULL), json!(["pull", "qwen3:8b"]))
    );
    assert!(
        host.0.borrow().files.contains_key(FILE),
        "kept for a component started again"
    );
    assert_eq!(setup.timers().len(), 1);

    host.print("r1", "pulling manifest \u{1b}[K\npulling 3e4cb1417446:  50% \u{2595}\u{2588}\u{258f} 2.0 GB/4.0 GB\n");
    let first = events(&setup.tick(), "download");
    assert_eq!(
        (first[0]["completed"].clone(), first[0]["rate"].clone()),
        (json!(2_000_000_000u64), Value::Null)
    );
    host.later(2_000);
    host.print(
        "r1",
        "\rpulling 3e4cb1417446:  75% \u{2595}\u{2588}\u{258f} 3.0 GB/4.0 GB\n",
    );
    assert_eq!(
        events(&setup.tick(), "download")[0]["rate"],
        Value::Null,
        "two samples are not enough"
    );
    host.later(2_000);
    host.print("r1", "\rpulling 3e4cb1417446: 100% \u{2595}\u{2588}\u{258f} 4.0 GB\npulling 2d54db2b9bb2:  50% \u{2595}\u{258f} 500 MB/1.0 GB\n");
    let second = events(&setup.tick(), "download");
    assert_eq!(second[0]["completed"], 4_500_000_000u64);
    assert_eq!(second[0]["rate"], 625_000_000u64, "2.5 GB in 4 s");
    assert_eq!(second[0]["remainingMs"], 800, "0.5 GB left at that speed");
    assert_eq!(
        setup.result("state.read", json!({}))["download"]["completed"],
        4_500_000_000u64
    );

    let tray = Setup::tray();
    assert_eq!(
        tray[0],
        (
            "background.begin".into(),
            json!({ "id": "download", "label": "Downloading qwen3:8b" })
        )
    );
    assert!(tray.contains(&(
        "background.update".into(),
        json!({ "id": "download", "progress": 0.9 })
    )));
    assert!(tray.contains(&(
        "background.update".into(),
        json!({ "id": "download", "detail": "4.19 GB of 4.66 GB" })
    )));

    host.print("r1", "verifying sha256 digest\nwriting manifest\nsuccess\n");
    host.end("r1", "succeeded", Some(0));
    let sent = setup.tick();
    let last = events(&sent, "download");
    assert_eq!(
        (last[0]["state"].clone(), last[0]["completed"].clone()),
        (json!("done"), json!(5_000_000_000u64))
    );
    assert_eq!(events(&sent, "changed").len(), 1);
    assert_eq!(notes(&sent, "notify")[0]["title"], "qwen3:8b downloaded");
    assert_eq!(Setup::tray().last().unwrap().0, "background.end");
    assert!(host.run("r1").is_none(), "forgotten");
    assert!(!host.0.borrow().files.contains_key(FILE));
    assert_eq!(
        setup.result("state.read", json!({}))["download"]["state"],
        "done",
        "the last one ended stays to be seen"
    );
    assert_eq!(
        setup.timers(),
        [papote_plugin_sdk::TimerChange::Stop {
            id: "follow".into()
        }]
    );
}

#[test]
fn a_failed_download_says_why_in_the_bell() {
    let (host, mut setup) = started();
    host.print("r1", "pulling manifest\nError: pull model manifest: 412: The model you are attempting to pull requires a newer version of Ollama.\n");
    host.end("r1", "failed", Some(1));
    let sent = setup.tick();
    let last = &events(&sent, "download")[0];
    assert_eq!(last["state"], "failed");
    assert_eq!(
        last["reason"],
        "pull model manifest: 412: The model you are attempting to pull requires a newer version of Ollama."
    );
    assert_eq!(
        notes(&sent, "notice")[0]["title"],
        "Download of qwen3:8b failed"
    );
    // Silent: the exit code alone.
    let (host, mut setup) = started();
    host.end("r1", "failed", Some(137));
    assert_eq!(
        events(&setup.tick(), "download")[0]["reason"],
        "ollama pull ended before the model was downloaded (exit code 137)"
    );
}

#[test]
fn cancel_stops_the_run_and_is_no_failure() {
    let (host, mut setup) = started();
    assert_eq!(
        setup.result("download.cancel", json!({})),
        json!({ "cancelled": true })
    );
    assert_eq!(host.run("r1").unwrap()["state"], "stopped");
    let sent = setup.tick();
    assert_eq!(events(&sent, "download")[0]["state"], "cancelled");
    assert!(notes(&sent, "notice").is_empty() && notes(&sent, "notify").is_empty());
    assert_eq!(
        setup.result("download.cancel", json!({})),
        json!({ "cancelled": false }),
        "nothing left to cancel"
    );
}

#[test]
fn one_download_at_a_time_and_names_are_checked_first() {
    let (host, mut setup) = started();
    assert_eq!(
        setup.error("download.start", json!({ "name": "qwen3:4b" })),
        "qwen3:8b is downloading: one download at a time."
    );
    let mut fresh = Setup::with(Shared::default());
    assert_eq!(
        fresh.ask("download.start", json!({ "name": "qwen3:8b; rm -rf" }))["error"]["code"],
        -32602
    );
    assert_eq!(
        fresh.ask("download.start", json!({ "name": "--insecure" }))["error"]["code"],
        -32602
    );
    assert_eq!(
        host.run_methods()
            .iter()
            .filter(|m| *m == "run.start")
            .count(),
        1
    );
}

#[test]
fn a_download_whose_size_is_unknown_reads_the_bars() {
    let host = Shared::default();
    let mut setup = Setup::with(host.clone());
    let answer = setup.result("download.start", json!({ "name": "user/model:q4" }));
    assert_eq!(answer["total"], Value::Null, "the registry did not answer");
    host.print(
        "r1",
        "pulling 3e4cb1417446:  25% \u{2595}\u{258f} 1.0 GB/4.0 GB\n",
    );
    let d = &events(&setup.tick(), "download")[0];
    assert_eq!(
        (d["completed"].clone(), d["total"].clone()),
        (json!(1_000_000_000u64), json!(4_000_000_000u64))
    );
}

#[test]
fn an_update_pulls_a_model_ollama_lists_again() {
    let host = Shared::default();
    let mut setup = Setup::with(host.clone());
    let answer = setup.result(
        "download.start",
        json!({ "name": "llama3.2:latest", "update": true }),
    );
    assert_eq!(answer["update"], true);
    assert!(
        setup
            .error("download.cancel", json!({ "x": 1 }))
            .contains("x")
    );
    host.end("r1", "succeeded", Some(0));
    assert_eq!(
        notes(&setup.tick(), "notify")[0]["title"],
        "llama3.2:latest is up to date"
    );
    assert!(
        setup.ask(
            "download.start",
            json!({ "name": "qwen3:8b", "update": true })
        )["error"]
            .is_object(),
        "not on this computer"
    );
}

#[test]
fn a_run_that_is_gone_ends_the_download_as_lost() {
    let (host, mut setup) = started();
    host.0.borrow_mut().runs.clear();
    let sent = setup.tick();
    let d = &events(&sent, "download")[0];
    assert_eq!(
        (d["state"].clone(), d["reason"].clone()),
        (
            json!("failed"),
            json!(
                "Papote lost track of the download: look in the Models list whether it is there."
            )
        ),
        "the core's own words, run.read: no run r1"
    );
    assert!(!host.0.borrow().files.contains_key(FILE));
    assert_eq!(notes(&sent, "notice").len(), 1);
    assert!(
        setup.tick().is_empty(),
        "told once, then nothing is followed"
    );
}

#[test]
fn a_log_far_ahead_is_read_from_near_its_end() {
    let (host, mut setup) = started();
    host.print("r1", &"pulling manifest\n".repeat(20_000));
    host.print(
        "r1",
        "pulling 3e4cb1417446:  75% \u{2595}\u{258f} 3.0 GB/4.0 GB\n",
    );
    setup.tick();
    let d = &events(&setup.tick(), "download")[0];
    assert_eq!(
        d["completed"], 3_000_000_000u64,
        "the end was read at the second tick"
    );
}

#[test]
fn an_ended_run_is_read_to_its_end_before_it_is_forgotten() {
    let (host, mut setup) = started();
    host.print("r1", &"pulling manifest\n".repeat(8_000));
    host.print("r1", "Error: max retries exceeded: unexpected EOF\n");
    host.end("r1", "failed", Some(1));
    let d = &events(&setup.tick(), "download")[0];
    assert_eq!(d["reason"], "max retries exceeded: unexpected EOF");
    assert!(host.run("r1").is_none());
    // One that succeeded with its last lines unread shows the whole size.
    let (host, mut setup) = started();
    host.print(
        "r1",
        "pulling 3e4cb1417446:  75% \u{2595}\u{258f} 3.0 GB/4.0 GB\n",
    );
    setup.tick();
    host.print("r1", &"verifying sha256 digest\n".repeat(8_000));
    host.end("r1", "succeeded", Some(0));
    let d = &events(&setup.tick(), "download")[0];
    assert_eq!(
        (d["state"].clone(), d["completed"].clone()),
        (json!("done"), json!(5_000_000_000u64))
    );
}

/// Prints a bar of the big layer at `percent`, `ms` after the last, and ticks: the download told.
fn at(host: &Shared, setup: &mut Setup, ms: u64, percent: u8) -> Value {
    host.later(ms);
    host.print(
        "r1",
        &format!("\rpulling 3e4cb1417446: {percent:>3}% \u{2595}\u{258f} 4.0 GB\n"),
    );
    events(&setup.tick(), "download")[0].clone()
}

#[test]
fn the_speed_is_measured_between_changes_and_dropped_when_it_stalls() {
    let (host, mut setup) = started();
    at(&host, &mut setup, 0, 10);
    // Ticks with no change add no sample: the speed spans the steps, not the ticks.
    at(&host, &mut setup, 1_000, 10);
    at(&host, &mut setup, 1_000, 20);
    at(&host, &mut setup, 1_000, 20);
    let d = at(&host, &mut setup, 1_000, 30);
    assert_eq!(d["rate"], 200_000_000u64, "0.8 GB in 4 s");
    let d = at(&host, &mut setup, 9_000, 30);
    assert_eq!(d["rate"], 200_000_000u64, "still within the stall limit");
    let d = at(&host, &mut setup, 1_000, 30);
    assert_eq!(
        (d["rate"].clone(), d["remainingMs"].clone()),
        (Value::Null, Value::Null),
        "10 s with no change"
    );
    // Moving again, the speed is measured afresh.
    let d = at(&host, &mut setup, 1_000, 40);
    assert_eq!(d["rate"], Value::Null);
}

#[test]
fn cancel_marks_the_download_only_once_the_stop_is_done() {
    let (host, mut setup) = started();
    host.0.borrow_mut().stop_refusal = Some("run.stop: the run could not be stopped".into());
    assert!(
        setup
            .error("download.cancel", json!({}))
            .contains("could not be stopped")
    );
    let saved = host.0.borrow().files[FILE].clone();
    assert_eq!(
        serde_json::from_str::<Value>(&saved).unwrap()["cancelled"],
        false
    );
    host.0.borrow_mut().stop_refusal = None;
    // Done before the stop came: it stays done.
    host.print("r1", "success\n");
    host.end("r1", "succeeded", Some(0));
    assert_eq!(
        setup.result("download.cancel", json!({})),
        json!({ "cancelled": false })
    );
    assert_eq!(events(&setup.tick(), "download")[0]["state"], "done");
}

#[test]
fn the_stand_in_answers_as_the_core_does() {
    let (host, mut setup) = started();
    host.print("r1", "pulling manifest\n");
    host.end("r1", "failed", Some(1));
    let mut core = host.clone();
    let stopped = Host::run(&mut core, "run.stop", &json!({ "run": "r1" })).unwrap();
    assert_eq!(
        stopped["state"], "failed",
        "an ended run is answered as it is"
    );
    setup.tick();
    assert!(!host.0.borrow().logs.contains_key("r1"), "its log goes too");
    assert_eq!(
        Host::run(&mut core, "run.read", &json!({ "run": "r1" })),
        Err("run.read: no run r1".into())
    );
    setup.result("download.start", json!({ "name": "qwen3:8b" }));
    assert!(host.run("r2").is_some(), "an id is never given twice");
}
