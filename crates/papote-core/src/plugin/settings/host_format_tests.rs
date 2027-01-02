//! `"format": "host"`: the entries the origin rules read as hosts are saved, any other is refused
//! with the field and the entry named; an entry the file already holds never breaks a save nor
//! the setting's reading.

use super::edit::set_value;
use super::resolve::resolve;
use super::schema::parse_all;
use super::{SettingIssueKind, SettingSchema, SettingsError};
use crate::plugin::permissions::Permissions;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn hosts_schema(extra: Value) -> Result<BTreeMap<String, SettingSchema>, String> {
    let mut entry = json!({ "type": "array", "items": { "type": "string" }, "format": "host",
        "title": "Other hosts agents may open", "default": [] });
    if let (Some(e), Some(extra)) = (entry.as_object_mut(), extra.as_object()) {
        e.extend(extra.clone());
    }
    let raw: BTreeMap<String, Value> = BTreeMap::from([("allowedHosts".to_owned(), entry)]);
    parse_all(&raw, &Permissions::default())
}

fn save(text: Option<&str>, value: Value) -> Result<Option<String>, SettingsError> {
    let s = hosts_schema(json!({})).unwrap();
    set_value(&s, text, "allowedHosts", Some(value), &BTreeMap::new())
}

#[test]
fn a_host_a_port_an_address_and_file_are_saved() {
    let valid = json!([
        "docs.rs",
        "staging.example.com:8443",
        "127.0.0.2",
        "10.0.0.5:3000",
        "[::1]",
        "[::1]:9000",
        "fe80::1",
        "file:",
        "file://"
    ]);
    let out = save(None, valid.clone()).unwrap().unwrap();
    let file: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(file["allowedHosts"], valid);
}

#[test]
fn an_entry_with_a_scheme_a_path_or_a_bad_port_is_refused_naming_it() {
    for bad in [
        "https://x.com/a",
        "x.com/a",
        "*.x.com",
        "user@y.dev",
        "q.dev?x",
        "c.dev:99999",
        "c.dev:port",
        "two words",
        "",
    ] {
        let refused = save(None, json!(["docs.rs", bad]));
        let Err(SettingsError::Invalid(why)) = refused else {
            panic!("{bad:?} saved: {refused:?}")
        };
        assert!(
            why.starts_with("Other hosts agents may open: ")
                && why.contains(&format!("{bad:?} is not a host"))
                && why.contains("without a scheme or a path"),
            "{why}"
        );
    }
}

#[test]
fn an_invalid_entry_the_file_holds_breaks_neither_the_reading_nor_a_save() {
    let s = hosts_schema(json!({})).unwrap();
    let text = r#"{ "allowedHosts": ["https://x.com/a", "docs.rs"] }"#;
    // Read as it is: the rules leave the entry out, the others apply.
    let read = resolve("browser", &s, Some(text), &BTreeMap::new());
    assert_eq!(
        read.values["allowedHosts"],
        json!(["https://x.com/a", "docs.rs"])
    );
    assert!(
        read.issues
            .iter()
            .all(|i| i.kind != SettingIssueKind::Invalid),
        "{:?}",
        read.issues
    );
    // A host added beside it (the page, Always allow) is saved, the old entry kept.
    let added = json!(["https://x.com/a", "docs.rs", "a.dev"]);
    let out = save(Some(text), added.clone()).unwrap().unwrap();
    let file: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(file["allowedHosts"], added);
    // Removing it is a save too; bringing another bad entry is not.
    assert!(save(Some(text), json!(["docs.rs"])).is_ok());
    assert!(save(Some(text), json!(["https://x.com/a", "x.com/b"])).is_err());
}

#[test]
fn the_format_is_for_a_list_of_strings_and_its_default_is_checked() {
    let on_text = json!({ "allowedHosts": { "type": "string", "format": "host" } });
    let raw: BTreeMap<String, Value> = serde_json::from_value(on_text).unwrap();
    let why = parse_all(&raw, &Permissions::default()).unwrap_err();
    assert!(why.contains("is for a list of strings"), "{why}");
    let bad_default = hosts_schema(json!({ "default": ["https://x.com"] })).unwrap_err();
    assert!(bad_default.contains("its default"), "{bad_default}");
    assert!(hosts_schema(json!({ "default": ["docs.rs"] })).is_ok());
}
