//! The Files editor's calls on a project that is not trusted, against the fake rust-analyzer of
//! `reload_fake.rs`: nothing yet while it loads, the reload an editor's call lets through itself,
//! a refusal, and what a project that failed to load answers.

use serde_json::{Value, json};

use crate::reload_fake::{ASKS, Analyzer, MAIN, asks, project, run, untrusted};

const EVIL: &str = "[env]\nLD_PRELOAD = \"evil.so\"\n";

fn at() -> Value {
    json!({ "position": { "line": 2, "col": 13 } })
}

#[test]
fn editor_calls_while_the_project_loads_answer_none_yet_and_formatting_still_runs() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { scans: true, ..asks() }]);
    for method in ["hover", "definition", "references"] {
        assert_eq!(run.editor(method, at()), json!({ "items": [], "rev": 3 }), "{method}");
    }
    let completion = run.editor("completion", at());
    assert_eq!((completion["items"].clone(), completion["incomplete"].clone()), (json!([]), json!(true)), "{completion}");
    for method in ["textDocument/hover", "textDocument/definition", "textDocument/references", "textDocument/completion"] {
        assert!(run.heard(0, method).is_empty(), "{method}: not asked, it would answer nothing");
    }
    // The unsaved text still reaches rust-analyzer.
    let typed = "fn main() {\n    let s = String::new(); // typed\n}\n";
    run.editor("definition", json!({ "position": { "line": 2, "col": 13 }, "text": typed }));
    let told = |message: &Value| message["params"]["textDocument"]["text"] == typed || message["params"]["contentChanges"][0]["text"] == typed;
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
    let hover = run.editor("hover", at());
    assert!(hover["items"][0]["markdown"].as_str().is_some_and(|text| text.contains("String")), "{hover}");
}

#[test]
fn workspace_symbols_while_the_project_loads_are_none_yet() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { scans: true, ..asks() }]);
    let found = run.plugin_handle("workspaceSymbols", json!({ "workspace": "w", "slot": "files.symbols", "args": { "query": "main" } }));
    assert_eq!(found, json!({ "items": [] }));
    assert!(run.heard(0, "workspace/symbol").is_empty(), "not asked: it would answer nothing");
}

#[test]
fn an_editor_call_lets_the_reload_asked_for_through_itself() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![asks()]);
    // The first call starts rust-analyzer, reads that it asks for a reload, and lets it through.
    assert_eq!(run.editor("hover", at()), json!({ "items": [], "rev": 3 }));
    assert_eq!(run.first().autoreload, [json!(true), json!(false)], "lent and taken back within the call");
    // No tick: the next call finds the load ended, checks the files and asks.
    let hover = run.editor("hover", at());
    assert!(hover["items"][0]["markdown"].as_str().is_some_and(|text| text.contains("String")), "{hover}");
}

#[test]
fn an_editor_call_whose_check_refuses_stops_rust_analyzer_and_says_why() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { scans: true, ..asks() }]);
    run.call("status", json!({})).expect("status");
    run.files.borrow_mut().insert(".cargo/config.toml".to_owned(), EVIL.to_owned());
    run.analyzers[0].borrow_mut().status(Some(ASKS), true);
    let refused = run.editor("hover", at());
    assert!(refused["error"].as_str().is_some_and(|why| why.contains(".cargo/config.toml sets env")), "{refused}");
    assert!(run.first().ended && run.first().lent() == 0, "stopped, no reload");
}

#[test]
fn format_on_save_whose_check_refuses_gives_the_text_back() {
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { scans: true, ..asks() }]);
    run.call("status", json!({})).expect("status");
    run.files.borrow_mut().insert(".cargo/config.toml".to_owned(), EVIL.to_owned());
    run.analyzers[0].borrow_mut().status(Some(ASKS), true);
    let text = "fn main() {   }\n";
    let saved = run.editor("formatOnSave", json!({ "text": text }));
    assert_eq!(saved, json!({ "path": "src/main.rs", "version": "v1", "rev": 3, "text": text }), "the save goes on");
    assert!(run.first().ended && run.heard(0, "textDocument/formatting").is_empty(), "stopped, nothing formatted");
}

#[test]
fn a_project_that_failed_to_load_is_not_asked_again_for_completions() {
    let failed = "Failed to load workspaces: cargo metadata failed";
    let mut run = run(untrusted(), &project("1.89.0\n"), vec![Analyzer { troubled: Some(("error", failed)), ..asks() }]);
    run.hover().expect_err("not loaded");
    let completion = run.editor("completion", at());
    assert_eq!(completion, json!({ "items": [], "rev": 3 }), "no incomplete: the editor would ask for ever");
}
