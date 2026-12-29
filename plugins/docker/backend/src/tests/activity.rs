//! What Docker tells the status bar's tray (`activity.rs`): its background jobs while they run,
//! ended however they end, and the engine's boot past its start command.

use papote_plugin_sdk::background::take_sent;
use serde_json::{Value, json};

use super::{Setup, connections_setup, ps_line};
use crate::activity::{BOOT_LIMIT_MS, PROBE_EVERY_MS};

/// The `background.*` notifications sent on this thread since the last read, as
/// `(method, params)`.
fn sent() -> Vec<(String, Value)> {
    let read = |line: &String| {
        let message: Value = serde_json::from_str(line).unwrap();
        (message["method"].as_str().unwrap().to_owned(), message["params"].clone())
    };
    take_sent().iter().map(read).collect()
}

fn methods(sent: &[(String, Value)]) -> Vec<&str> {
    sent.iter().map(|(method, _)| method.as_str()).collect()
}

fn hold(setup: &Setup, on: bool) {
    *setup.hold.lock().unwrap() = on;
}

/// A tick `ms` later on the host's clock.
fn tick_after(setup: &mut Setup, ms: u64) {
    *setup.clock.lock().unwrap() += ms;
    setup.plugin.tick();
}

#[test]
fn a_compose_up_is_shown_until_it_ends_and_its_duration_is_the_next_ones_estimate() {
    let mut setup = Setup::new(&[("compose.yml", "services:\n  app:\n    image: alpine\n")]);
    setup.on("docker compose", Ok((0, "", "")));
    hold(&setup, true);
    take_sent();

    setup.call("up", json!({ "file": "compose.yml" })).unwrap();
    let started = sent();
    setup.plugin.tick();
    let running = sent();
    // As if it had started a minute and a half ago.
    setup.plugin.jobs.ups.get_mut("compose.yml").unwrap().started_at -= 90;
    hold(&setup, false);
    setup.plugin.tick();
    let ended = sent();
    setup.call("up", json!({ "file": "compose.yml" })).unwrap();
    let again = sent();

    assert_eq!(methods(&started), ["background.begin"], "{started:?}");
    assert_eq!(started[0].1["label"], "Bringing up compose.yml");
    assert!(started[0].1.get("estimate").is_none(), "no run before it");
    assert!(running.is_empty(), "nothing is told while it runs: {running:?}");
    assert_eq!(methods(&ended), ["background.end"]);
    assert_eq!(ended[0].1["id"], started[0].1["id"]);
    assert!(again[0].1["estimate"]["remainingMs"].as_u64().is_some_and(|ms| ms >= 90_000), "{again:?}");
}

#[test]
fn a_compose_up_that_fails_is_no_longer_shown_and_gives_no_estimate() {
    let mut setup = Setup::new(&[("compose.yml", "services:\n  app:\n    image: alpine\n")]);
    setup.on("docker compose", Ok((1, "", "pull access denied")));
    take_sent();
    setup.call("up", json!({ "file": "compose.yml" })).unwrap();
    setup.plugin.tick();
    assert_eq!(methods(&sent()), ["background.begin", "background.end"]);
    setup.call("up", json!({ "file": "compose.yml" })).unwrap();
    assert!(sent()[0].1.get("estimate").is_none());
}

#[test]
fn a_scan_is_shown_until_the_time_it_runs_to_and_ends_when_stopped() {
    let mut setup = connections_setup();
    hold(&setup, true);
    take_sent();

    let scan = setup.call("scan", json!({ "project": "shop", "seconds": 30 })).unwrap();
    let started = sent();
    setup.call("scanStop", json!({})).unwrap();
    let stopped = sent();

    assert_eq!(methods(&started), ["background.begin"], "{started:?}");
    assert_eq!(started[0].1["label"], "Scanning the connections of shop");
    assert_eq!(started[0].1["estimate"]["endAt"].as_u64(), scan["until"].as_u64().map(|secs| secs * 1000));
    assert_eq!(methods(&stopped), ["background.end"]);
}

#[test]
fn containers_being_stopped_are_shown_by_what_the_tab_says() {
    let mut setup = Setup::new(&[]);
    hold(&setup, true);
    setup.on("docker ps", Ok((0, &ps_line("shop-web-1", "shop", "web", "C:\\Projects\\Shop", "nginx", "running"), "")));
    take_sent();
    setup.call("stop", json!({ "ids": ["id-shop-web-1"] })).unwrap();
    let started = sent();
    assert_eq!(methods(&started), ["background.begin"]);
    assert_eq!(started[0].1["label"], "Stopping 1 container");
}

/// A setup whose engine start command ended well, the engine not answering yet.
fn booting() -> Setup {
    let mut setup = Setup::new(&[]);
    setup.on("docker desktop", Ok((0, "", "")));
    take_sent();
    setup.call("engineStart", json!({})).unwrap();
    let started = sent();
    assert_eq!(methods(&started), ["background.begin"], "{started:?}");
    assert_eq!(started[0].1["label"], "Starting Docker Desktop");
    setup.plugin.tick();
    let waiting = sent();
    assert_eq!(methods(&waiting), ["background.update"], "the command ended, the engine boots: {waiting:?}");
    assert_eq!(waiting[0].1["detail"], "Waiting for the engine to answer");
    setup
}

#[test]
fn the_engines_start_stays_shown_while_it_boots_until_it_answers() {
    let mut setup = booting();
    setup.on("docker version", Ok((1, "", "Cannot connect to the Docker daemon")));
    setup.on("docker version", Ok((0, "27.0\n", "")));

    // Asked, not answering; asked again, answering.
    tick_after(&mut setup, PROBE_EVERY_MS);
    tick_after(&mut setup, 1_000);
    assert!(sent().is_empty(), "still booting");
    tick_after(&mut setup, PROBE_EVERY_MS);
    tick_after(&mut setup, 1_000);

    assert_eq!(methods(&sent()), ["background.end"]);
    let asked = setup.started.lock().unwrap().iter().filter(|(run, _)| run.args[0] == "version").count();
    assert_eq!(asked, 2, "in the background, never waited for");
    // What the start took in all is the next one's estimate.
    setup.call("engineStart", json!({})).unwrap();
    assert!(sent()[0].1["estimate"]["remainingMs"].is_u64());
}

#[test]
fn a_boot_ends_when_the_tab_lists_the_containers_or_at_the_limit() {
    let mut setup = booting();
    setup.on("docker ps", Ok((0, &ps_line("shop-web-1", "shop", "web", "C:\\Projects\\Shop", "nginx", "running"), "")));
    let listed = setup.call("containers", json!({})).unwrap();
    assert_eq!(listed["state"], "available", "{listed}");
    assert_eq!(methods(&sent()), ["background.end"]);

    let mut setup = booting();
    setup.on("docker version", Ok((1, "", "Cannot connect to the Docker daemon")));
    tick_after(&mut setup, PROBE_EVERY_MS);
    assert!(sent().is_empty());
    tick_after(&mut setup, BOOT_LIMIT_MS);
    assert_eq!(methods(&sent()), ["background.end"], "an engine that never answers is not shown for ever");
}
