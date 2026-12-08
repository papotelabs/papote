use super::schema::parse_all;
use super::{SettingType, is_setting_key};
use crate::plugin::permissions::Permissions;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn parse(v: Value) -> Result<BTreeMap<String, super::SettingSchema>, String> {
    let raw: BTreeMap<String, Value> = serde_json::from_value(v).map_err(|e| e.to_string())?;
    parse_all(&raw, &Permissions::default())
}

#[test]
fn files_settings_parse_with_their_defaults() {
    let s = parse(json!({
        "exclude": { "type": "array", "items": { "type": "string" }, "format": "glob",
                     "title": "Excluded files", "default": ["target/", "*.lock"] },
        "maxOpenMB": { "type": "integer", "title": "Largest", "unit": "MB", "minimum": 1,
                       "default": 10 },
        "onDiskChange": { "type": "string", "oneOf": [
            { "const": "merge", "title": "Merge" }, { "const": "ask", "title": "Ask" }],
            "default": "merge" },
        "formatter": { "type": "string", "sensitive": true, "default": "", "advanced": true }
    }))
    .unwrap();
    assert_eq!(s["maxOpenMB"].kind, SettingType::Integer);
    assert!(s["formatter"].sensitive && s["formatter"].advanced);
    // Served back without the false flags.
    let out = serde_json::to_value(&s["maxOpenMB"]).unwrap();
    assert_eq!(out.get("sensitive"), None);
    assert_eq!(out["type"], "integer");
}

#[test]
fn a_bad_schema_or_default_refuses_the_manifest_naming_the_entry() {
    let bad = [
        json!({ "n": { "type": "integer", "minimum": 1, "default": 0 } }),
        json!({ "n": { "type": "integer", "default": 1.5 } }),
        json!({ "n": { "type": "colour" } }),
        json!({ "n": { "type": "string", "colour": "red" } }),
        json!({ "n": { "type": "string", "minimum": 1 } }),
        json!({ "n": { "type": "string", "pattern": "(" } }),
        json!({ "n": { "type": "string", "pattern": "^a", "default": "b" } }),
        json!({ "n": { "type": "array" } }),
        json!({ "n": { "type": "array", "items": { "type": "array" } } }),
        json!({ "n": { "type": "array", "items": { "type": "string" }, "default": [1] } }),
        json!({ "n": { "type": "string", "enum": ["a"], "default": "b" } }),
        json!({ "n": { "type": "string", "enum": [] } }),
        json!({ "n": { "type": "secret" } }),
        json!({ "disabled": { "type": "boolean" } }),
        json!({ "slot.x": { "type": "boolean" } }),
        json!({ "n": "a string" }),
    ];
    for v in bad {
        let e = parse(v.clone()).expect_err(&v.to_string());
        assert!(e.starts_with("settings."), "{e}");
    }
}

#[test]
fn a_secret_setting_is_the_id_of_a_declared_secret() {
    let raw: BTreeMap<String, Value> =
        serde_json::from_value(json!({ "token": { "type": "secret", "title": "Token" } })).unwrap();
    let permissions: Permissions = serde_json::from_value(
        json!({ "secrets": [{ "id": "token", "label": "Token", "description": "API" }] }),
    )
    .unwrap();
    assert_eq!(
        parse_all(&raw, &permissions).unwrap()["token"].kind,
        SettingType::Secret
    );
}

#[test]
fn values_are_checked_against_type_range_pattern_and_choices() {
    let s = parse(json!({
        "n": { "type": "integer", "minimum": 1, "maximum": 5 },
        "s": { "type": "string", "pattern": "^[a-z]+$" },
        "l": { "type": "array", "items": { "type": "string", "enum": ["a", "b"] } }
    }))
    .unwrap();
    assert!(s["n"].check(&json!(3)).is_ok());
    assert!(s["n"].check(&json!(6)).unwrap_err().contains("maximum"));
    assert!(
        s["n"]
            .check(&json!("3"))
            .unwrap_err()
            .contains("whole number")
    );
    assert!(s["s"].check(&json!("abc")).is_ok());
    assert!(s["s"].check(&json!("ABC")).unwrap_err().contains("pattern"));
    assert!(s["l"].check(&json!(["a", "b"])).is_ok());
    assert!(
        s["l"]
            .check(&json!(["c"]))
            .unwrap_err()
            .starts_with("item 0")
    );
}

#[test]
fn setting_keys_exclude_the_reserved_ones() {
    assert!(is_setting_key("maxOpenMB"));
    assert!(is_setting_key("a_1"));
    for k in ["", "1a", "disabled", "slot.x", "a-b", &"a".repeat(65)] {
        assert!(!is_setting_key(k), "{k}");
    }
}

#[test]
fn hostile_schemas_are_refused_with_the_keyword_at_fault() {
    let cases = [
        (
            json!({ "type": "integer", "minimum": 5, "maximum": 1 }),
            "above",
        ),
        (json!({ "type": "boolean", "maximum": 1 }), "for numbers"),
        (json!({ "type": "integer", "pattern": "^1" }), "for strings"),
        (
            json!({ "type": "string", "items": { "type": "string" } }),
            "for arrays",
        ),
        (
            json!({ "type": "array", "items": { "type": "secret" } }),
            "`items` must be",
        ),
        (
            json!({ "type": "array", "items": { "type": "string", "default": "x" } }),
            "`items` takes no",
        ),
        (
            json!({ "type": "array", "items": { "type": "string", "sensitive": true } }),
            "`items` takes no",
        ),
        (
            json!({ "type": "secret", "sensitive": true }),
            "a secret has no",
        ),
        (
            json!({ "type": "string", "enum": ["a"], "oneOf": [{ "const": "a", "title": "A" }] }),
            "together",
        ),
        (json!({ "type": "string", "oneOf": [] }), "empty"),
        // One byte over the cap (`MAX_PATTERN`, 512).
        (
            json!({ "type": "string", "pattern": "a".repeat(513) }),
            "over",
        ),
        // A pattern that would compile to a huge program is refused, not built.
        (
            json!({ "type": "string", "pattern": "((a{1000}){1000}){1000}" }),
            "not a regular expression",
        ),
    ];
    for (schema, says) in cases {
        let e = parse(json!({ "n": schema.clone() })).expect_err(&schema.to_string());
        assert!(
            e.starts_with("settings.n") && e.contains(says),
            "{schema}: {e}"
        );
    }
}

#[test]
fn every_choice_must_satisfy_the_rest_of_its_schema() {
    let cases = [
        json!({ "type": "integer", "minimum": 1, "enum": [1, 0] }),
        json!({ "type": "integer", "enum": [1, "x"] }),
        json!({ "type": "string", "oneOf": [{ "const": 1, "title": "One" }] }),
        json!({ "type": "string", "pattern": "^a", "enum": ["ab", "b"] }),
        json!({ "type": "array", "items": { "type": "string", "enum": ["a", 2] } }),
    ];
    for schema in cases {
        let e = parse(json!({ "n": schema.clone() })).expect_err(&schema.to_string());
        assert!(
            e.starts_with("settings.n") && e.contains("the choice"),
            "{schema}: {e}"
        );
    }
    let fine = parse(json!({
        "n": { "type": "integer", "minimum": 1, "enum": [1, 2], "default": 2 },
        "s": { "type": "string", "oneOf": [{ "const": "a", "title": "A" }] }
    }));
    assert!(fine.is_ok(), "{fine:?}");
}

#[test]
fn a_pattern_is_served_as_its_text_and_compared_by_it() {
    let s = parse(json!({ "s": { "type": "string", "pattern": "^[a-z]+$" } })).unwrap();
    let out = serde_json::to_value(&s["s"]).unwrap();
    assert_eq!(out["pattern"], "^[a-z]+$");
    let again: super::SettingSchema = serde_json::from_value(out).unwrap();
    assert_eq!(again, s["s"]);
    // A list checks each item against the one compiled pattern.
    let l =
        parse(json!({ "l": { "type": "array", "items": { "type": "string", "pattern": "^x" } } }))
            .unwrap();
    assert!(l["l"].check(&json!(["x1", "x2", "x3"])).is_ok());
    assert!(
        l["l"]
            .check(&json!(["x1", "y"]))
            .unwrap_err()
            .starts_with("item 1")
    );
}
