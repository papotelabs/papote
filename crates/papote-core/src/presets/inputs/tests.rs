// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::prepared_template::check;
use serde_json::json;

fn input(v: Value) -> PresetInput {
    serde_json::from_value(v).unwrap()
}

fn supplied(v: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(v).unwrap()
}

/// [`super::resolve`] with no conversation known: these inputs name none.
fn resolve(
    inputs: &[PresetInput],
    supplied: &BTreeMap<String, Value>,
) -> Result<BTreeMap<String, InputValue>, String> {
    super::resolve(inputs, supplied, &ConversationTitles::new())
}

fn all() -> Vec<PresetInput> {
    vec![
        input(json!({ "name": "ticket", "type": "text", "required": true })),
        input(json!({ "name": "notes", "type": "multi" })),
        input(
            json!({ "name": "depth", "type": "choice", "choices": ["quick", "full"],
                      "default": "full" }),
        ),
        input(json!({ "name": "urgent", "type": "bool" })),
        input(json!({ "name": "files", "type": "list" })),
    ]
}

#[test]
fn a_well_formed_set_of_inputs_checks_and_round_trips() {
    let inputs = all();
    check_inputs(&inputs).unwrap();
    let back: Vec<PresetInput> =
        serde_json::from_value(serde_json::to_value(&inputs).unwrap()).unwrap();
    assert_eq!(back, inputs);
    let built = PresetInput::new("a_1", InputKind::Text);
    check_inputs(&[built]).unwrap();
}

#[test]
fn a_bad_name_is_refused_with_the_name() {
    for bad in ["", "1abc", "a-b", "a b", "é", &"x".repeat(65)] {
        let err = check_inputs(&[PresetInput::new(bad, InputKind::Text)]).unwrap_err();
        assert!(err.contains("input name"), "{err}");
    }
    let twice = [
        PresetInput::new("a", InputKind::Text),
        PresetInput::new("a", InputKind::Bool),
    ];
    assert!(check_inputs(&twice).unwrap_err().contains("declared twice"));
    let many: Vec<_> = (0..=MAX_INPUTS)
        .map(|i| PresetInput::new(format!("n{i}"), InputKind::Text))
        .collect();
    assert!(check_inputs(&many).unwrap_err().contains("at most"));
}

#[test]
fn labels_choices_and_defaults_must_fit_the_type() {
    let bad = |v: Value| check_inputs(&[input(v)]).unwrap_err();
    assert!(bad(json!({ "name": "a", "type": "text", "label": " " })).contains("label"));
    assert!(bad(json!({ "name": "a", "type": "choice" })).contains("choices"));
    assert!(bad(json!({ "name": "a", "type": "choice", "choices": ["x", "x"] })).contains("twice"));
    assert!(bad(json!({ "name": "a", "type": "choice", "choices": [" "] })).contains("blank"));
    assert!(
        bad(json!({ "name": "a", "type": "text", "choices": ["x"] })).contains("only a `choice`")
    );
    assert!(bad(json!({ "name": "a", "type": "bool", "default": "yes" })).contains("default"));
    assert!(bad(json!({ "name": "a", "type": "list", "default": "x" })).contains("default"));
    assert!(
        bad(json!({ "name": "a", "type": "choice", "choices": ["x"], "default": "y" }))
            .contains("default")
    );
    let long = "x".repeat(MAX_INPUT_VALUE_CHARS + 1);
    assert!(bad(json!({ "name": "a", "type": "text", "default": long })).contains("too long"));
    let items: Vec<String> = vec!["x".into(); MAX_LIST_ITEMS + 1];
    assert!(bad(json!({ "name": "a", "type": "list", "default": items })).contains("items"));
    let unknown = serde_json::from_value::<PresetInput>(json!({ "name": "a", "type": "text",
        "extra": 1 }));
    assert!(unknown.is_err());
    let kind = serde_json::from_value::<PresetInput>(json!({ "name": "a", "type": "radio" }));
    assert!(kind.is_err());
}

#[test]
fn the_template_may_name_only_declared_inputs() {
    let inputs = all();
    let ok = check("{{ input.ticket }} {{ input.files | join(',') }}").unwrap();
    check_declared(&ok, &inputs).unwrap();
    let bad = check("{{ input.ticket }} {{ input.nope }}").unwrap();
    let err = check_declared(&bad, &inputs).unwrap_err();
    assert!(err.contains("input.nope"), "{err}");
}

#[test]
fn values_take_the_type_of_the_input() {
    let got = resolve(
        &all(),
        &supplied(json!({
            "ticket": "PAP-1", "notes": "a\nb", "depth": "quick", "urgent": true,
            "files": ["a.rs", "", "  ", "b.rs"],
        })),
    )
    .unwrap();
    assert_eq!(got["ticket"], InputValue::Text("PAP-1".into()));
    assert_eq!(got["notes"], InputValue::Text("a\nb".into()));
    assert_eq!(got["depth"], InputValue::Text("quick".into()));
    assert_eq!(got["urgent"], InputValue::Flag(true));
    assert_eq!(
        got["files"],
        InputValue::List(vec!["a.rs".into(), "b.rs".into()])
    );
}

#[test]
fn a_list_given_as_text_is_split_by_line_and_blank_lines_go() {
    let got = resolve(
        &all(),
        &supplied(json!({ "ticket": "t", "files": "a\r\n\n b\n" })),
    )
    .unwrap();
    assert_eq!(
        got["files"],
        InputValue::List(vec!["a".into(), " b".into()])
    );
}

#[test]
fn an_empty_optional_input_is_never_undefined() {
    let got = resolve(&all(), &supplied(json!({ "ticket": "t" }))).unwrap();
    assert_eq!(got["notes"], InputValue::Text(String::new()));
    assert_eq!(got["urgent"], InputValue::Flag(false));
    assert_eq!(got["files"], InputValue::List(Vec::new()));
    assert_eq!(got["depth"], InputValue::Text("full".into()), "the default");
    let cleared = resolve(&all(), &supplied(json!({ "ticket": "t", "depth": "" }))).unwrap();
    assert_eq!(cleared["depth"], InputValue::Text(String::new()));
}

#[test]
fn a_default_fills_an_input_the_start_leaves_out() {
    let inputs = [
        input(json!({ "name": "who", "type": "text", "default": "me", "required": true })),
        input(json!({ "name": "on", "type": "bool", "default": true })),
        input(json!({ "name": "l", "type": "list", "default": ["a", "", "b"] })),
    ];
    let got = resolve(&inputs, &BTreeMap::new()).unwrap();
    assert_eq!(got["who"], InputValue::Text("me".into()));
    assert_eq!(got["on"], InputValue::Flag(true));
    assert_eq!(got["l"], InputValue::List(vec!["a".into(), "b".into()]));
}

#[test]
fn a_required_input_left_empty_is_an_error_naming_it() {
    let err = resolve(&all(), &BTreeMap::new()).unwrap_err();
    assert!(
        err.contains("\"ticket\"") && err.contains("required"),
        "{err}"
    );
    let blank = resolve(&all(), &supplied(json!({ "ticket": "   " }))).unwrap_err();
    assert!(blank.contains("required"), "{blank}");
    let list = [input(
        json!({ "name": "f", "type": "list", "required": true }),
    )];
    assert!(resolve(&list, &supplied(json!({ "f": ["", " "] }))).is_err());
    let flag = [input(
        json!({ "name": "b", "type": "bool", "required": true }),
    )];
    assert!(
        resolve(&flag, &BTreeMap::new()).is_ok(),
        "a yes/no is never empty"
    );
}

#[test]
fn a_value_of_the_wrong_kind_or_name_is_refused() {
    let wrong = |v: Value| resolve(&all(), &supplied(v)).unwrap_err();
    assert!(wrong(json!({ "ticket": 3 })).contains("a string"));
    assert!(wrong(json!({ "ticket": "t", "urgent": "yes" })).contains("true or false"));
    assert!(wrong(json!({ "ticket": "t", "files": [1] })).contains("list of strings"));
    assert!(wrong(json!({ "ticket": "t", "files": 4 })).contains("list of strings"));
    assert!(wrong(json!({ "ticket": "t", "depth": "deep" })).contains("choices"));
    assert!(wrong(json!({ "ticket": "t", "nope": 1 })).contains("no input"));
    let long = "x".repeat(MAX_INPUT_VALUE_CHARS + 1);
    assert!(wrong(json!({ "ticket": long })).contains("characters"));
}
