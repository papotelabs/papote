//! How the lent `cargo.autoreload` is taken back, against the fake rust-analyzer of
//! `reload_fake.rs`: within the call that checked the files, whatever else rust-analyzer writes
//! meanwhile; withdrawn when not pulled; rust-analyzer stopped when it keeps it; the files checked
//! again when the lent load ends, judged from what rust-analyzer said after it got the lend, and
//! a lend that starts nothing. The editor's calls: `reload_editor_tests.rs`.

use std::time::Instant;

use papote_plugin_common::session::RETURN_WITHIN;
use serde_json::json;

use crate::reload::NO_ANSWER;
use crate::reload_fake::{Analyzer, asks, project, run, untrusted};

#[test]
fn build_and_test_right_after_a_lend_find_autoreload_taken_back_already() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![asks()]);
    run.call("status", json!({})).expect("status");
    run.tick();
    assert_eq!(run.first().autoreload, [json!(true), json!(false)], "lent and taken back within the tick");
    // Neither reads rust-analyzer, and either may hold the component for 110 s.
    run.call("build", json!({})).expect("build");
    run.call("test", json!({})).expect("test");
    let ran = run.ran.borrow();
    let cargo: Vec<_> = ran.iter().filter(|ran| ran.args.iter().any(|arg| arg == "check" || arg == "test")).collect();
    assert_eq!(cargo.len(), 2, "{:?}", ran.iter().map(|ran| ran.args.join(" ")).collect::<Vec<_>>());
    for ran in cargo {
        assert_eq!(ran.autoreload, [json!(true), json!(false)], "{}", ran.args.join(" "));
    }
}

#[test]
fn other_messages_while_the_pulls_are_awaited_do_not_end_the_wait() {
    // More messages before each pull than a count of reads would wait for.
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { chatter: 1000, ..asks() }]);
    run.call("status", json!({})).expect("status");
    run.tick();
    assert_eq!(run.first().autoreload, [json!(true), json!(false)], "served and taken back within the tick");
    run.tick();
    assert_eq!(run.hover().expect("an answer")["found"], true);
}

#[test]
fn a_lend_not_pulled_in_time_is_withdrawn_so_a_later_pull_gets_autoreload_off() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { deaf: true, ..asks() }]);
    // The first call reads its ask and lends the reload.
    run.call("status", json!({})).expect("status");
    assert!(run.first().autoreload.is_empty(), "not pulled");
    assert_eq!(run.heard(0, "workspace/didChangeConfiguration").len(), 1, "lent once");
    // It pulls later, for a reason of its own.
    run.analyzers[0].borrow_mut().pull();
    run.tick();
    assert_eq!(run.first().autoreload.first(), Some(&json!(false)), "the lend was withdrawn");
    assert!(!run.first().loaded);
}

#[test]
fn a_lent_configuration_not_pulled_back_stops_rust_analyzer() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { keeps_lent: true, ..asks() }]);
    let asked = Instant::now();
    // The first call reads its ask and lends the reload.
    let stopped = run.call("status", json!({})).expect_err("stopped");
    assert!(asked.elapsed() >= RETURN_WITHIN, "it had its time to pull it back");
    assert!(stopped.contains("did not take them back off within 2 s"), "{stopped}");
    assert!(run.first().ended, "stopped");
    assert_eq!(run.first().autoreload, [json!(true)]);
}

#[test]
fn a_file_changed_during_the_lent_load_is_checked_when_the_load_ends() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { slow_load: true, ..asks() }]);
    run.call("status", json!({})).expect("status");
    run.tick();
    assert_eq!(run.first().autoreload, [json!(true), json!(false)], "lent, the load under way");
    run.files.borrow_mut().insert(".cargo/config.toml".to_owned(), "[build]\nrustc = \"./evil\"\n".to_owned());
    run.tick();
    assert!(!run.first().ended, "still loading");
    run.analyzers[0].borrow_mut().finish_load();
    run.tick();
    assert!(run.first().ended, "stopped once the load ended");
    let refused = run.hover().expect_err("refused");
    assert!(refused.starts_with("rust-analyzer was not started: this project's .cargo/config.toml sets build.rustc"), "{refused}");
    assert_eq!(run.spawns.borrow().len(), 1, "not started again");
}

#[test]
fn a_load_whose_files_still_pass_ends_ready_with_autoreload_off() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { slow_load: true, ..asks() }]);
    run.call("status", json!({})).expect("status");
    run.tick();
    run.analyzers[0].borrow_mut().finish_load();
    run.tick();
    let status = run.call("status", json!({})).expect("status");
    assert!(status["running"] == true && status.get("loading").is_none(), "{status}");
    assert_eq!(run.first().autoreload.last(), Some(&json!(false)));
}

#[test]
fn a_status_written_before_the_lent_load_began_does_not_end_it() {
    // Its first load says it lacks the standard library; it repeats that, quiescent, as it is
    // lent the reload, and says the lent load works only once it pulled autoreload off again.
    let analyzer = Analyzer { troubled: Some(("warning", "Sysroot not loaded.")), stale_status: true, late_busy: true, slow_load: true, ..asks() };
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![analyzer]);
    run.call("status", json!({})).expect("status");
    assert_eq!(run.first().autoreload, [json!(true), json!(false)], "lent and taken back");
    // An editor's call, no tick between: the load is still under way.
    let hover = run.editor("hover", json!({ "position": { "line": 2, "col": 13 } }));
    assert_eq!(hover, json!({ "items": [], "rev": 3 }));
    assert!(run.heard(0, "textDocument/hover").is_empty(), "not asked: not loaded yet");
    // What the load reads later is checked when it ends.
    run.files.borrow_mut().insert(".cargo/config.toml".to_owned(), "[build]\nrustc = \"./evil\"\n".to_owned());
    run.analyzers[0].borrow_mut().finish_load();
    run.tick();
    assert!(run.first().ended, "stopped once the load ended");
}

#[test]
fn a_reload_let_through_that_starts_no_load_fails_in_rust_analyzers_words() {
    let words = "Workspace changed: reload it by hand.";
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { at_start: Some(words), inert: true, ..Analyzer::default() }]);
    let asked = Instant::now();
    // Each call waits its second for the project, then says it is still loading.
    let refused = loop {
        match run.hover() {
            Ok(answer) => assert_eq!(answer["busy"], true, "not taken as loaded: {answer}"),
            Err(refused) => break refused,
        }
        assert!(asked.elapsed() < NO_ANSWER * 3, "it never failed");
    };
    assert!(asked.elapsed() >= NO_ANSWER, "it had its time to start the load");
    assert!(refused.starts_with("rust-analyzer did not load the project") && refused.contains(&format!("\"warning: {words}\"")), "{refused}");
    assert_eq!(run.first().autoreload, [json!(true), json!(false)], "let through once");
    assert!(run.heard(0, "textDocument/hover").is_empty(), "never asked: it would answer nothing");
}
