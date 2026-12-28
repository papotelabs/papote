//! The answer of a handler that merges the contributors of one slot: `{ items, errors? }`.

use serde_json::{Map, Value, json};

/// The answer to a handler from `called`, the result of the core's `slot.call` on `slot`. A call
/// the core refused answers no items and one error from `core`. Otherwise `merge` takes the
/// contributors' `results` and gives the items and the errors it found; the errors the core
/// reports for the contributors come after them, each logged. `errors` is left out when none.
pub fn merged(slot: &str, called: Result<Value, String>, merge: impl FnOnce(&[Value]) -> (Vec<Value>, Vec<Value>)) -> Value {
    let answer = match called {
        Ok(answer) => answer,
        Err(why) => return json!({ "items": [], "errors": [{ "plugin": "core", "message": format!("{slot}: {why}") }] }),
    };
    let results = answer["results"].as_array().map_or(&[][..], Vec::as_slice);
    let (items, mut errors) = merge(results);
    for e in answer["errors"].as_array().into_iter().flatten() {
        errors.push(json!({ "plugin": e["plugin"].as_str().unwrap_or("?"), "message": e["message"].as_str().unwrap_or("failed") }));
    }
    for e in &errors {
        eprintln!(
            "files: {} failed on {slot}: {}",
            e["plugin"].as_str().unwrap_or("?"),
            e["message"].as_str().unwrap_or("")
        );
    }
    let mut out = Map::new();
    out.insert("items".into(), Value::Array(items));
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Array(errors));
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_items_and_one_error(results: &[Value]) -> (Vec<Value>, Vec<Value>) {
        (results.to_vec(), vec![json!({ "plugin": "merge", "message": "own error" })])
    }

    #[test]
    fn a_refused_call_answers_one_core_error() {
        let answer = merged("a.slot", Err("denied".into()), |_| panic!("nothing to merge"));
        assert_eq!(answer, json!({ "items": [], "errors": [{ "plugin": "core", "message": "a.slot: denied" }] }));
    }

    #[test]
    fn the_contributors_errors_follow_the_merges_with_defaults() {
        let called = Ok(json!({ "results": [1, 2], "errors": [{ "plugin": "p", "message": "boom" }, {}] }));
        let answer = merged("a.slot", called, all_items_and_one_error);
        assert_eq!(
            answer,
            json!({
                "items": [1, 2],
                "errors": [
                    { "plugin": "merge", "message": "own error" },
                    { "plugin": "p", "message": "boom" },
                    { "plugin": "?", "message": "failed" },
                ],
            })
        );
    }

    #[test]
    fn no_error_leaves_out_the_errors_key() {
        let answer = merged("a.slot", Ok(json!({ "results": [], "errors": [] })), |_| (vec![json!("x")], vec![]));
        assert_eq!(answer, json!({ "items": ["x"] }));
    }
}
