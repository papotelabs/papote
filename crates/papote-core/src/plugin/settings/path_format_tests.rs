// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::schema::parse_all;
use super::{PathMode, SettingSchema};
use crate::plugin::permissions::Permissions;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn parse(v: Value) -> Result<BTreeMap<String, SettingSchema>, String> {
    let raw: BTreeMap<String, Value> = serde_json::from_value(v).map_err(|e| e.to_string())?;
    parse_all(&raw, &Permissions::default())
}

fn one(v: Value) -> SettingSchema {
    parse(json!({ "p": v })).unwrap().remove("p").unwrap()
}

#[test]
fn a_path_setting_is_a_string_or_a_list_of_strings() {
    let s = one(
        json!({ "type": "string", "format": "path", "pathMode": "folder",
                        "title": "Cache folder", "default": ".cache/" }),
    );
    assert_eq!(s.path_mode, Some(PathMode::Folder));
    let out = serde_json::to_value(&s).unwrap();
    assert_eq!(out["pathMode"], "folder");
    one(
        json!({ "type": "array", "items": { "type": "string" }, "format": "path",
                "default": ["src/", "Cargo.toml"] }),
    );
    for bad in [
        json!({ "type": "integer", "format": "path" }),
        json!({ "type": "boolean", "format": "path" }),
        json!({ "type": "array", "items": { "type": "integer" }, "format": "path" }),
    ] {
        let e = parse(json!({ "p": bad })).unwrap_err();
        assert!(e.contains("format"), "{e}");
    }
}

#[test]
fn path_keywords_need_the_path_format_and_extensions_need_files() {
    for bad in [
        json!({ "type": "string", "pathMode": "file" }),
        json!({ "type": "string", "format": "glob", "pathExtensions": ["json"] }),
        json!({ "type": "string", "format": "path", "pathExtensions": ["json"] }),
        json!({ "type": "string", "format": "path", "pathMode": "any",
                "pathExtensions": ["json"] }),
        json!({ "type": "string", "format": "path", "pathMode": "file", "pathExtensions": [] }),
        json!({ "type": "string", "format": "path", "pathMode": "file",
                "pathExtensions": [".json"] }),
        json!({ "type": "string", "format": "path", "pathMode": "file",
                "pathExtensions": ["JSON"] }),
        json!({ "type": "string", "format": "path", "pathMode": "dir" }),
    ] {
        assert!(parse(json!({ "p": bad.clone() })).is_err(), "{bad}");
    }
    one(
        json!({ "type": "string", "format": "path", "pathMode": "file",
                "pathExtensions": ["json", "toml"] }),
    );
}

#[test]
fn a_path_value_stays_inside_the_workspace_folder() {
    let s = one(json!({ "type": "string", "format": "path" }));
    for good in ["src", "src/", "src/main.rs", ".cache/", "a b/c.d"] {
        assert_eq!(s.check(&json!(good)), Ok(()), "{good}");
    }
    for bad in [
        "",
        "/etc/passwd",
        "C:/Windows",
        r"C:\Windows",
        r"\\server\share",
        "../outside",
        "a/../../b",
        "a/./b",
        "./a",
        r"a\b",
        "a//b",
        "a\u{0}b",
        "a\nb",
    ] {
        assert!(s.check(&json!(bad)).is_err(), "{bad:?} passed");
    }
    assert!(s.check(&json!("x".repeat(5000))).is_err());
}

#[test]
fn a_list_of_paths_names_the_bad_item() {
    let s = one(json!({ "type": "array", "items": { "type": "string" }, "format": "path" }));
    assert_eq!(s.check(&json!(["a", "b/"])), Ok(()));
    let e = s.check(&json!(["a", "/abs"])).unwrap_err();
    assert!(e.starts_with("item 1"), "{e}");
}

#[test]
fn extensions_are_checked_without_regard_to_case() {
    let s = one(
        json!({ "type": "string", "format": "path", "pathMode": "file",
                        "pathExtensions": ["json"] }),
    );
    assert_eq!(s.check(&json!("conf/a.json")), Ok(()));
    assert_eq!(s.check(&json!("conf/A.JSON")), Ok(()));
    for bad in ["conf/a.toml", "conf/json", "conf/.json", "conf/", "a.json/"] {
        assert!(s.check(&json!(bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_bad_path_default_refuses_the_manifest() {
    let e = parse(json!({ "p": { "type": "string", "format": "path", "default": "/abs" } }))
        .unwrap_err();
    assert!(e.contains("its default"), "{e}");
}

#[test]
fn a_glob_is_not_checked_as_a_path() {
    let s = one(json!({ "type": "array", "items": { "type": "string" }, "format": "glob" }));
    assert_eq!(s.check(&json!(["../x", "/abs"])), Ok(()));
}

#[test]
fn hostile_extension_lists_and_names_are_refused() {
    for exts in [
        json!([".json"]),
        json!(["JSON"]),
        json!([""]),
        json!(["j".repeat(super::path_format::MAX_EXTENSION + 1)]),
        json!(
            (0..=super::path_format::MAX_EXTENSIONS)
                .map(|i| format!("e{i}"))
                .collect::<Vec<_>>()
        ),
        json!([]),
    ] {
        let schema = json!({ "type": "string", "format": "path", "pathMode": "file",
                             "pathExtensions": exts.clone() });
        assert!(parse(json!({ "p": schema })).is_err(), "{exts}");
    }
    let folder = json!({ "type": "string", "format": "path", "pathMode": "folder",
                         "pathExtensions": ["json"] });
    assert!(parse(json!({ "p": folder })).is_err());
    let s = one(
        json!({ "type": "string", "format": "path", "pathMode": "file",
                        "pathExtensions": ["json"] }),
    );
    // A dotted folder, a hidden file named only by its extension, and a folder are no match.
    for bad in ["conf.json/x", ".json", "conf/.json", "conf.json/"] {
        assert!(s.check(&json!(bad)).is_err(), "{bad:?} passed");
    }
    assert_eq!(s.check(&json!("conf/app.JSON")), Ok(()));
}
