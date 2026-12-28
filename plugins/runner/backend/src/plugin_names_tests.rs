//! The `scriptNames` handler QA's slot `qa.scripts` calls: the names alone, from the file alone.

use super::*;
use crate::plugin::Runner;
use crate::testing::{Desk, FakeCore, temp_dir};
use papote_plugin_sdk::Outbox;
use std::cell::RefCell;
use std::rc::Rc;

/// A runner over a fresh folder, its scripts folder, and what its core was asked.
fn lab() -> (Runner, std::path::PathBuf, Rc<RefCell<Desk>>) {
    let dir = temp_dir("names");
    let desk = Rc::new(RefCell::new(Desk::default()));
    let scripts = dir.join("workspace").join(".papote").join("runner");
    (Runner::new(Box::new(FakeCore(desk.clone())), &scripts, dir.join("data")), scripts, desk)
}

/// The core's params of a slot contributor's call.
fn params() -> Value {
    json!({ "workspace": "lab", "slot": "qa.scripts", "args": {} })
}

#[test]
fn answers_the_names_in_the_files_order_and_nothing_else_never_asking_the_core() {
    let (mut runner, scripts, desk) = lab();
    std::fs::create_dir_all(&scripts).unwrap();
    let file = json!({ "version": 1, "scripts": [
        { "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1" } },
        { "name": "broken", "command": "" },
        { "command": "no name" },
        { "name": "Hello", "command": "echo hi" },
    ] });
    std::fs::write(scripts.join("runner.json"), file.to_string()).unwrap();
    let mut out = Outbox::default();
    let answer = runner.handle(HANDLER, &params(), &mut out).unwrap();
    // An entry that does not check out still has its name: a scenario may name it.
    assert_eq!(answer, json!({ "names": ["dev", "broken", "Hello"] }));
    assert!(desk.borrow().asked.is_empty(), "the core is never asked");
    assert!(out.take().is_empty(), "no timer, no event");
}

#[test]
fn a_missing_file_is_no_names_and_an_unreadable_one_a_failure() {
    let (mut runner, scripts, _) = lab();
    let mut out = Outbox::default();
    assert_eq!(runner.handle(HANDLER, &params(), &mut out).unwrap(), json!({ "names": [] }));
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join("runner.json"), "{ not json").unwrap();
    let e = runner.handle(HANDLER, &json!({}), &mut out).unwrap_err();
    assert!(e.message.starts_with(".papote/runner/runner.json cannot be read: "), "{}", e.message);
}
