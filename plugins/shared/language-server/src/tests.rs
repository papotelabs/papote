//! Native tests of the shared parts: the server stopped when idle and when a start-time setting
//! changes, the capped diagnostics, the start's budget, the size bound on files, and a launch.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use papote_plugin_common::backend::TIMER;
use papote_plugin_common::host::Host;
use papote_plugin_common::server::Server;
use papote_plugin_common::session::Session;
use papote_plugin_sdk::Outbox;
use papote_plugin_sdk::TimerChange;
use papote_plugin_sdk::programs::Request;
use serde_json::{Value, json};

use crate::driver::{Driver, MAX_DIAGNOSTICS, capped};
use crate::testing::{FakeHost, ROOT, fake};
use crate::{budget, files, launch};

/// A server started as `fake-server --stdio` in `/data`.
struct Fake;

impl Server for Fake {
    const NAME: &'static str = "fake-server";
    const BUSY: &'static str = "loading";
    const PLUGIN: &'static str = "Fake";

    fn start(host: &mut dyn Host, _settings: &Value) -> Result<Session<Self>, String> {
        launch::launch(host, Request::new("fake-server", ["--stdio"]), "fake", ROOT.to_owned(), json!({}))
    }

    fn config_of(settings: &Value) -> Value {
        settings.clone()
    }

    fn workspace_capabilities() -> Value {
        json!({})
    }

    fn language_id(_path: &str) -> Result<&'static str, String> {
        Ok("fake")
    }

    fn is_source(path: &str) -> bool {
        path.ends_with(".fake")
    }
}

/// A driver over two fake servers, with the wires of both.
fn driver(restart_on: &'static [&'static str]) -> (Driver<Fake>, Vec<std::rc::Rc<std::cell::RefCell<crate::testing::Wire>>>, FakeHost) {
    let (first, one) = fake(HashMap::new());
    let (second, two) = fake(HashMap::new());
    let host = FakeHost::new(&[]).server(first).server(second);
    let asked = FakeHost { asked: std::rc::Rc::clone(&host.asked), ..FakeHost::new(&[]) };
    (Driver::new(Box::new(host), restart_on), vec![one, two], asked)
}

fn status(driver: &mut Driver<Fake>, out: &mut Outbox) -> Value {
    driver.call_tool("status", &json!({}), out).expect("status")
}

#[test]
fn an_idle_server_is_stopped_and_the_next_call_starts_another() {
    let (mut driver, wires, asked) = driver(&[]);
    let mut out = Outbox::default();
    assert_eq!(status(&mut driver, &mut out)["running"], true);
    driver.timer(TIMER, &mut out);
    assert!(!wires[0].borrow().ended, "not idle yet");

    out.take_timers();
    driver.timer_at(TIMER, &mut out, Instant::now() + Duration::from_secs(10 * 60));
    assert!(wires[0].borrow().ended, "stopped after 10 minutes without a call");
    assert_eq!(out.take_timers(), vec![TimerChange::Stop { id: TIMER.to_owned() }], "its timer stops with it");

    assert_eq!(status(&mut driver, &mut out)["running"], true);
    assert_eq!(asked.asked.borrow().spawns.len(), 2, "started again on the next call");
}

#[test]
fn the_idle_minutes_are_a_setting_and_zero_is_never() {
    let (mut driver, wires, _) = driver(&[]);
    let mut out = Outbox::default();
    driver.set_settings(&json!({ "idleMinutes": 0 }), &mut out);
    status(&mut driver, &mut out);
    let used = Instant::now();
    driver.timer_at(TIMER, &mut out, used + Duration::from_secs(20 * 60));
    assert!(!wires[0].borrow().ended);

    driver.set_settings(&json!({ "idleMinutes": 2 }), &mut out);
    driver.timer_at(TIMER, &mut out, used + Duration::from_secs(21 * 60));
    assert!(wires[0].borrow().ended, "21 minutes is past 2");
}

#[test]
fn a_setting_read_at_the_start_restarts_the_server_and_another_does_not() {
    let (mut driver, wires, asked) = driver(&["trusted"]);
    let mut out = Outbox::default();
    driver.set_settings(&json!({ "trusted": true, "other": 1 }), &mut out);
    status(&mut driver, &mut out);
    driver.set_settings(&json!({ "trusted": true, "other": 2 }), &mut out);
    assert!(!wires[0].borrow().ended);

    driver.set_settings(&json!({ "trusted": false, "other": 2 }), &mut out);
    assert!(wires[0].borrow().ended, "turned off: the server started trusted is stopped");
    status(&mut driver, &mut out);
    assert_eq!(asked.asked.borrow().spawns.len(), 2);
}

fn item(severity: &str) -> Value {
    json!({ "line": 1, "severity": severity, "message": severity })
}

#[test]
fn diagnostics_are_capped_errors_first_with_the_whole_counts() {
    let warnings: Vec<Value> = (0..MAX_DIAGNOSTICS).map(|_| item("warning")).collect();
    let errors: Vec<Value> = (0..3).map(|_| item("error")).collect();
    let answer = json!({ "errors": 3, "warnings": MAX_DIAGNOSTICS, "files": [
        { "path": "a.fake", "items": warnings },
        { "path": "b.fake", "items": errors },
    ] });
    let answer = capped(answer);
    let files = answer["files"].as_array().expect("files");
    assert_eq!(files[0]["items"].as_array().map(Vec::len), Some(MAX_DIAGNOSTICS - 3));
    assert_eq!(files[1]["items"].as_array().map(Vec::len), Some(3), "every error is kept");
    assert_eq!(answer["errors"], 3);
    assert!(answer["truncated"].as_str().unwrap_or_default().contains(&format!("of {}", MAX_DIAGNOSTICS + 3)));

    let small = json!({ "files": [{ "path": "a.fake", "items": [item("error")] }] });
    assert_eq!(capped(small.clone()), small);
}

#[test]
fn a_step_of_a_start_takes_what_is_left_of_the_calls_budget() {
    assert_eq!(budget::step(Duration::from_secs(20)), Duration::from_secs(20), "no call: the cap");
    budget::within(Duration::from_secs(5), || {
        assert!(budget::step(Duration::from_secs(20)) <= Duration::from_secs(5));
        assert_eq!(budget::step(Duration::from_secs(2)), Duration::from_secs(2));
    });
    budget::within(Duration::ZERO, || assert_eq!(budget::step(Duration::from_secs(20)), Duration::from_secs(1), "a second at least"));
    assert_eq!(budget::step_ms(Duration::from_secs(3)), 3000);
}

#[test]
fn a_file_past_the_bound_is_refused_before_it_is_read() {
    let dir = std::env::temp_dir().join(format!("papote-ls-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    std::fs::write(dir.join("small.ts"), "let a = 1;\n").expect("small");
    let big = std::fs::File::create(dir.join("big.js")).expect("big");
    big.set_len(files::MAX_BYTES + 1).expect("sized");
    assert_eq!(files::read_text(&dir, "small.ts").as_deref(), Ok("let a = 1;\n"));
    let refused = files::read_text(&dir, "big.js").expect_err("refused");
    assert!(refused.contains("big.js") && refused.contains("4 MiB"), "{refused}");
    assert!(files::is_file(&dir, "small.ts") && !files::is_file(&dir, "none.ts"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_launch_spawns_the_request_as_given_and_initialises_it() {
    let (pipe, _wire) = fake(HashMap::new());
    let mut host = FakeHost::new(&[]).server(pipe);
    let request = Request::new("node", ["/global/cli.mjs", "--stdio"]);
    let session = launch::launch::<Fake>(&mut host, request, "fake", ROOT.to_owned(), json!({})).expect("started");
    assert_eq!(session.root(), ROOT);
    let spawned = host.asked.borrow().spawns[0].clone();
    assert_eq!((spawned.program.as_str(), spawned.args.clone(), spawned.cwd), ("node", vec!["/global/cli.mjs".to_owned(), "--stdio".to_owned()], None));
    assert_eq!(spawned.timeout_ms, Some(u32::MAX), "the plugin stops it, not a timeout");

    let mut host = FakeHost::new(&[]);
    let refused = launch::launch::<Fake>(&mut host, Request::new("node", ["x"]), "fake", ROOT.to_owned(), json!({})).map(|_| ()).expect_err("missing");
    assert!(refused.contains("node was not found"), "{refused}");
}
