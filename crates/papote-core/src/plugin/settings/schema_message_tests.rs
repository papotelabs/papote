use super::SettingSchema;
use serde_json::json;

fn schema(v: serde_json::Value) -> SettingSchema {
    serde_json::from_value(v).unwrap()
}

#[test]
fn a_number_below_its_minimum_names_the_label_and_the_unit() {
    let s = schema(
        json!({ "type": "integer", "title": "Containers refresh", "minimum": 2,
                           "unit": "seconds" }),
    );
    assert_eq!(
        s.check_labeled("refreshSeconds", &json!(1)),
        Err("Containers refresh must be at least 2 seconds.".into())
    );
    assert_eq!(s.check_labeled("refreshSeconds", &json!(2)), Ok(()));
}

#[test]
fn two_bounds_say_the_range_and_one_bound_says_at_most() {
    let both = schema(json!({ "type": "integer", "title": "IMAP server 1: port",
                              "minimum": 1, "maximum": 65535 }));
    for bad in [0, 70000] {
        assert_eq!(
            both.check_labeled("imap1Port", &json!(bad)),
            Err("IMAP server 1: port must be from 1 to 65535.".into())
        );
    }
    let top = schema(json!({ "type": "number", "title": "Idle", "maximum": 9.5, "unit": "min" }));
    assert_eq!(
        top.check_labeled("idle", &json!(10)),
        Err("Idle must be at most 9.5 min.".into())
    );
}

#[test]
fn a_pattern_never_shows_its_regex_and_a_missing_title_falls_back_to_the_key() {
    let s = schema(json!({ "type": "string", "pattern": "^[A-Za-z0-9.:-]*$" }));
    let e = s.check_labeled("imap1Host", &json!("a b")).unwrap_err();
    assert_eq!(
        e,
        "imap1Host has a character or a format that is not allowed."
    );
    assert!(!e.contains("A-Za-z"));
}

#[test]
fn an_array_item_pattern_never_shows_its_regex_and_keeps_the_item_index() {
    let s = schema(json!({ "type": "array", "title": "Hosts",
        "items": { "type": "string", "pattern": "^[a-z]+$" } }));
    let e = s.check_labeled("hosts", &json!(["ok", "a b"])).unwrap_err();
    assert_eq!(
        e,
        "Hosts: item 1 has a character or a format that is not allowed."
    );
    assert!(!e.contains("[a-z]") && !e.contains('^'));
    assert_eq!(s.check_labeled("hosts", &json!(["ok", "fine"])), Ok(()));
}

#[test]
fn other_refusals_stay_plain_sentences_with_the_label() {
    let s = schema(json!({ "type": "integer", "title": "Port" }));
    assert_eq!(
        s.check_labeled("p", &json!("x")),
        Err("Port: not a whole number.".into())
    );
    let pick = schema(json!({ "type": "string", "title": "Mode", "enum": ["a"] }));
    assert_eq!(
        pick.check_labeled("m", &json!("b")),
        Err("Mode must be one of the choices offered.".into())
    );
}
