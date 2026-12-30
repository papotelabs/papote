//! How the lent `cargo.autoreload` is taken back, against the fake rust-analyzer of
//! `reload_fake.rs`: within the call that checked the files, whatever else rust-analyzer writes
//! meanwhile; withdrawn when not pulled; rust-analyzer stopped when it keeps it; the files checked
//! again when the lent load ends. And the editor's calls while the project loads.

use std::time::Instant;

use papote_plugin_common::session::RETURN_WITHIN;
use serde_json::json;

use crate::reload_fake::{ASKS, Analyzer, MAIN, asks, project, run, untrusted};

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
    run.call("status", json!({})).expect("status");
    run.tick();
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
    run.call("status", json!({})).expect("status");
    let asked = Instant::now();
    let stopped = run.hover().expect_err("stopped");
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
fn editor_calls_while_the_project_loads_answer_none_yet_and_formatting_still_runs() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { scans: true, ..asks() }]);
    let at = json!({ "position": { "line": 2, "col": 13 } });
    for method in ["hover", "definition", "references"] {
        assert_eq!(run.editor(method, at.clone()), json!({ "items": [], "rev": 3 }), "{method}");
    }
    let completion = run.editor("completion", at.clone());
    assert_eq!((completion["items"].clone(), completion["incomplete"].clone()), (json!([]), json!(true)), "{completion}");
    for method in ["textDocument/hover", "textDocument/definition", "textDocument/references", "textDocument/completion"] {
        assert!(run.heard(0, method).is_empty(), "{method}: not asked, it would answer nothing");
    }
    // The unsaved text still reaches rust-analyzer.
    let typed = "fn main() {\n    let s = String::new(); // typed\n}\n";
    run.editor("definition", json!({ "position": { "line": 2, "col": 13 }, "text": typed }));
    let told = |message: &serde_json::Value| message["params"]["textDocument"]["text"] == typed || message["params"]["contentChanges"][0]["text"] == typed;
    assert!(run.first().heard.iter().any(told), "the typing was told");
    // Formatting reads the file alone.
    run.editor("format", json!({}));
    let saved = run.editor("formatOnSave", json!({ "text": MAIN }));
    assert_eq!(saved["text"], MAIN, "{saved}");
    assert_eq!(run.heard(0, "textDocument/formatting").len(), 2);

    // Loaded: the editor's questions are asked.
    run.analyzers[0].borrow_mut().status(Some(ASKS), true);
    run.tick();
    run.tick();
    let hover = run.editor("hover", at);
    assert!(hover["items"][0]["markdown"].as_str().is_some_and(|text| text.contains("String")), "{hover}");
}
