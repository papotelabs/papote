//! What Docker tells in the bell (`notices.rs`, `plugin.rs`): a job that failed in the background,
//! once, marked `noticed` so the tab does not tell it a second time; never an action its call
//! refused, which the tab tells; and nothing Papote would drop, which is left to the tab.

use papote_plugin_sdk::{Outbox, Plugin};
use serde_json::{Value, json};

use super::{Setup, ps_line};
use crate::jobs;
use crate::notices::Notices;

/// The titles of the notices in `out`.
fn titles(out: &mut Outbox) -> Vec<String> {
    out.take()
        .iter()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|message| message["method"] == "notice")
        .map(|message| message["params"]["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// The `jobs` timer `ms` later on the host's clock: the titles it noticed.
fn timer_after(setup: &mut Setup, ms: u64) -> Vec<String> {
    *setup.clock.lock().unwrap() += ms;
    let mut out = Outbox::default();
    Plugin::timer(&mut setup.plugin, jobs::TIMER, &mut out);
    titles(&mut out)
}

/// The titles a call through the plugin's entry noticed, and its answer.
fn handle(setup: &mut Setup, method: &str, params: Value) -> (Vec<String>, bool) {
    let mut out = Outbox::default();
    let ok = Plugin::handle(&mut setup.plugin, method, &params, &mut out).is_ok();
    (titles(&mut out), ok)
}

/// A workspace with one stopped container, `shop-web-1`, whose starts fail.
fn failing_starts() -> Setup {
    let setup = Setup::new(&[]);
    setup.on("docker ps", Ok((0, &ps_line("shop-web-1", "shop", "web", "C:\\Projects\\Shop", "nginx", "exited"), "")));
    setup.on("docker start", Ok((1, "", "Error response from daemon: port is already allocated")));
    setup
}

#[test]
fn the_gate_sends_nothing_papote_would_drop() {
    let mut notices = Notices::default();
    let mut out = Outbox::default();
    assert!(notices.send(&mut out, 0, "a", Some("why")));
    assert!(!notices.send(&mut out, 5_999, "b", None), "within the gap of the last");
    assert!(!notices.send(&mut out, 6_000, "a", None), "the same title within ten minutes");
    assert!(notices.send(&mut out, 6_000, "b", None));
    assert!(notices.send(&mut out, 11 * 60_000, "a", None), "the same title, long after");
    assert_eq!(titles(&mut out), ["a", "b", "a"]);
}

#[test]
fn an_action_its_call_refuses_or_answers_failed_is_no_notice_the_tab_tells_it() {
    let mut setup = failing_starts();
    let (told, ok) = handle(&mut setup, "start", json!({ "ids": ["elsewhere"] }));
    assert_eq!((told.len(), ok), (0, false));
    let (told, ok) = handle(&mut setup, "up", json!({ "file": "none.yml" }));
    assert_eq!((told.len(), ok), (0, false));
    let (told, ok) = handle(&mut setup, "engineStart", json!({ "x": 1 }));
    assert_eq!((told.len(), ok), (0, false));
}

#[test]
fn an_action_that_fails_in_the_background_is_noticed_once_and_marked() {
    let mut setup = failing_starts();
    let (told, ok) = handle(&mut setup, "start", json!({ "ids": ["id-shop-web-1"] }));
    assert_eq!((told.len(), ok), (0, true), "started: nothing to tell yet");
    assert_eq!(timer_after(&mut setup, 1_000), ["Starting containers failed"]);
    let action = &setup.call("actions", json!({})).unwrap()[0];
    assert_eq!((action["state"].clone(), action["noticed"].clone()), (json!("failed"), json!(true)));
    assert!(timer_after(&mut setup, 1_000).is_empty(), "told once");

    // The same failure again within ten minutes: Papote would drop it, so the tab tells it.
    handle(&mut setup, "start", json!({ "ids": ["id-shop-web-1"] }));
    assert!(timer_after(&mut setup, 60_000).is_empty());
    let action = &setup.call("actions", json!({})).unwrap()[0];
    assert_eq!((action["state"].clone(), action["noticed"].clone()), (json!("failed"), json!(false)));
}

#[test]
fn a_compose_up_that_fails_in_the_background_is_noticed_and_marked() {
    let mut setup = Setup::new(&[("compose.yml", "services:\n  app:\n    image: alpine\n")]);
    setup.on("docker compose", Ok((1, "", "Error: port 9000 is already in use")));
    let (told, ok) = handle(&mut setup, "up", json!({ "file": "compose.yml" }));
    assert_eq!((told.len(), ok), (0, true));
    assert_eq!(timer_after(&mut setup, 1_000), ["Bringing up compose.yml failed"]);
    let up = &setup.call("upRuns", json!({})).unwrap()[0];
    assert_eq!((up["state"].clone(), up["noticed"].clone()), (json!("failed"), json!(true)));
}
