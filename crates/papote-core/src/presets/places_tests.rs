//! Several places and declared inputs on a preset: the checks of a change, and what the merged
//! list says about them (`places`, `needs`, `needsDialog`).

use super::merge::{PreparedPreset, merge, narrow, plugin_presets};
use super::tests::{options, plugins};
use super::*;
use crate::plugin::prepared::NEW_MENU_PLACE;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn change(v: Value) -> PresetChange {
    serde_json::from_value(v).unwrap()
}

fn own(v: Value) -> Result<(), String> {
    let mut base = json!({ "title": "T", "prompt": "Hi", "syntax": "jinja" });
    base.as_object_mut()
        .unwrap()
        .extend(v.as_object().unwrap().clone());
    check_own(&change(base))
}

fn listed(saved: Vec<(&str, Value)>) -> Vec<PreparedPreset> {
    let saved: BTreeMap<PresetId, PresetChange> = saved
        .into_iter()
        .map(|(id, v)| (PresetId::parse(id).unwrap(), change(v)))
        .collect();
    merge(&plugins(), &saved, &options()).presets
}

#[test]
fn an_own_preset_takes_one_or_more_places_and_a_lone_place_still_reads() {
    own(json!({ "places": ["start"] })).unwrap();
    own(json!({ "places": ["start", "new-menu", "conversation/message"] })).unwrap();
    own(json!({ "place": "start" })).unwrap();
    assert_eq!(change(json!({ "place": "start" })).each_place(), ["start"]);
    let err = own(json!({})).unwrap_err();
    assert!(err.contains("1 to 8 `places`"), "{err}");
    let err = own(json!({ "places": [] })).unwrap_err();
    assert!(err.contains("`places`"), "{err}");
    let err = own(json!({ "place": "start", "places": ["start"] })).unwrap_err();
    assert!(err.contains("use `places`"), "{err}");
    let err = own(json!({ "places": ["start", "start"] })).unwrap_err();
    assert!(err.contains("twice"), "{err}");
    let nine: Vec<String> = (0..=MAX_PLACES).map(|i| format!("files.menu{i}")).collect();
    assert!(own(json!({ "places": nine })).is_err());
    let err = own(json!({ "places": ["start", "conversation/item"] })).unwrap_err();
    assert!(err.contains("takes no preset"), "{err}");
}

#[test]
fn the_new_menu_place_gives_only_the_facts_every_place_gives() {
    assert_eq!(NEW_MENU_PLACE, "new-menu");
    own(json!({ "places": ["new-menu"], "prompt": "{{ fact.workspace }} {{ fact.plugin }}" }))
        .unwrap();
    let err = own(json!({ "places": ["new-menu"], "prompt": "{{ fact.path }}" })).unwrap_err();
    assert!(
        err.contains("{path}") && err.contains("\"new-menu\""),
        "{err}"
    );
    let err = own(json!({ "places": ["new-menu"], "prompt": "{{ fact.message }}" })).unwrap_err();
    assert!(err.contains("{message}"), "{err}");
}

#[test]
fn the_fact_check_runs_per_place_and_marks_the_places_that_lack_a_fact() {
    let prompt = json!("Re: {{ fact.message }}");
    // One place that serves the whole template is enough to keep the preset.
    own(json!({ "places": ["new-menu", "conversation/message"], "prompt": prompt })).unwrap();
    // No place serves it: refused, naming the first.
    let err = own(json!({ "places": ["new-menu", "start"], "prompt": prompt })).unwrap_err();
    assert!(
        err.contains("{message}") && err.contains("\"new-menu\""),
        "{err}"
    );

    let list = listed(vec![(
        "own.1",
        json!({ "places": ["new-menu", "conversation/message", "files.tree-row"], "title": "T",
                "prompt": prompt, "syntax": "jinja" }),
    )]);
    let p = list.iter().find(|p| p.id == PresetId::own(1)).unwrap();
    assert_eq!(
        p.places,
        ["new-menu", "conversation/message", "files.tree-row"]
    );
    assert_eq!(p.place, "new-menu", "the old field: the first place");
    let lacks: Vec<(&str, Vec<&str>)> = p
        .needs
        .iter()
        .map(|n| {
            (
                n.place.as_str(),
                n.facts.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        lacks,
        [("new-menu", vec!["message"])],
        "an owner-named menu's facts are its owner's: not judged here"
    );
}

#[test]
fn a_legacy_row_lists_its_single_place_as_a_list_of_one() {
    let list = listed(vec![(
        "own.1",
        json!({ "place": "start", "title": "T", "prompt": "Hello {workspace}" }),
    )]);
    let p = list.iter().find(|p| p.id == PresetId::own(1)).unwrap();
    assert_eq!(
        (p.place.as_str(), p.places.as_slice()),
        ("start", ["start".to_owned()].as_slice())
    );
    assert!(p.needs.is_empty());
    assert!(!p.needs_dialog);
    // A plugin's preset names its manifest's place as a list of one.
    let q = list
        .iter()
        .find(|p| p.id.as_str() == "files.review")
        .unwrap();
    assert_eq!(q.places, ["files.tree-row"]);
}

#[test]
fn a_dashed_fact_is_used_and_needed_in_the_legacy_form_and_once_converted_to_jinja() {
    let legacy = change(json!({ "places": ["start"], "title": "T", "prompt": "PR {pr-number}" }));
    let upgraded = legacy.clone().upgraded();
    assert_eq!(upgraded.syntax, TemplateSyntax::Jinja);
    for (label, row) in [("legacy", legacy), ("jinja", upgraded)] {
        let list = listed(vec![("own.1", serde_json::to_value(&row).unwrap())]);
        let p = list.iter().find(|p| p.id == PresetId::own(1)).unwrap();
        assert_eq!(p.uses.fact, ["pr-number"], "{label}");
        let needed: Vec<(&str, Vec<&str>)> = p
            .needs
            .iter()
            .map(|n| {
                (
                    n.place.as_str(),
                    n.facts.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(needed, [("start", vec!["pr-number"])], "{label}");
    }
}

#[test]
fn inputs_are_checked_with_the_preset_and_the_template_names_only_declared_ones() {
    own(json!({ "places": ["start"], "prompt": "{{ input.ticket }}",
                "inputs": [{ "name": "ticket", "type": "text" }] }))
    .unwrap();
    let err = own(json!({ "places": ["start"], "prompt": "{{ input.ticket }}" })).unwrap_err();
    assert!(
        err.contains("input.ticket") && err.contains("does not declare"),
        "{err}"
    );
    let err = own(json!({ "places": ["start"], "prompt": "x",
                          "inputs": [{ "name": "1bad", "type": "text" }] }))
    .unwrap_err();
    assert!(err.contains("`inputs`") && err.contains("1bad"), "{err}");
}

#[test]
fn needs_dialog_when_there_are_inputs_or_an_env_name() {
    let list = listed(vec![
        (
            "own.1",
            json!({ "places": ["start"], "title": "A", "prompt": "plain", "syntax": "jinja" }),
        ),
        (
            "own.2",
            json!({ "places": ["start"], "title": "B", "prompt": "{{ input.t }}", "syntax": "jinja",
                    "inputs": [{ "name": "t", "type": "text" }] }),
        ),
        (
            "own.3",
            json!({ "places": ["start"], "title": "C", "prompt": "{{ env.USER_NAME }}",
                    "syntax": "jinja" }),
        ),
    ]);
    let dialog = |n: u32| {
        list.iter()
            .find(|p| p.id == PresetId::own(n))
            .unwrap()
            .needs_dialog
    };
    assert_eq!((dialog(1), dialog(2), dialog(3)), (false, true, true));
    let two = list.iter().find(|p| p.id == PresetId::own(2)).unwrap();
    assert_eq!(two.inputs.len(), 1);
    assert_eq!(two.syntax, TemplateSyntax::Jinja);
    let plugin = list
        .iter()
        .find(|p| p.id.as_str() == "files.review")
        .unwrap();
    assert!(
        !plugin.needs_dialog,
        "a plugin's preset with no inputs opens unsent"
    );
}

#[test]
fn an_override_keeps_the_manifests_places_and_may_replace_its_inputs() {
    let err = check_override(&change(json!({ "places": ["start"] }))).unwrap_err();
    assert!(err.contains("keeps its `places`"), "{err}");
    check_override(&change(
        json!({ "inputs": [{ "name": "a", "type": "bool" }] }),
    ))
    .unwrap();
    let err = check_override(&change(
        json!({ "inputs": [{ "name": "a b", "type": "bool" }] }),
    ))
    .unwrap_err();
    assert!(err.contains("`inputs`"), "{err}");

    let saved = [(
        "files.review",
        json!({ "prompt": "{{ input.who }}", "syntax": "jinja",
                "inputs": [{ "name": "who", "type": "text" }] }),
    )];
    let list = listed(saved.to_vec());
    let p = list
        .iter()
        .find(|p| p.id.as_str() == "files.review")
        .unwrap();
    assert!(p.edited && p.needs_dialog);
    assert_eq!(p.inputs[0].name, "who");
    assert_eq!(p.syntax, TemplateSyntax::Jinja);
}

#[test]
fn a_change_equal_to_the_shipped_inputs_is_not_kept() {
    let snapshot = plugins();
    let (_, entry) = plugin_presets(&snapshot)
        .remove(&PresetId::parse("files.review").unwrap())
        .unwrap();
    let kept = narrow(change(json!({ "inputs": [] })), entry);
    assert_eq!(kept.inputs, None, "the shipped preset has none");
    let differs = narrow(
        change(json!({ "inputs": [{ "name": "a", "type": "text" }] })),
        entry,
    );
    assert!(differs.inputs.is_some());
}

#[test]
fn a_manifest_preset_with_inputs_serves_them() {
    let mut input = inputs::PresetInput::new("who", inputs::InputKind::Choice);
    input.choices = vec!["a".into(), "b".into()];
    input.default = Some(inputs::InputDefault::Text("a".into()));
    input.required = true;
    let v = serde_json::to_value(&input).unwrap();
    assert_eq!(
        v,
        json!({ "name": "who", "type": "choice", "choices": ["a", "b"], "default": "a",
                "required": true })
    );
}
