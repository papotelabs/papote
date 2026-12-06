use super::*;
use serde_json::json;

fn read(v: Value) -> Result<Script, String> {
    Script::from_value(&v)
}

#[test]
fn reads_the_spec_example() {
    let s = read(json!({ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "VITE_API": "http://localhost:8080" } })).unwrap();
    assert_eq!(s.argv, ["pnpm", "dev"]);
    assert_eq!(s.cwd.as_deref(), Some("web"));
    assert_eq!(s.env["VITE_API"], "http://localhost:8080");
    let t = read(json!({ "name": "test", "command": "cargo test" })).unwrap();
    assert_eq!((t.cwd, t.env.len()), (None, 0));
}

#[test]
fn the_object_form_is_taken_whole() {
    let s = read(json!({ "name": "x", "command": { "program": "node", "args": ["a b", "say \"hi\"", "&&"] } })).unwrap();
    assert_eq!(s.argv, ["node", "a b", "say \"hi\"", "&&"]);
    assert_eq!(s.line(), None, "a quote cannot be shown as a line");
    let t = read(json!({ "name": "y", "command": { "program": "cargo" } })).unwrap();
    assert_eq!(t.argv, ["cargo"]);
    assert_eq!(t.line().as_deref(), Some("cargo"));
}

#[test]
fn writes_back_what_it_read() {
    for v in [
        json!({ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1" } }),
        json!({ "name": "x", "command": { "program": "node", "args": ["a"] } }),
        json!({ "name": "t", "command": "cargo test" }),
    ] {
        assert_eq!(read(v.clone()).unwrap().to_value(), v);
    }
    // An empty folder or environment is not written.
    assert_eq!(read(json!({ "name": "t", "command": "x", "cwd": "", "env": {} })).unwrap().to_value(), json!({ "name": "t", "command": "x" }));
}

#[test]
fn refuses_what_the_schema_does_not_allow() {
    let cases = [
        (json!("dev"), "a script is an object"),
        (json!({ "command": "x" }), "needs a name"),
        (json!({ "name": "x" }), "needs a command"),
        (json!({ "name": "x", "command": "x", "shell": true }), "unknown field \"shell\""),
        (json!({ "name": 3, "command": "x" }), "name must be text"),
        (json!({ "name": " x", "command": "x" }), "starts or ends with a space"),
        (json!({ "name": "", "command": "x" }), "the name is empty"),
        (json!({ "name": "a".repeat(61), "command": "x" }), "longer than 60"),
        (json!({ "name": "a\nb", "command": "x" }), "control character"),
        (json!({ "name": "x", "command": 3 }), "command must be text"),
        (json!({ "name": "x", "command": "" }), "the command is empty"),
        (json!({ "name": "x", "command": { "program": "" } }), "program is empty"),
        (json!({ "name": "x", "command": { "program": "a", "args": [1] } }), "list of text"),
        (json!({ "name": "x", "command": { "program": "a", "shell": "sh" } }), "unknown field \"shell\" in command"),
        (json!({ "name": "x", "command": "x", "cwd": 1 }), "cwd must be text"),
        (json!({ "name": "x", "command": "x", "env": [] }), "env must be an object"),
    ];
    for (v, why) in cases {
        let got = read(v.clone()).unwrap_err();
        assert!(got.contains(why), "{v}: {got}");
    }
    assert_eq!(read(json!({ "name": "é".repeat(60), "command": "x" })).unwrap().name.chars().count(), 60);
}

#[test]
fn the_folder_stays_inside_the_workspace() {
    for bad in ["..", "web/../..", r"web\..\..", "/etc", r"\\server\share", r"C:\work", "C:x", "a:b", "web/x::$DATA"] {
        assert!(check_cwd(bad).is_err(), "{bad}");
    }
    assert_eq!(check_cwd("web").unwrap().as_deref(), Some("web"));
    assert_eq!(check_cwd(r"apps\web").unwrap().as_deref(), Some(r"apps\web"));
    assert_eq!(check_cwd("./web").unwrap().as_deref(), Some("./web"));
    assert_eq!(check_cwd(".").unwrap(), None);
    assert_eq!(check_cwd("").unwrap(), None);
    assert!(check_cwd(&"a".repeat(4097)).is_err());
}

#[test]
fn environment_names_and_values_are_checked() {
    let env = |m: Value| check_env(m.as_object().unwrap());
    assert!(env(json!({ "A_1": "x", "_B": "" })).is_ok());
    for (m, why) in [
        (json!({ "1A": "x" }), "letters, digits and _"),
        (json!({ "A-B": "x" }), "letters, digits and _"),
        (json!({ "": "x" }), "letters, digits and _"),
        (json!({ "PAPOTE_RUN": "x" }), "PAPOTE_"),
        (json!({ "papote_x": "x" }), "PAPOTE_"),
        (json!({ "A": 1 }), "must be text"),
        (json!({ "A": "a\0b" }), "NUL"),
        (json!({ "A": "x".repeat(32 * 1024 + 1) }), "32 KiB"),
    ] {
        let got = env(m.clone()).unwrap_err();
        assert!(got.contains(why), "{m}: {got}");
    }
    let many: Map<String, Value> = (0..=MAX_ENV).map(|i| (format!("V{i}"), json!("x"))).collect();
    assert!(check_env(&many).unwrap_err().contains("at most 200"));
}

#[test]
fn a_command_too_large_for_the_core_is_refused_here() {
    let args: Vec<String> = (0..=MAX_ARGS).map(|i| i.to_string()).collect();
    assert!(read(json!({ "name": "x", "command": { "program": "a", "args": args } })).unwrap_err().contains("at most 1000 arguments"));
    assert!(read(json!({ "name": "x", "command": format!("a {}", "b".repeat(MAX_COMMAND_BYTES)) })).unwrap_err().contains("30 KiB"));
    assert!(read(json!({ "name": "x", "command": { "program": "a", "args": ["b\0"] } })).unwrap_err().contains("NUL"));
}

#[test]
fn names_compare_ignoring_case() {
    assert_eq!(key_of("Dev"), key_of("dEV"));
    assert_eq!(key_of("École"), key_of("école"));
}
