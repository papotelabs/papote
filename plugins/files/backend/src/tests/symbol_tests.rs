//! Workspace symbols on Files' side: `symbols.search` merges the contributors of `files.symbols`
//! in priority order, checks each item, de-duplicates, caps, and never fails on a contributor.

use super::Ws;
use crate::extend::Slots;
use crate::symbols::{DEFAULT_LIMIT, MAX_LIMIT, merge, search, validate};
use serde_json::{Value, json};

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

fn sym(name: &str, path: &str, line: u64) -> Value {
    json!({ "name": name, "kind": "function", "path": path, "line": line })
}

fn result(plugin: &str, priority: i64, answer: Value) -> Value {
    json!({ "plugin": plugin, "contribution": "c", "priority": priority, "result": answer })
}

#[test]
fn the_handler_asks_the_slot_with_query_and_default_limit() {
    let mut core = Core {
        answer: Ok(json!({ "results": [result("ra", 0, json!({ "items": [sym("parse", "src/a.rs", 3)] }))], "errors": [] })),
        sent: Vec::new(),
    };
    let answer = search(&mut core, &json!({ "query": "par" })).unwrap();
    assert_eq!(
        core.sent,
        [json!({ "slot": "files.symbols", "args": { "query": "par", "limit": DEFAULT_LIMIT } })]
    );
    assert_eq!(answer, json!({ "items": [sym("parse", "src/a.rs", 3)] }));
}

#[test]
fn the_limit_is_checked_and_capped() {
    let mut core = Core {
        answer: Ok(json!({ "results": [], "errors": [] })),
        sent: Vec::new(),
    };
    search(&mut core, &json!({ "query": "", "limit": 100000 })).unwrap();
    assert_eq!(core.sent[0]["args"]["limit"], MAX_LIMIT);
    assert!(search(&mut core, &json!({ "query": "x", "limit": 0 })).is_err());
    assert!(search(&mut core, &json!({ "query": "x", "limit": "3" })).is_err());
    assert!(search(&mut core, &json!({ "limit": 3 })).is_err());
    assert!(search(&mut core, &json!({ "query": "x", "other": 1 })).is_err());
    assert_eq!(core.sent.len(), 1);
}

#[test]
fn merge_orders_by_priority_dedupes_and_caps() {
    let results = [
        result("low", 0, json!({ "items": [sym("a", "x.rs", 1), sym("b", "x.rs", 2)] })),
        result("high", 5, json!({ "items": [sym("a", "x.rs", 1), sym("c", "y.rs", 1)] })),
        result("bad", 9, json!({ "nope": 1 })),
    ];
    let (items, errors) = merge(&results, 10);
    let names: Vec<&str> = items.iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["a", "c", "b"]);
    assert_eq!(errors, [json!({ "plugin": "bad", "message": "answered no list of items" })]);
    assert_eq!(merge(&results, 2).0.len(), 2);
    // Same name and path on another line is another symbol.
    let (items, _) = merge(&[result("p", 0, json!({ "items": [sym("a", "x.rs", 1), sym("a", "x.rs", 9)] }))], 10);
    assert_eq!(items.len(), 2);
}

#[test]
fn validate_keeps_good_items_and_drops_bad_ones() {
    let good = json!({ "name": "f", "kind": "enumMember", "path": "src/a.rs", "line": 2, "col": 4, "container": "m" });
    assert_eq!(validate(&good), Some(good.clone()));
    assert_eq!(
        validate(&json!({ "name": "f", "kind": "class", "path": "a.rs", "line": 1, "container": "" }))
            .unwrap()
            .get("container"),
        None
    );
    for bad in [
        json!({ "name": "f", "kind": "nope", "path": "a.rs", "line": 1 }),
        json!({ "name": "", "kind": "class", "path": "a.rs", "line": 1 }),
        json!({ "name": "f", "kind": "class", "path": "../a.rs", "line": 1 }),
        json!({ "name": "f", "kind": "class", "path": "/a.rs", "line": 1 }),
        json!({ "name": "f", "kind": "class", "path": "C:/a.rs", "line": 1 }),
        json!({ "name": "f", "kind": "class", "path": "a\\b.rs", "line": 1 }),
        json!({ "name": "f", "kind": "class", "path": "a.rs", "line": 0 }),
        json!({ "name": "f", "kind": "class", "path": "a.rs", "line": 1, "col": -1 }),
        json!({ "name": "f", "kind": "class", "path": "a.rs" }),
    ] {
        assert_eq!(validate(&bad), None, "{bad}");
    }
}

#[test]
fn a_refused_call_and_failing_contributors_are_error_entries() {
    let mut refused = Core {
        answer: Err("only the plugin that offers a slot calls it".into()),
        sent: Vec::new(),
    };
    let answer = search(&mut refused, &json!({ "query": "x" })).unwrap();
    assert_eq!(answer["items"], json!([]));
    assert_eq!(answer["errors"][0]["plugin"], "core");
    let mut slow = Core {
        answer: Ok(json!({ "results": [], "errors": [{ "plugin": "slow", "code": -32005, "message": "timed out" }] })),
        sent: Vec::new(),
    };
    let answer = search(&mut slow, &json!({ "query": "x" })).unwrap();
    assert_eq!(answer["errors"], json!([{ "plugin": "slow", "message": "timed out" }]));
}

#[test]
fn the_handler_is_wired() {
    let mut ws = Ws::new("symbols", &[]);
    // No contributor in a native test: an empty list.
    assert_eq!(ws.handler("symbols.search", json!({ "query": "x" })).unwrap(), json!({ "items": [] }));
    assert!(ws.handler("symbols.search", json!({})).is_err());
}
