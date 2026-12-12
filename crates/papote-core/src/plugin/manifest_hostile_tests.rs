//! A hostile `plugin.json`: a backend that would run a program it does not declare, escape its
//! folder, or pass as wasm while it runs natively; identity keys that do not parse. Each is
//! refused with the key at fault.

use crate::plugin::manifest::{ManifestError, parse};
use serde_json::{Value, json};

fn base() -> Value {
    json!({ "id": "demo", "name": "Demo", "version": "1.0.0", "api": 1 })
}

fn native(backend: Value) -> Value {
    let mut v = base();
    v["power"] = json!(true);
    v["permissions"] = json!({ "programs": { "always": ["node>=22"] } });
    v["backend"] = backend;
    v
}

fn refused(v: Value) -> String {
    match parse(&v.to_string()) {
        Err(ManifestError::Invalid(e)) => e,
        other => panic!("expected Invalid for {v}: {other:?}"),
    }
}

#[test]
fn a_native_backend_runs_only_declared_programs_or_files_of_its_folder() {
    for (backend, says) in [
        (
            json!({ "kind": "native", "run": ["python", "x.py"] }),
            "backend.run runs \"python\"",
        ),
        (
            json!({ "kind": "native", "run": ["cmd.exe", "/c"] }),
            "backend.run runs \"cmd.exe\"",
        ),
        (
            json!({ "kind": "native", "run": ["../../bin/evil"] }),
            "backend.run:",
        ),
        (
            json!({ "kind": "native", "run": ["C:\\Windows\\cmd.exe"] }),
            "backend.run:",
        ),
        (
            json!({ "kind": "native", "run": ["/bin/sh"] }),
            "backend.run:",
        ),
        (
            json!({ "kind": "native", "run": ["node", ""] }),
            "empty argument",
        ),
        (json!({ "kind": "native", "run": [] }), "needs backend.run"),
        // `run` is the argv of every OS without its own: never left out.
        (
            json!({ "kind": "native", "macos": ["./bin/x"] }),
            "backend.run is empty",
        ),
        (
            json!({ "kind": "native", "run": ["node", "x.js"], "windows": [] }),
            "backend.windows is empty",
        ),
        (
            json!({ "kind": "native", "run": ["node", "x.js"], "linux": ["sh", "-c", "x"] }),
            "backend.linux runs \"sh\"",
        ),
        (
            json!({ "kind": "native", "run": ["node"], "component": "x.wasm" }),
            "backend.component is for kind \"wasm\"",
        ),
    ] {
        let e = refused(native(backend.clone()));
        assert!(e.contains(says), "{backend}: {e}");
    }
    // `node.exe` is the declared `node`; a path in the folder needs no declaration.
    for ok in [
        json!({ "kind": "native", "run": ["node.exe", "x.js"] }),
        json!({ "kind": "native", "run": ["node"], "macos": ["./bin/x"] }),
    ] {
        assert!(parse(&native(ok.clone()).to_string()).is_ok(), "{ok}");
    }
}

#[test]
fn a_native_backend_needs_power_and_an_explicit_kind() {
    let mut v = native(json!({ "kind": "native", "run": ["node", "x.js"] }));
    v["power"] = json!(false);
    assert!(refused(v).contains("only a power plugin"));
    // An argv without a kind is not guessed native.
    let e = refused(native(json!({ "run": ["node", "x.js"] })));
    assert!(e.contains("no kind"), "{e}");
}

#[test]
fn a_wasm_backend_is_one_component_in_the_folder_and_no_argv() {
    let wasm = |b: Value| {
        let mut v = base();
        v["backend"] = b;
        v
    };
    for (backend, says) in [
        (json!({ "kind": "wasm" }), "needs backend.component"),
        (json!({ "component": "../x.wasm" }), "backend.component:"),
        (
            json!({ "component": "..\\..\\x.wasm" }),
            "backend.component:",
        ),
        (
            json!({ "kind": "wasm", "component": "x.wasm", "run": ["node"] }),
            "backend.run is for",
        ),
        (
            json!({ "kind": "wasm", "component": "x.wasm", "macos": ["x"] }),
            "backend.macos is for",
        ),
    ] {
        let e = refused(wasm(backend.clone()));
        assert!(e.contains(says), "{backend}: {e}");
    }
    assert!(parse(&wasm(json!({ "component": "backend/x.wasm" })).to_string()).is_ok());
}

#[test]
fn identity_keys_that_do_not_parse_are_refused() {
    let edits: [(&str, Value, &str); 6] = [
        ("id", json!("Not An Id"), ""),
        ("name", json!(" \t"), "`name` is empty"),
        ("version", json!("one"), ""),
        ("papote", json!("whenever"), "papote: range"),
        ("logo", json!("../logo.svg"), "logo:"),
        ("icon", json!("../x.svg"), "icon:"),
    ];
    for (key, value, says) in edits {
        let mut v = base();
        v[key] = value;
        let e = refused(v);
        assert!(e.contains(says), "{key}: {e}");
    }
    // A logo of the wrong kind is dropped with a warning, not refused.
    let mut v = base();
    v["logo"] = json!("logo.gif");
    let m = parse(&v.to_string()).unwrap();
    assert!(m.logo.is_none() && m.warnings.iter().any(|w| w.starts_with("logo:")));
}

#[test]
fn a_bad_requires_id_is_refused_and_a_bad_range_kept_with_a_warning() {
    let mut v = base();
    v["requires"] = json!({ "Bad Id": "^1" });
    assert!(refused(v).contains("requires:"));
    let mut v = base();
    v["requires"] = json!({ "git": "someday" });
    let m = parse(&v.to_string()).unwrap();
    assert_eq!(m.requires["git"], "someday");
    assert!(m.warnings.iter().any(|w| w.starts_with("requires.git")));
}

#[test]
fn a_name_that_could_forge_a_signature_is_refused() {
    let named = |name: &str| {
        let mut v = base();
        v["name"] = json!(name);
        v
    };
    assert!(parse(&named(&"D".repeat(64)).to_string()).is_ok());
    assert!(refused(named(&"D".repeat(65))).contains("over 64"));
    for bad in [
        "Doc\u{202E}ker",
        "Docker\nPapote",
        "Do\u{200B}cker",
        "Tab\tbed",
    ] {
        assert!(refused(named(bad)).contains("`name` holds"), "{bad:?}");
    }
}

#[test]
fn a_guide_or_agent_path_outside_the_folder_is_named_when_read() {
    let warnings = |key: &str, value: Value| {
        let mut v = base();
        v[key] = value;
        parse(&v.to_string()).map(|m| m.warnings)
    };
    let guide = warnings("guide", json!("../GUIDE.md")).unwrap();
    assert!(
        guide.len() == 1 && guide[0].starts_with("guide:"),
        "{guide:?}"
    );
    let drive = warnings("guide", json!("C:/x/GUIDE.md")).unwrap();
    assert!(drive[0].starts_with("guide:"), "{drive:?}");
    let agents = warnings("agents", json!(["agents/a.md", "/etc/*.md"])).unwrap();
    assert_eq!(agents.len(), 1, "only the one outside: {agents:?}");
    assert!(agents[0].starts_with("agents:") && agents[0].contains("/etc/*.md"));
    assert_eq!(
        warnings("agents", json!(["agents/*.md"])).unwrap(),
        Vec::<String>::new()
    );
}
