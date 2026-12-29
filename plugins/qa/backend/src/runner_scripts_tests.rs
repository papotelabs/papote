//! The Runner's script names, asked through QA's slot `qa.scripts`.

use super::*;
use std::cell::RefCell;

/// A core answering `answer`, keeping what it was asked.
struct Core {
    answer: Result<Value, String>,
    asked: RefCell<Vec<Value>>,
}

impl Slots for Core {
    fn call(&self, params: &Value) -> Result<Value, String> {
        self.asked.borrow_mut().push(params.clone());
        self.answer.clone()
    }
}

fn core(answer: Result<Value, String>) -> Core {
    Core {
        answer,
        asked: RefCell::new(Vec::new()),
    }
}

#[test]
fn asks_the_slot_and_answers_the_names_in_order() {
    let c = core(Ok(
        json!({ "results": [{ "plugin": "runner", "priority": 0, "result": { "names": ["hello", "fails", "broken"] } }], "errors": [] }),
    ));
    assert_eq!(
        runner_scripts(&c),
        json!({ "names": ["hello", "fails", "broken"] })
    );
    assert_eq!(
        *c.asked.borrow(),
        [json!({ "slot": "qa.scripts", "args": {} })]
    );
}

#[test]
fn no_contributor_a_refusal_or_a_failed_one_is_no_names() {
    let cases = [
        Err("qa.scripts: not offered".to_owned()),
        Ok(json!({ "results": [], "errors": [] })),
        Ok(json!({ "results": [], "errors": [{ "plugin": "runner", "message": "timed out" }] })),
        Ok(json!({ "results": [{ "plugin": "runner", "result": { "nope": true } }] })),
        Ok(json!({ "results": [{ "plugin": "runner", "result": { "names": "dev" } }] })),
        Ok(json!("odd")),
    ];
    for answer in cases {
        assert_eq!(
            runner_scripts(&core(answer.clone())),
            json!({ "names": [] }),
            "{answer:?}"
        );
    }
    assert_eq!(runner_scripts(&NoSlots), json!({ "names": [] }));
}

#[test]
fn keeps_only_names_a_scenario_takes_once_each_ignoring_case() {
    let long = "x".repeat(NAME_MAX + 1);
    let fits = "y".repeat(NAME_MAX);
    let answer = json!({ "results": [
        { "result": { "names": ["dev", 3, "", " padded", "two\nlines", long, fits, "DEV"] } },
        { "result": { "names": ["Build", "dev"] } },
    ] });
    assert_eq!(
        names_of(&answer),
        ["dev".to_owned(), fits, "Build".to_owned()]
    );
}

#[test]
fn offers_at_most_the_most_names() {
    let many: Vec<String> = (0..MAX_NAMES + 20).map(|i| format!("s{i}")).collect();
    let names = names_of(&json!({ "results": [{ "result": { "names": many } }] }));
    assert_eq!(names.len(), MAX_NAMES);
    assert_eq!(names.last().map(String::as_str), Some("s499"));
}
