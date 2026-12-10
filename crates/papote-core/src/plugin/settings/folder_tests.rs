//! Absolute folder settings: the manifest keywords, the lexical check of a value, the folders
//! too wide to give, the grant item and what a grant says of it, and how resolving keeps the
//! file out of it.

use super::SettingIssueKind;
use super::folder::{GrantState, PathAccess, check_absolute, grant_item, grant_state, judge};
use super::resolve::resolve_with;
use super::schema::{SettingSchema, parse_all};
use crate::permission_items::Item;
use crate::plugin::added::PluginGrant;
use crate::plugin::permissions::{HostOs, Permissions};
use crate::plugin::unusable::{HostHome, HostPlace};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn parse(v: Value) -> Result<BTreeMap<String, SettingSchema>, String> {
    let raw = serde_json::from_value(json!({ "dir": v })).unwrap();
    parse_all(&raw, &Permissions::default())
}

fn folder(access: &str) -> Value {
    json!({ "type": "string", "format": "path", "pathMode": "folder",
            "pathScope": "absolute", "pathAccess": access, "title": "Repositories" })
}

/// An absolute path of this OS under a made-up root.
fn abs(rest: &str) -> String {
    match HostOs::current() {
        HostOs::Windows => format!(r"C:\data\{}", rest.replace('/', r"\")),
        HostOs::Unix => format!("/data/{rest}"),
    }
}

#[test]
fn the_keywords_are_read_strictly() {
    assert!(parse(folder("read")).is_ok());
    assert!(parse(folder("write")).is_ok());
    let with = |extra: Value| {
        let mut v = folder("write");
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        parse(v).unwrap_err()
    };
    assert!(with(json!({ "pathMode": "any" })).contains("pathMode"));
    assert!(with(json!({ "pathAccess": null })).contains("pathAccess"));
    assert!(with(json!({ "default": "/x" })).contains("no `default`"));
    assert!(with(json!({ "sensitive": true })).contains("no `default`"));
    assert!(with(json!({ "pattern": "x" })).contains("no `default`"));
    let list = json!({ "type": "array", "items": { "type": "string" }, "format": "path",
                       "pathMode": "folder", "pathScope": "absolute", "pathAccess": "read" });
    assert!(parse(list).unwrap_err().contains("one folder, one grant"));
    let item = json!({ "type": "array", "items": { "type": "string", "format": "path",
                       "pathMode": "folder", "pathScope": "absolute", "pathAccess": "read" } });
    assert!(parse(item).unwrap_err().contains("one folder, one grant"));
    let access_alone = json!({ "type": "string", "format": "path", "pathAccess": "read" });
    assert!(
        parse(access_alone)
            .unwrap_err()
            .contains("needs `\"pathScope\"")
    );
    let no_format = json!({ "type": "string", "pathScope": "absolute" });
    assert!(
        parse(no_format)
            .unwrap_err()
            .contains("need `\"format\": \"path\"`")
    );
    let unknown = json!({ "type": "string", "format": "path", "pathScope": "anywhere" });
    assert!(parse(unknown).is_err());
}

#[test]
fn a_value_must_be_absolute_on_its_own_os() {
    let win = HostOs::Windows;
    let unix = HostOs::Unix;
    assert!(check_absolute(r"C:\Users\ben\repos", win).is_ok());
    assert!(check_absolute("d:/src", win).is_ok());
    assert!(check_absolute("/home/ben/repos", unix).is_ok());
    for (bad, os) in [
        ("/home/ben", win),
        ("C:", win),
        (r"C:repos", win),
        (r"C:\a\..\b", win),
        (r"C:\a*", win),
        (r"\\host\share\x", win),
        ("repos", unix),
        ("C:/x", unix),
        ("/a/../b", unix),
        ("//host/share", unix),
        ("/a\u{7}b", unix),
    ] {
        assert!(check_absolute(bad, os).is_err(), "{bad:?} on {os:?}");
    }
    assert!(check_absolute(&format!("/{}", "a".repeat(4096)), unix).is_err());
}

#[test]
fn roots_home_and_app_data_are_too_wide() {
    let (home, data, place) = match HostOs::current() {
        HostOs::Windows => (
            r"C:\Users\ben",
            r"C:\Users\ben\AppData\Roaming\papote",
            r"C:\",
        ),
        HostOs::Unix => ("/home/ben", "/home/ben/.local/share/papote", "/"),
    };
    let here = HostPlace {
        os: HostOs::current(),
        app_data: Some(PathBuf::from(data)),
        home: HostHome::At(PathBuf::from(home)),
        workspace_has_folder: Some(true),
    };
    let refused = |p: &str| judge(Path::new(p), &here).unwrap_err();
    assert!(refused(place).contains("root"));
    assert!(refused(home).contains("home folder"));
    let around_home = Path::new(home)
        .parent()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert!(refused(&around_home).contains("home folder"));
    assert!(refused(data).contains("Papote's own data"));
    let inside_data = Path::new(data).join("plugins");
    assert!(refused(inside_data.to_str().unwrap()).contains("Papote's own data"));
    let repos = Path::new(home).join("repos");
    assert!(judge(&repos, &here).is_ok());
}

fn grant_with(granted: &[&str], blocked: &[&str]) -> PluginGrant {
    let mut g: PluginGrant = serde_json::from_value(json!({
        "plugin": "repos", "version": "1.0.0", "permissions": {}, "programPaths": {},
        "backend": "wasm", "componentSha256": "00", "addedAt": 0
    }))
    .unwrap();
    for i in granted {
        g.grant_item(Item::parse(i).unwrap());
    }
    for i in blocked {
        g.block_item(Item::parse(i).unwrap());
    }
    g
}

#[test]
fn the_item_names_the_folder_as_a_file_root() {
    let item = grant_item(PathAccess::Write, &abs("Repos"), HostOs::current()).unwrap();
    let expected = match HostOs::current() {
        HostOs::Windows => "files.write:c:/data/repos",
        HostOs::Unix => "files.write:/data/Repos",
    };
    assert_eq!(item.to_string(), expected);
    let read = grant_item(PathAccess::Read, &abs("x"), HostOs::current()).unwrap();
    assert!(read.to_string().starts_with("files.read:"));
}

#[test]
fn a_grant_reaches_a_folder_through_a_value_never_a_glob() {
    let os = HostOs::current();
    let write = grant_item(PathAccess::Write, &abs("repos"), os).unwrap();
    let read = grant_item(PathAccess::Read, &abs("repos"), os).unwrap();
    let root = |kind: &str, rest: &str| {
        grant_item(
            if kind == "read" {
                PathAccess::Read
            } else {
                PathAccess::Write
            },
            &abs(rest),
            os,
        )
        .unwrap()
        .to_string()
    };
    let none = grant_with(&[], &[]);
    assert_eq!(grant_state(&none, &write), GrantState::NotListed);
    // The same folder, or a folder around it, as a value.
    let exact = grant_with(&[&root("write", "repos")], &[]);
    assert_eq!(grant_state(&exact, &write), GrantState::Granted);
    let parent = grant_with(&[&root("write", "")], &[]);
    assert_eq!(grant_state(&parent, &write), GrantState::Granted);
    // A glob is in the list but opens nothing at start.
    let glob = grant_with(&[&format!("{}/**", root("write", ""))], &[]);
    assert_eq!(grant_state(&glob, &write), GrantState::NotListed);
    // Write covers read; read does not cover write.
    assert_eq!(grant_state(&exact, &read), GrantState::Granted);
    let read_only = grant_with(&[&root("read", "repos")], &[]);
    assert_eq!(grant_state(&read_only, &write), GrantState::NotListed);
    // What the person said Never to.
    let blocked = grant_with(&[], &[&root("write", "")]);
    assert_eq!(grant_state(&blocked, &write), GrantState::Blocked);
}

#[test]
fn the_file_never_sets_an_absolute_folder_and_the_local_store_does() {
    let schemas = parse(folder("write")).unwrap();
    let value = abs("repos");
    let file = json!({ "dir": value }).to_string();
    let none: BTreeMap<String, String> = BTreeMap::new();
    let no_local: BTreeMap<String, Value> = BTreeMap::new();
    let from_file = resolve_with("repos", &schemas, Some(&file), &none, &no_local);
    assert!(!from_file.values.contains_key("dir"));
    assert_eq!(from_file.issues[0].kind, SettingIssueKind::Unknown);
    assert!(
        from_file.issues[0]
            .reason
            .contains("never read from the settings file")
    );
    let local = BTreeMap::from([("dir".to_owned(), json!(value))]);
    let from_local = resolve_with("repos", &schemas, None, &none, &local);
    assert_eq!(from_local.values["dir"], json!(value));
    assert_eq!(from_local.overridden, ["dir"]);
    // A local value that no longer fits (the plugin changed) is ignored.
    let stale = BTreeMap::from([("dir".to_owned(), json!("relative"))]);
    assert!(
        !resolve_with("repos", &schemas, None, &none, &stale)
            .values
            .contains_key("dir")
    );
}
