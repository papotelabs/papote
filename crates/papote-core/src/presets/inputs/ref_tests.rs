// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::ids::ConversationId;
use serde_json::json;

const ID: &str = "c_01ARZ3NDEKTSV4RRFFQ69G5FAV";
const OTHER: &str = "c_01BX5ZZKBKACTAV9WEVGEMMVRZ";

fn input(v: Value) -> PresetInput {
    serde_json::from_value(v).unwrap()
}

fn supplied(v: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(v).unwrap()
}

fn titles(pairs: &[(&str, &str)]) -> ConversationTitles {
    pairs
        .iter()
        .map(|(id, t)| (ConversationId::parse(id).unwrap(), (*t).to_owned()))
        .collect()
}

fn both() -> Vec<PresetInput> {
    vec![
        input(json!({ "name": "doc", "type": "file", "default": "docs\\a.md" })),
        input(json!({ "name": "ref", "type": "conversation", "required": true })),
    ]
}

#[test]
fn the_two_kinds_have_their_wire_names_and_check() {
    let inputs = both();
    check_inputs(&inputs).unwrap();
    assert_eq!(
        serde_json::to_value(&inputs).unwrap()[0]["type"],
        json!("file")
    );
    assert_eq!(
        serde_json::to_value(InputKind::Conversation).unwrap(),
        json!("conversation")
    );
}

#[test]
fn a_path_is_made_slash_separated_and_kept_relative() {
    assert_eq!(file_path("src\\a b\\main.rs").unwrap(), "src/a b/main.rs");
    assert_eq!(file_path("./x/.hidden/y..z").unwrap(), "./x/.hidden/y..z");
    assert_eq!(file_path("").unwrap(), "");
    for (bad, why) in [
        ("/etc/passwd", "absolute"),
        ("\\root", "absolute"),
        ("C:\\x", "drive"),
        ("c:x", "drive"),
        ("\\\\server\\share", "UNC"),
        ("//server/share", "UNC"),
        ("\\\\?\\C:\\x", "UNC"),
        ("..", "\"..\""),
        ("a/../b", "\"..\""),
        ("a\\..\\..\\b", "\"..\""),
        ("a\nb", "line break"),
    ] {
        let err = file_path(bad).unwrap_err();
        assert!(err.contains(why), "{bad:?}: {err}");
    }
}

#[test]
fn a_file_value_or_default_that_leaves_the_folder_is_refused_naming_the_input() {
    let t = ConversationTitles::new();
    let got = resolve_all(&both(), &supplied(json!({ "doc": "a\\b.rs" })), &t).unwrap();
    assert_eq!(got.0["doc"], InputValue::Text("a/b.rs".into()));
    let defaulted = resolve_all(&both(), &BTreeMap::new(), &t).unwrap();
    assert_eq!(defaulted.0["doc"], InputValue::Text("docs/a.md".into()));
    let err = resolve_all(&both(), &supplied(json!({ "doc": "/x" })), &t).unwrap_err();
    assert!(
        err.starts_with("input \"doc\": ") && err.contains("absolute"),
        "{err}"
    );
    let err = resolve_all(&both(), &supplied(json!({ "doc": 3 })), &t).unwrap_err();
    assert!(err.contains("a string"), "{err}");
    let bad = input(json!({ "name": "f", "type": "file", "default": "../up" }));
    let err = check_inputs(&[bad]).unwrap_err();
    assert!(err.starts_with("input \"f\": `default`: "), "{err}");
    let listed = input(json!({ "name": "f", "type": "file", "choices": ["a"] }));
    assert!(
        check_inputs(&[listed])
            .unwrap_err()
            .contains("only a `choice`")
    );
}

#[test]
fn a_conversation_is_one_line_naming_it_by_title_and_id() {
    let t = titles(&[(ID, "  Fix the\r\nbuild\n\tnow ")]);
    let got = resolve(&both(), &supplied(json!({ "ref": ID })), &t).unwrap();
    assert_eq!(
        got["ref"],
        InputValue::Text(format!("\"Fix the build now\" ({ID})"))
    );
    assert_eq!(
        conversation_line(ID, &titles(&[(ID, "")])).unwrap(),
        format!("\"\" ({ID})")
    );
}

#[test]
fn a_conversation_not_given_is_one_error_whatever_the_reason() {
    // Unknown, deleted and of another workspace all reach the core as an id with no title.
    let t = titles(&[(OTHER, "Elsewhere")]);
    let err = resolve(&both(), &supplied(json!({ "ref": ID })), &t).unwrap_err();
    assert_eq!(
        err,
        format!("input \"ref\": no conversation {ID} in this workspace")
    );
    for bad in [json!("not an id"), json!("m_01ARZ3NDEKTSV4RRFFQ69G5FAV")] {
        let err = resolve(&both(), &supplied(json!({ "ref": bad })), &t).unwrap_err();
        assert!(err.starts_with("input \"ref\": "), "{err}");
    }
    let err = resolve(&both(), &supplied(json!({ "ref": 4 })), &t).unwrap_err();
    assert!(err.contains("a conversation's id"), "{err}");
}

#[test]
fn an_empty_conversation_is_empty_and_may_be_required() {
    let t = ConversationTitles::new();
    for given in [json!({}), json!({ "ref": "" }), json!({ "ref": "  " })] {
        let (values, missing) = resolve_all(&both(), &supplied(given), &t).unwrap();
        assert_eq!(values["ref"], InputValue::Text(String::new()));
        assert_eq!(missing, ["ref"]);
    }
    let err = resolve(&both(), &BTreeMap::new(), &t).unwrap_err();
    assert!(err.contains("required"), "{err}");
}

#[test]
fn a_conversation_takes_no_default_and_no_choices() {
    let with_default = input(json!({ "name": "c", "type": "conversation", "default": ID }));
    let err = check_inputs(std::slice::from_ref(&with_default)).unwrap_err();
    assert!(err.contains("takes no `default`"), "{err}");
    let err = resolve(&[with_default], &BTreeMap::new(), &titles(&[(ID, "T")])).unwrap_err();
    assert!(
        err.contains("`default`"),
        "never used, even unchecked: {err}"
    );
    let listed = input(json!({ "name": "c", "type": "conversation", "choices": ["a"] }));
    assert!(
        check_inputs(&[listed])
            .unwrap_err()
            .contains("only a `choice`")
    );
}

#[test]
fn the_refs_to_look_up_are_the_ids_given_to_conversation_inputs() {
    let inputs = [
        input(json!({ "name": "a", "type": "conversation" })),
        input(json!({ "name": "b", "type": "conversation" })),
        input(json!({ "name": "c", "type": "conversation" })),
        input(json!({ "name": "t", "type": "text" })),
    ];
    let refs = conversation_refs(
        &inputs,
        &supplied(json!({ "a": ID, "b": "nope", "t": OTHER })),
    );
    assert_eq!(refs, [ConversationId::parse(ID).unwrap()]);
}
