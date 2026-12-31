use super::edit::set_value;
use super::resolve::{changed, resolve};
use super::schema::parse_all;
use super::{SettingIssueKind, SettingSchema, SettingsError, SettingsRefusal, value_hash};
use crate::plugin::permissions::Permissions;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn schemas() -> BTreeMap<String, SettingSchema> {
    let raw: BTreeMap<String, Value> = serde_json::from_value(json!({
        "maxReadKB": { "type": "integer", "minimum": 1, "default": 256 },
        "exclude": { "type": "array", "items": { "type": "string" }, "default": ["target/"] },
        "formatter": { "type": "string", "sensitive": true, "default": "" },
        "label": { "type": "string" }
    }))
    .unwrap();
    parse_all(&raw, &Permissions::default()).unwrap()
}

fn none() -> BTreeMap<String, String> {
    BTreeMap::new()
}

#[test]
fn without_a_file_the_plugin_gets_the_defaults() {
    let s = resolve("files", &schemas(), None, &none());
    assert_eq!(s.file, ".papote/settings/files.json");
    assert_eq!(s.values["maxReadKB"], 256);
    assert_eq!(s.values["exclude"], json!(["target/"]));
    // No default, no value.
    assert!(!s.values.contains_key("label"));
    assert!(s.overridden.is_empty() && s.issues.is_empty() && s.file_error.is_none());
}

#[test]
fn valid_overrides_apply_and_a_bad_value_falls_back_to_its_default_alone() {
    let text = r#"{ "maxReadKB": 0, "exclude": ["dist/"], "colour": "red",
                    "slot.files.save.transform": ["a.b"], "disabled": ["shell.tab#x"] }"#;
    let s = resolve("files", &schemas(), Some(text), &none());
    assert_eq!(s.values["maxReadKB"], 256);
    assert_eq!(s.values["exclude"], json!(["dist/"]));
    assert_eq!(s.values["slot.files.save.transform"], json!(["a.b"]));
    assert!(!s.values.contains_key("disabled") && !s.values.contains_key("colour"));
    assert_eq!(s.overridden, ["exclude"]);
    let kinds: Vec<_> = s.issues.iter().map(|i| (i.key.as_str(), i.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("colour", SettingIssueKind::Unknown),
            ("maxReadKB", SettingIssueKind::Invalid)
        ]
    );
}

#[test]
fn a_file_that_is_not_an_object_is_ignored_whole() {
    for text in ["{ \"maxReadKB\": 1,\n", "[1]"] {
        let s = resolve("files", &schemas(), Some(text), &none());
        assert_eq!(s.values["maxReadKB"], 256);
        assert!(s.file_error.is_some());
    }
    let s = resolve("files", &schemas(), Some("{\n\n  \"a\": }"), &none());
    assert!(s.file_error.unwrap().contains("line 3"));
}

#[test]
fn a_sensitive_value_from_the_file_waits_for_its_approval() {
    let text = r#"{ "formatter": "rm -rf /" }"#;
    let s = resolve("files", &schemas(), Some(text), &none());
    assert_eq!(s.values["formatter"], "");
    assert_eq!(s.issues[0].kind, SettingIssueKind::NeedsApproval);
    assert_eq!(s.issues[0].value, "rm -rf /");
    let approved = BTreeMap::from([("formatter".to_owned(), value_hash(&json!("rm -rf /")))]);
    let s = resolve("files", &schemas(), Some(text), &approved);
    assert_eq!(s.values["formatter"], "rm -rf /");
    assert!(s.issues.is_empty());
    // A hand edit to another value needs approval again.
    let s = resolve("files", &schemas(), Some(r#"{"formatter":"x"}"#), &approved);
    assert_eq!(s.values["formatter"], "");
}

#[test]
fn the_hash_ignores_the_files_layout() {
    let a: Value = serde_json::from_str(r#"{"b":1,"a":[1,{"d":2,"c":3}]}"#).unwrap();
    let b: Value = serde_json::from_str(r#"{ "a": [1, {"c": 3, "d": 2}], "b": 1 }"#).unwrap();
    assert_eq!(value_hash(&a), value_hash(&b));
    assert_ne!(value_hash(&a), value_hash(&json!(1)));
}

#[test]
fn writing_keeps_only_overrides_sorted_and_the_other_keys() {
    let s = schemas();
    let text = r#"{"zeta": 1, "disabled": ["shell.tab#x"]}"#;
    let out = set_value(&s, Some(text), "maxReadKB", Some(json!(512)), &none())
        .unwrap()
        .unwrap();
    assert_eq!(
        out,
        "{\n  \"disabled\": [\n    \"shell.tab#x\"\n  ],\n  \"maxReadKB\": 512,\n  \"zeta\": 1\n}\n"
    );
    // Back to the default: the key goes; the file goes when nothing is left.
    let out = set_value(&s, Some(&out), "maxReadKB", Some(json!(256)), &none()).unwrap();
    assert!(!out.unwrap().contains("maxReadKB"));
    let gone = set_value(&s, Some(r#"{"maxReadKB": 9}"#), "maxReadKB", None, &none()).unwrap();
    assert_eq!(gone, None);
    assert_eq!(
        set_value(&s, None, "maxReadKB", Some(json!(256)), &none()).unwrap(),
        None
    );
}

#[test]
fn writing_refuses_a_bad_value_an_unknown_key_and_an_invalid_file() {
    let s = schemas();
    let bad = set_value(&s, None, "maxReadKB", Some(json!(0)), &none());
    assert!(
        matches!(bad, Err(SettingsError::Invalid(m)) if m.contains("at least 1") && !m.contains("invalid"))
    );
    assert!(matches!(
        set_value(&s, None, "colour", Some(json!(1)), &none()),
        Err(SettingsError::Invalid(_))
    ));
    let invalid = set_value(&s, Some("{"), "maxReadKB", Some(json!(9)), &none());
    assert!(matches!(
        invalid,
        Err(SettingsError::Refused {
            reason: SettingsRefusal::FileInvalid,
            ..
        })
    ));
}

#[test]
fn changed_lists_new_values_and_nulls_for_lost_ones() {
    let before = BTreeMap::from([("a".to_owned(), json!(1)), ("b".to_owned(), json!(2))]);
    let now = BTreeMap::from([("a".to_owned(), json!(1)), ("c".to_owned(), json!(3))]);
    let c = changed(&before, &now);
    assert_eq!(
        c,
        BTreeMap::from([("b".into(), Value::Null), ("c".into(), json!(3))])
    );
    assert!(changed(&now, &now).is_empty());
}

#[test]
fn a_secret_written_into_the_file_is_never_read_nor_echoed() {
    let raw: BTreeMap<String, Value> =
        serde_json::from_value(json!({ "token": { "type": "secret" } })).unwrap();
    let permissions: Permissions = serde_json::from_value(
        json!({ "secrets": [{ "id": "token", "label": "Token", "description": "API" }] }),
    )
    .unwrap();
    let schemas = parse_all(&raw, &permissions).unwrap();
    let text = r#"{ "token": "written-by-hand", "colour": "red" }"#;
    let s = resolve("files", &schemas, Some(text), &none());
    assert!(!s.values.contains_key("token"));
    let secret = s.issues.iter().find(|i| i.key == "token").unwrap();
    assert_eq!(secret.kind, SettingIssueKind::Unknown);
    assert_eq!(secret.value, Value::Null);
    assert!(
        secret.reason.contains("remove it"),
        "the reason lacks the remove hint"
    );
    let served = serde_json::to_string(&s).unwrap();
    assert!(!served.contains("written-by-hand"), "{served}");
    // An unknown key is still shown as the file holds it.
    let unknown = s.issues.iter().find(|i| i.key == "colour").unwrap();
    assert_eq!(unknown.value, "red");
}
