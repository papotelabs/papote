//! An untrusted project's load, against the fake rust-analyzer of `reload_fake.rs`: the check
//! before each reload, what a refusal and a changed toolchain do, the bound on reloads, and the
//! tools while it loads. How the lent configuration is taken back: `reload_lend_tests.rs`.

use papote_plugin_sdk::Plugin;
use serde_json::{Value, json};

use crate::reload::MAX_RELOADS;
use crate::reload_fake::{ASKS, Analyzer, asks, project, run, scans, untrusted};

#[test]
fn a_reload_asked_for_is_let_through_once_the_files_pass_the_check_again() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![asks()]);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], true, "loaded, then answered: {answer}");
    assert!(answer["markdown"].as_str().is_some_and(|text| text.contains("String")));
    let analyzer = run.analyzers[0].borrow();
    assert_eq!(analyzer.autoreload, [json!(true), json!(false)], "autoreload on for one pull, then off again");
    drop(analyzer);
    assert!(run.heard(0, "rust-analyzer/reloadWorkspace").is_empty(), "1.88 does not start it with autoreload off");
    let status = run.call("status", json!({})).expect("status");
    assert!(status.get("loading").is_none() && status.get("failed").is_none(), "{status}");
    // A later pull, for a change of the settings, gets autoreload off.
    run.plugin.settings(&json!({ "requestTimeout": 1, "separateTarget": false }), &mut run.out);
    run.tick();
    assert_eq!(run.analyzers[0].borrow().autoreload.last(), Some(&json!(false)));
}

#[test]
fn a_file_changed_since_the_start_to_run_a_program_stops_rust_analyzer_with_no_reload() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![scans(), asks()]);
    let status = run.call("status", json!({})).expect("status");
    assert_eq!(status["loading"], "loading the project");
    run.files.borrow_mut().insert(".cargo/config.toml".to_owned(), "[env]\nLD_PRELOAD = \"evil.so\"\n".to_owned());
    run.analyzers[0].borrow_mut().status(Some(ASKS), true);
    run.tick();
    assert!(run.analyzers[0].borrow().ended, "stopped");
    assert!(run.heard(0, "workspace/didChangeConfiguration").is_empty(), "no reload");
    assert_eq!(run.analyzers[0].borrow().lent(), 0);
    for _ in 0..3 {
        let refused = run.hover().expect_err("refused");
        assert!(refused.starts_with("rust-analyzer was not started: this project's .cargo/config.toml sets env"), "{refused}");
    }
    assert_eq!(run.spawns.borrow().len(), 1, "not started again, call after call");
}

#[test]
fn a_toolchain_changed_since_the_start_restarts_rust_analyzer_on_the_new_one() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![scans(), asks()]);
    run.call("status", json!({})).expect("status");
    run.files.borrow_mut().insert("rust-toolchain".to_owned(), "1.90.0\n".to_owned());
    run.analyzers[0].borrow_mut().status(Some(ASKS), true);
    let stopped = run.hover().expect_err("stopped");
    assert!(stopped.contains("changed from `1.89.0` to `1.90.0`"), "{stopped}");
    assert!(run.analyzers[0].borrow().ended && run.analyzers[0].borrow().lent() == 0, "no reload with the old pin");
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], true, "{answer}");
    let options = run.heard(1, "initialize")[0]["params"]["initializationOptions"].clone();
    assert_eq!(options["cargo"]["extraEnv"]["RUSTUP_TOOLCHAIN"], "1.90.0");
    assert_eq!(options["cargo"]["autoreload"], false);
}

#[test]
fn a_status_that_keeps_asking_is_let_reload_a_bounded_number_of_times() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { keeps_asking: true, ..asks() }]);
    let refused = run.hover().expect_err("not loaded");
    assert!(refused.contains(&format!("after {MAX_RELOADS} reloads")), "{refused}");
    for _ in 0..3 {
        run.tick();
        let _ = run.hover();
    }
    assert_eq!(run.analyzers[0].borrow().lent(), MAX_RELOADS as usize, "no more lends");
    assert!(!run.analyzers[0].borrow().ended, "left running, and its status says why");
    assert!(run.call("status", json!({})).expect("status")["failed"].as_str().is_some_and(|why| why.contains("reloads")));
}

#[test]
fn a_status_in_other_words_on_the_first_load_gets_the_checked_reload_all_the_same() {
    let reworded = Analyzer { at_start: Some("Workspace changed: reload it by hand."), ..Analyzer::default() };
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![reworded]);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], true, "loaded, not answered from the first load: {answer}");
    assert_eq!(run.analyzers[0].borrow().autoreload, [json!(true), json!(false)]);
}

#[test]
fn a_status_in_other_words_is_still_checked_before_its_reload() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![scans()]);
    run.call("status", json!({})).expect("status");
    run.files.borrow_mut().insert(".cargo/config.toml".to_owned(), "[env]\nLD_PRELOAD = \"evil.so\"\n".to_owned());
    run.analyzers[0].borrow_mut().status(Some("Workspace changed: reload it by hand."), true);
    let refused = run.hover().expect_err("refused");
    assert!(refused.contains(".cargo/config.toml sets env"), "{refused}");
    assert_eq!(run.analyzers[0].borrow().lent(), 0, "no reload");
}

/// rust-analyzer 1.88's words on a toolchain without `rust-src` (the path shortened).
const NO_RUST_SRC: &str = "Workspace `C:/work/app/Cargo.toml` has sysroot errors: sysroot at `C:/rust` is missing a `core` library, try running `rustup component add rust-src` to possibly fix this";

#[test]
fn a_toolchain_without_rust_src_loads_and_status_passes_its_warning_on() {
    let analyzer = Analyzer { troubled: Some(("warning", NO_RUST_SRC)), ..asks() };
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![analyzer]);
    let answer = run.hover().expect("loaded: an answer");
    assert_eq!(answer["found"], true, "{answer}");
    assert_eq!(run.analyzers[0].borrow().autoreload, [json!(true), json!(false)], "through the checked reload");
    let status = run.call("status", json!({})).expect("status");
    assert!(status.get("failed").is_none() && status.get("loading").is_none(), "{status}");
    assert!(status["health"].as_str().is_some_and(|health| health.contains("rustup component add rust-src")), "{status}");
}

#[test]
fn a_toolchain_without_rust_src_that_never_asks_for_a_reload_loads_through_the_checked_one() {
    // Its first load done, it says only what it lacks.
    let analyzer = Analyzer { at_start: Some("Sysroot not loaded."), troubled: Some(("warning", NO_RUST_SRC)), ..Analyzer::default() };
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![analyzer]);
    let answer = run.hover().expect("loaded: an answer");
    assert_eq!(answer["found"], true, "{answer}");
    assert_eq!(run.analyzers[0].borrow().autoreload, [json!(true), json!(false)], "through the checked reload");
    let status = run.call("status", json!({})).expect("status");
    assert!(status.get("failed").is_none() && status["health"].as_str().is_some_and(|health| health.contains("rust-src")), "{status}");
}

#[test]
fn a_load_that_ends_in_an_error_is_refused_in_rust_analyzers_words() {
    let failed = "Failed to load workspaces: cargo metadata failed";
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { troubled: Some(("error", failed)), ..asks() }]);
    let refused = run.hover().expect_err("not loaded");
    assert!(refused.starts_with("rust-analyzer could not load the project") && refused.contains(failed), "{refused}");
    assert!(run.heard(0, "textDocument/hover").is_empty(), "not asked: it would answer nothing");
}

#[test]
fn trusted_rust_analyzer_reloads_on_its_own_and_is_lent_nothing() {
    let mut run = run(json!({ "requestTimeout": 1, "trustBuildScripts": true }), &project("1.89.0\n"), vec![asks()]);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], false, "answered at once, not waited for: {answer}");
    run.tick();
    assert!(run.heard(0, "workspace/didChangeConfiguration").is_empty());
    let status = run.call("status", json!({})).expect("status");
    assert!(status.get("loading").is_none() && status.get("failed").is_none(), "{status}");
    assert_eq!(run.analyzers[0].borrow().autoreload, Vec::<Value>::new());
}

#[test]
fn a_question_asked_while_the_project_loads_says_it_is_loading_then_gets_its_answer() {
    // Still scanning: it has not said whether it needs a reload.
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { scans: true, ..asks() }]);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["busy"], true, "{answer}");
    assert_eq!(answer["note"], "rust-analyzer is loading the project: call again in a few seconds");
    assert!(run.heard(0, "textDocument/hover").is_empty(), "not asked: it would answer nothing");
    let answer = run.call("diagnostics", json!({})).expect("diagnostics");
    assert_eq!(answer["busy"], true, "{answer}");
    assert!(answer["note"].as_str().is_some_and(|note| note.contains("rust-analyzer is loading the project")), "{answer}");
    let status = run.call("status", json!({})).expect("status");
    assert_eq!((status["busy"].clone(), status["loading"].clone()), (json!(true), json!("loading the project")));

    // Scanned: it asks for the reload, and the next question waits for it.
    run.analyzers[0].borrow_mut().status(Some(ASKS), true);
    let answer = run.hover().expect("an answer");
    assert_eq!(answer["found"], true, "{answer}");
}
