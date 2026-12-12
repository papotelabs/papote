//! `slot.list`'s `notAdded`: names for the plugins the core knows that are not added, without
//! breaking "not in `plugins` → not added".

use super::*;
use crate::plugin::manifest::parse;
use serde_json::json;

fn manifest(id: &str, name: &str) -> Manifest {
    let m = json!({ "id": id, "name": name, "version": "1.0.0", "api": 1 });
    match parse(&m.to_string()) {
        Ok(m) => m,
        Err(e) => panic!("{id}: {e}"),
    }
}

fn plugin(id: &str, name: &str) -> SlotPlugin {
    let m = manifest(id, name);
    SlotPlugin {
        id: m.id,
        name: m.name,
    }
}

#[test]
fn the_plugins_found_but_not_added_are_named_apart_in_the_order_found() {
    let mut answer = SlotListAnswer {
        plugins: vec![plugin("dashboard", "Dashboard")],
        ..SlotListAnswer::default()
    };
    let found = [
        manifest("demo", "Demo"),
        manifest("dashboard", "Dashboard"),
        manifest("runner", "Runner"),
    ];
    name_not_added(&mut answer, &found);
    assert_eq!(
        answer.not_added,
        [plugin("demo", "Demo"), plugin("runner", "Runner")]
    );
    // Being named never makes a plugin added.
    assert_eq!(answer.plugins, [plugin("dashboard", "Dashboard")]);
    let wire = serde_json::to_value(&answer.not_added).unwrap_or_default();
    assert_eq!(
        wire,
        json!([{ "id": "demo", "name": "Demo" }, { "id": "runner", "name": "Runner" }])
    );
}

#[test]
fn an_answer_of_before_not_added_still_reads() {
    let old: Result<SlotListAnswer, _> = serde_json::from_value(json!({
        "contributions": [], "unavailable": [], "errors": [], "plugins": [], "withheld": [] }));
    assert!(old.is_ok_and(|a| a.not_added.is_empty()));
}
