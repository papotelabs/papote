//! The Files tab's tree decorations on Files' side: `tree.decorations` merges the contributors of
//! `files.tree.decorations` into one item per path, checks each item and never fails.

use crate::decorations::{MAX_ITEMS, TITLE_MAX, decorations, merge, validate};
use crate::extend::Slots;
use serde_json::{Value, json};

/// A core answering one canned `slot.call`, keeping the params it was sent.
struct Core {
    answer: Result<Value, String>,
    sent: Vec<Value>,
}

impl Slots for Core {
    fn call(&mut self, params: &Value) -> Result<Value, String> {
        self.sent.push(params.clone());
        self.answer.clone()
    }
}

fn deco(path: &str, letter: &str, tone: &str) -> Value {
    json!({ "path": path, "letter": letter, "tone": tone, "title": "t" })
}

fn result(plugin: &str, priority: i64, answer: Value) -> Value {
    json!({ "plugin": plugin, "contribution": "c", "priority": priority, "result": answer })
}

#[test]
fn the_handler_asks_the_slot_with_no_args_and_answers_the_merged_items() {
    let mut core = Core {
        answer: Ok(json!({ "results": [result("git", 0, json!({ "items": [deco("a.rs", "M", "warning")] }))], "errors": [] })),
        sent: Vec::new(),
    };
    let answer = decorations(&mut core);
    assert_eq!(core.sent, [json!({ "slot": "files.tree.decorations", "args": {} })]);
    assert_eq!(answer, json!({ "items": [{ "path": "a.rs", "letter": "M", "tone": "warning", "title": "t" }] }));
}

#[test]
fn a_failing_contributor_is_an_error_entry_never_a_failure() {
    let mut core = Core {
        answer: Ok(json!({
            "results": [result("bad", 0, json!({ "nope": 1 })), result("git", 0, json!({ "items": [deco("a.rs", "U", "success")] }))],
            "errors": [{ "plugin": "slow", "contribution": "x", "code": -32005, "message": "timed out" }],
        })),
        sent: Vec::new(),
    };
    let answer = decorations(&mut core);
    assert_eq!(answer["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        answer["errors"],
        json!([{ "plugin": "bad", "message": "answered no list of items" }, { "plugin": "slow", "message": "timed out" }])
    );
    // The core refusing the call whole is an answer too.
    let mut refused = Core {
        answer: Err("only the plugin that offers a slot calls it".into()),
        sent: Vec::new(),
    };
    let answer = decorations(&mut refused);
    assert_eq!(answer["items"], json!([]));
    assert!(
        answer["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("files.tree.decorations: only the plugin")
    );
}

#[test]
fn one_item_per_path_the_higher_priority_wins_and_a_tie_the_first() {
    let results = [
        result("low", 1, json!({ "items": [deco("a", "M", "warning"), deco("b", "M", "warning")] })),
        result("high", 5, json!({ "items": [deco("a", "D", "danger")] })),
        result("tie", 5, json!({ "items": [deco("a", "A", "success"), deco("c", "A", "success")] })),
    ];
    let (items, errors) = merge(&results);
    assert!(errors.is_empty());
    let got: Vec<(&str, &str)> = items.iter().map(|i| (i["path"].as_str().unwrap(), i["letter"].as_str().unwrap())).collect();
    assert_eq!(got, [("a", "D"), ("b", "M"), ("c", "A")]);
}

#[test]
fn bad_items_are_dropped_good_ones_kept() {
    let good = deco("src/a.rs", "M", "warning");
    assert_eq!(validate(&good), Some(good.clone()));
    assert_eq!(validate(&deco("x", "AB", "neutral")).unwrap()["letter"], "AB");
    assert_eq!(
        validate(&json!({ "path": "x", "letter": "é", "tone": "primary" })).unwrap()["title"],
        "",
        "no title is an empty one"
    );
    for path in ["", "/abs", "a/../b", "..", "a//b", "a\\b", "./a", "a/./b", "C:/x", "dir/", "a\0b"] {
        assert_eq!(validate(&deco(path, "M", "warning")), None, "path {path:?}");
    }
    for letter in ["", "ABC", " "] {
        assert_eq!(validate(&deco("a", letter, "warning")), None, "letter {letter:?}");
    }
    assert_eq!(validate(&deco("a", "M", "purple")), None);
    assert_eq!(validate(&json!({ "path": "a", "letter": "M", "tone": "warning", "title": 3 })), None);
    assert_eq!(
        validate(&json!({ "path": "a", "letter": "M", "tone": "warning", "title": "x".repeat(TITLE_MAX + 1) })),
        None
    );
    assert!(validate(&json!({ "path": "a", "letter": "M", "tone": "warning", "title": "x".repeat(TITLE_MAX) })).is_some());
    assert_eq!(validate(&json!({ "letter": "M", "tone": "warning" })), None);
    assert_eq!(validate(&json!("a")), None);
    let (items, _) = merge(&[result("p", 0, json!({ "items": [good, deco("../x", "M", "warning"), json!(null)] }))]);
    assert_eq!(items.len(), 1);
}

#[test]
fn the_list_is_cut_at_the_most_items() {
    let many: Vec<Value> = (0..MAX_ITEMS + 50).map(|n| deco(&format!("f{n}"), "M", "warning")).collect();
    let (items, _) = merge(&[result("p", 0, json!({ "items": many }))]);
    assert_eq!(items.len(), MAX_ITEMS);
}

#[test]
fn with_no_contributor_there_is_no_item_and_no_error() {
    let mut core = Core {
        answer: Ok(json!({ "results": [], "errors": [] })),
        sent: Vec::new(),
    };
    assert_eq!(decorations(&mut core), json!({ "items": [] }));
    assert_eq!(decorations(&mut crate::extend::NoContributors), json!({ "items": [] }));
}
