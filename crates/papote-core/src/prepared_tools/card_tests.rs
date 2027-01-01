//! The cards' bounds: a value is compared whole though the card cuts it, and a card that
//! could not show its env names, its edits or the presets it deletes whole is refused.

use super::card::{TOO_LONG, set_confirmation};
use super::delete::{self, DeleteRow, Deletion, delete_text};
use super::describe::Verb;
use super::tests::{described_of, saved};
use crate::confirm::DETAILS_MAX;
use crate::presets::PresetId;
use serde_json::{Value, json};

/// 20 text inputs whose labels are long, the last one's label ending in `last`.
fn inputs(last: &str) -> Value {
    let long = "l".repeat(150);
    let mut list: Vec<Value> = (0..20)
        .map(|n| json!({ "name": format!("i{n}"), "label": long, "type": "text" }))
        .collect();
    list[19]["label"] = json!(format!("{long}{last}"));
    Value::Array(list)
}

#[test]
fn inputs_that_differ_past_the_cut_are_a_change_and_the_card_says_so() {
    let now = saved(&[(
        "own.1",
        json!({ "places": ["start"], "title": "T", "prompt": "p", "syntax": "jinja",
            "inputs": inputs("a") }),
    )]);
    let call = json!({ "presets": [{ "id": "own.1", "preset": { "places": ["start"],
        "title": "T", "prompt": "p", "inputs": inputs("b") } }] });
    let (described, _) = described_of(&now, call);
    assert_eq!(described[0].verb, Verb::Change, "not Same");
    assert_eq!(described[0].fields[0].name, "inputs");
    let (data, whole) = set_confirmation(&described).unwrap();
    assert!(
        data.details
            .contains("(they differ past the first 2000 characters)"),
        "{}",
        data.details
    );
    let tail = format!("{}b", "l".repeat(150));
    assert!(whole.contains(&tail), "the plan holds every value whole");
    assert!(!data.details.contains(&tail));
}

#[test]
fn a_card_whose_edits_do_not_fit_is_refused_not_cut() {
    let call = json!({ "presets": (0..120).map(|n| json!({ "preset": {
        "places": ["start", "new-menu", "conversation/message"],
        "title": format!("{n} {}", "t".repeat(110)), "prompt": "p" } })).collect::<Vec<_>>() });
    let (described, _) = described_of(&Default::default(), call);
    assert_eq!(set_confirmation(&described).unwrap_err(), TOO_LONG);
    assert!(TOO_LONG.contains("send fewer edits"));
}

#[test]
fn a_delete_card_that_cannot_name_every_preset_is_refused() {
    let rows: Vec<DeleteRow> = (1..=200)
        .map(|n| DeleteRow {
            id: PresetId::own(n),
            title: Some("t".repeat(120)),
            what: Deletion::Own,
            stored: String::new(),
        })
        .collect();
    assert_eq!(delete_text(&rows).unwrap_err(), delete::TOO_LONG);
    let (_, details) = delete_text(&rows[..20]).unwrap();
    assert!(details.chars().count() <= DETAILS_MAX);
    // The plan binds each row to what was stored, which the card does not show.
    let mut changed = rows[0].clone();
    changed.stored = "{\"prompt\":\"other\"}".into();
    assert_ne!(
        delete::delete_plan(&rows[..1]),
        delete::delete_plan(&[changed])
    );
}
