//! Names read through a subscript with a constant key (`fact["pr-number"]`), the form the legacy
//! conversion writes for a name `fact.name` cannot spell.

use super::legacy::legacy_to_jinja;
use super::*;

fn names(set: &BTreeSet<String>) -> Vec<&str> {
    set.iter().map(String::as_str).collect()
}

#[test]
fn a_fact_looked_up_by_a_double_quoted_key_is_listed() {
    let info = check(r#"{{ fact["pr-number"] }}"#).unwrap();
    assert_eq!(names(&info.fact), ["pr-number"]);
}

#[test]
fn a_fact_looked_up_by_a_single_quoted_key_is_listed() {
    let info = check("{{ fact['pr-number'] }}").unwrap();
    assert_eq!(names(&info.fact), ["pr-number"]);
}

#[test]
fn a_papote_name_looked_up_by_a_key_is_listed() {
    let info = check(r#"{{ papote["x-y"] }}"#).unwrap();
    assert_eq!(names(&info.papote), ["x-y"]);
}

#[test]
fn an_input_looked_up_by_a_key_is_listed() {
    let info = check(r#"{{ input["my-in"] }}"#).unwrap();
    assert_eq!(names(&info.input), ["my-in"]);
}

#[test]
fn a_converted_legacy_template_lists_its_dashed_and_reserved_facts() {
    let jinja = legacy_to_jinja("{pr-number} {if}");
    let info = check(&jinja).unwrap();
    assert_eq!(names(&info.fact), ["if", "pr-number"], "{jinja}");
}

#[test]
fn a_converted_legacy_fact_starting_with_a_digit_is_listed() {
    let jinja = legacy_to_jinja("{2fa}");
    assert_eq!(jinja, r#"{{ fact["2fa"] }}"#);
    let info = check(&jinja).unwrap();
    assert_eq!(names(&info.fact), ["2fa"]);
}

#[test]
fn a_computed_key_adds_no_fact_name() {
    let info = check("{{ fact[input.k] }}").unwrap();
    assert!(info.fact.is_empty(), "{:?}", info.fact);
    assert_eq!(names(&info.input), ["k"]);
}

#[test]
fn a_lookup_under_another_namespaces_value_adds_no_fact_name() {
    let info = check(r#"{{ input.fact["x"] }}"#).unwrap();
    assert!(info.fact.is_empty(), "{:?}", info.fact);
    let info = check(r#"{{ papote.fact["x"] }}"#).unwrap();
    assert!(info.fact.is_empty(), "{:?}", info.fact);
}

#[test]
fn a_lookup_written_in_a_comment_or_in_plain_text_adds_no_fact_name() {
    let info = check(r#"{# fact["nope"] #}"#).unwrap();
    assert!(info.fact.is_empty(), "{:?}", info.fact);
    let info = check(r#"fact["nope"] in text"#).unwrap();
    assert!(info.fact.is_empty(), "{:?}", info.fact);
}

#[test]
fn env_looked_up_by_a_key_is_still_refused_as_a_computed_name() {
    let err = check(r#"{{ env["X"] }}"#).unwrap_err();
    assert!(err.message.contains("computed name"), "{err}");
}
