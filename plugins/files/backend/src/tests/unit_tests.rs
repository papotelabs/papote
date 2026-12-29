use crate::doc::{line_span, parse_range};
use crate::ignore::{Rule, glob_match};
use crate::plugin::Files;
use crate::workspace::{Workspace, human_size, is_binary};
use papote_plugin_sdk::Server;
use serde_json::Value;

#[test]
fn globs() {
    assert!(glob_match("*.rs", "a.rs"));
    assert!(!glob_match("*.rs", "src/a.rs"));
    assert!(glob_match("src/**/*.rs", "src/a.rs"));
    assert!(glob_match("src/**/*.rs", "src/x/y/a.rs"));
    assert!(glob_match("**/c.rs", "c.rs"));
    assert!(glob_match("a?.[ch]", "ab.h"));
    assert!(!glob_match("a?.[!ch]", "ab.h"));
    assert!(glob_match(".env*", ".env.local"));
}

#[test]
fn ignore_rules() {
    let dir = Rule::parse("target/").unwrap();
    assert!(dir.hits("crates/target", true) && !dir.hits("target", false));
    let anchored = Rule::parse("/build/out").unwrap();
    assert!(anchored.hits("build/out", false) && !anchored.hits("x/build/out", false));
    assert!(Rule::parse("# c").is_none() && Rule::parse("!keep").is_none() && Rule::parse(" ").is_none());
}

#[test]
fn binary_detection_looks_at_the_first_8_kb_only() {
    assert!(is_binary(b"ab\0"));
    assert!(!is_binary(b"caf\xe9"));
    let mut late = vec![b' '; 8192];
    late.push(0);
    assert!(!is_binary(&late));
}

#[test]
fn small_helpers() {
    assert_eq!(parse_range("16-17"), Ok((16, 17)));
    assert_eq!(parse_range("5"), Ok((5, 5)));
    assert!(parse_range("0-1").is_err() && parse_range("a").is_err());
    assert_eq!((line_span(""), line_span("a"), line_span("a\n"), line_span("a\nb")), (0, 1, 1, 2));
    assert_eq!(human_size(48_200_000), "46.0 MB");
}

#[test]
fn protocol() {
    let mut p = Server::new(Files::new(Workspace::new(std::env::temp_dir()), &super::temp_dir("unit-data")));
    let call = |p: &mut Server<Files>, m: &str| -> Value { serde_json::from_str(&p.handle(m).unwrap()).unwrap() };
    let init = call(
        &mut p,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "files");
    let list = call(&mut p, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["read", "search", "edit", "write", "delete"]);
    for t in list["result"]["tools"].as_array().unwrap() {
        assert_eq!(t["inputSchema"]["additionalProperties"], false);
    }
    // The manifest lists the same tools.
    let manifest: Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    // Sorted here: the object's own order follows serde_json's `preserve_order`, which another
    // crate of the workspace may turn on.
    let mut declared: Vec<&str> = manifest["tools"].as_object().unwrap().keys().map(String::as_str).collect();
    declared.sort_unstable();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(declared, sorted);
    assert_eq!(manifest["tools"]["write"]["size"], "large");
    assert_eq!(manifest["tools"]["delete"]["size"], "large");
    // ... and the menu items `menu.run` takes (a prepared conversation is the shell's, never the backend's).
    let mut items: Vec<&str> = manifest["contribute"]["shell.menu"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["handler"] == "menu.run")
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    items.sort_unstable();
    let mut known = crate::actions::MENU_ITEMS.to_vec();
    known.sort_unstable();
    assert_eq!(items, known);
    let unknown = call(&mut p, r#"{"jsonrpc":"2.0","id":3,"method":"nope"}"#);
    assert_eq!(unknown["error"]["code"], -32601);
    assert_eq!(unknown["id"], 3);
    assert!(p.handle(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    let bad = call(
        &mut p,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"delete","arguments":{}}}"#,
    );
    assert_eq!(bad["result"]["isError"], true);
}
