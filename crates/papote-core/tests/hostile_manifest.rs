//! Hostile `plugin.json` files and hostile MCP answers, against the rules of the wiki (Plugin
//! manifest: Names, 7. Permissions; Plugin runtime: As built in the MVP). Each case is one a
//! plugin author could write by mistake or on purpose to reach outside its folder, take a name
//! that is not its own, or break every turn.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::plugin::manifest::{ManifestError, parse};
use papote_core::plugin::mcp::{MAX_CARD_DATA, MAX_FALLBACK, tool_outcome, tool_page};
use papote_core::plugin::names::{PluginId, check_handler, check_relative_path, check_view_path};
use papote_core::plugin::permissions::parse_program;
use serde_json::{Value, json};

fn valid() -> Value {
    json!({
        "id": "demo",
        "name": "Demo",
        "version": "0.1.0",
        "api": 1,
        "power": true,
        "backend": { "kind": "native", "run": ["node", "main.js"] },
        "permissions": { "programs": { "always": ["node"] } },
        "contribute": {
            "shell.tab": [{ "id": "dice", "title": "Dice", "icon": "dices", "view": "views/tab.js" }]
        }
    })
}

fn refused(edit: impl FnOnce(&mut Value)) -> bool {
    let mut v = valid();
    edit(&mut v);
    parse(&v.to_string()).is_err()
}

#[test]
fn the_base_manifest_is_valid() {
    assert!(parse(&valid().to_string()).is_ok());
}

#[test]
fn ids_outside_the_name_rules_are_refused() {
    for id in [
        "dé",
        "демо",
        "ｄｅｍｏ",
        "demo\u{200b}",
        "de\nmo",
        "de mo",
        "demo\u{0}",
        "de/mo",
        "..",
        "de.mo",
        "a__b",
        "Papote",
        "papote",
        "shell",
        "conversation",
        "",
    ] {
        assert!(refused(|v| v["id"] = json!(id)), "{id:?}");
        assert!(PluginId::parse(id).is_err(), "{id:?}");
    }
    assert!(!refused(|v| v["id"] = json!("a".repeat(24))));
    assert!(refused(|v| v["id"] = json!("a".repeat(25))));
}

#[test]
fn a_repeated_key_is_refused_rather_than_read_last() {
    let base = valid().to_string();
    // `{"id":"demo",…,"id":"papote"}`: a reader keeping the last would take a reserved id.
    let twice = format!("{},\"id\":\"papote\"}}", &base[..base.len() - 1]);
    assert!(
        matches!(parse(&twice), Err(ManifestError::Syntax(_))),
        "{twice}"
    );
}

#[test]
fn deep_nesting_is_refused_without_overflowing_the_stack() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let base = valid().to_string();
    let text = format!(
        "{},\"settings\":{{\"x\":{{\"default\":{deep}}}}}}}",
        &base[..base.len() - 1]
    );
    assert!(matches!(parse(&text), Err(ManifestError::Syntax(_))));
}

#[test]
fn backend_programs_stay_inside_the_folder_or_on_the_declared_list() {
    for run in [
        json!(["C:\\Windows\\System32\\cmd.exe"]),
        json!(["C:/Windows/System32/cmd.exe"]),
        json!(["c:cmd.exe"]),
        json!(["\\\\evil\\share\\x.exe"]),
        json!(["//evil/share/x.exe"]),
        json!(["\\\\?\\C:\\x.exe"]),
        json!(["/bin/sh"]),
        json!(["bin/../../x"]),
        json!(["bin\\..\\..\\x.exe"]),
        json!(["./../x"]),
        json!(["bin//x"]),
        json!(["cmd"]),
        json!(["NODE"]),
        json!(["node.EXE"]),
        json!(["node", ""]),
    ] {
        assert!(refused(|v| v["backend"]["run"] = run.clone()), "{run}");
        assert!(
            refused(|v| v["backend"]["windows"] = run.clone()),
            "windows {run}"
        );
    }
    assert!(!refused(
        |v| v["backend"]["run"] = json!(["./bin/papote-demo"])
    ));
    assert!(!refused(
        |v| v["backend"]["windows"] = json!(["node.exe", "main.js"])
    ));
}

#[test]
fn a_program_name_is_never_a_path_component() {
    for name in [".", "..", "...", "../node", "node/..", "C:node", "no\\de"] {
        assert!(parse_program(name).is_err(), "{name:?}");
        let declared = refused(|v| {
            v["backend"]["run"] = json!([name]);
            v["permissions"]["programs"]["always"] = json!([name]);
        });
        assert!(declared, "{name:?} declared and run");
    }
}

#[test]
fn views_icons_and_logos_stay_inside_the_folder() {
    for path in [
        "../x.js",
        "views/../../x.js",
        "views\\..\\..\\x.js",
        "views/..\\x.js",
        "C:x.js",
        "C:/x.js",
        "\\\\?\\C:\\x.js",
        "//server/share/x.js",
        "/x.js",
        "views/tab.js::$DATA",
        "views/./tab.js",
        "views//tab.js",
        "views/tab.js/",
        ".",
        "./",
    ] {
        assert!(check_view_path(path).is_err(), "{path:?}");
        assert!(
            refused(|v| v["contribute"]["shell.tab"][0]["view"] = json!(path)),
            "view {path:?}"
        );
    }
    for icon in [
        "../x.svg",
        "/x.svg",
        "C:/x.svg",
        "icons\\x.svg",
        "a/../../x.svg",
    ] {
        assert!(
            refused(|v| v["contribute"]["shell.tab"][0]["icon"] = json!(icon)),
            "icon {icon:?}"
        );
    }
    for logo in ["../logo.svg", "/logo.svg", "C:/logo.svg", "a\\logo.svg"] {
        assert!(refused(|v| v["logo"] = json!(logo)), "logo {logo:?}");
        assert!(check_relative_path(logo).is_err(), "{logo:?}");
    }
}

#[test]
fn handlers_cannot_reach_the_protocol() {
    for h in [
        "initialize",
        "ping",
        "tools/call",
        "notifications/cancelled",
        "resources/read",
        "x/y",
        "_private",
        "1x",
        "a b",
        "é",
        "",
    ] {
        assert!(check_handler(h).is_err(), "{h:?}");
    }
    assert!(check_handler(&"a".repeat(65)).is_err());
}

#[test]
fn file_grants_cannot_escape_through_a_variable() {
    for path in [
        "${workspace}/../x",
        "${workspace}\\..\\x",
        "${workspace}/a/../../x",
        "${home}/..",
        "${workspace}-other/x",
        "${workspace}evil",
        "${home}x/.ssh",
        "${cache}../x",
        "${nope}/x",
        "relative/x",
        "C:relative",
        "/x/${workspace}",
        // A drive or reserved character in a folder name would leave the variable's folder.
        "${workspace}/C:",
        "${workspace}/a/D:/b",
        "${home}/a?b",
        "${workspace}/nul",
        "//server/share",
        "1:/x",
    ] {
        assert!(
            refused(|v| v["permissions"]["files"] = json!({ "read": [path] })),
            "{path:?}"
        );
    }
    for path in [
        "${workspace}",
        "${workspace}/.docs",
        "${home}/.gitconfig",
        "C:/data",
        "/var/run/x.sock",
    ] {
        assert!(
            !refused(|v| v["permissions"]["files"] = json!({ "write": [path] })),
            "{path:?}"
        );
    }
}

#[test]
fn network_and_embed_grants_name_one_host() {
    for grant in [
        "https://good.com@evil.com",
        "https://evil.com/good.com",
        "https://EVIL.com",
        "https://evil.com:0",
        "https://evil.com:65536",
        "https://evil.com:-1",
        "https://",
        "https://*.com",
        "http://localhost:*",
        "tcp://db:5432/x",
        "tcp://[::1]:22",
        "file:///etc/passwd",
        "HTTPS://evil.com",
        "https://evil.com\n",
    ] {
        assert!(
            refused(|v| v["permissions"]["network"] = json!([grant])),
            "{grant:?}"
        );
    }
    for origin in [
        "http://*:*",
        "javascript://x",
        "http://localhost:*/x",
        "data:text/html",
    ] {
        assert!(
            refused(|v| v["permissions"]["embed"] = json!([origin])),
            "{origin:?}"
        );
    }
}

fn demo() -> PluginId {
    PluginId::parse("demo").unwrap()
}

#[test]
fn a_tool_listed_twice_is_offered_once() {
    // Provider APIs refuse a request whose tools repeat a name: one plugin listing a tool
    // twice would fail every turn of every conversation.
    let page = tool_page(
        &demo(),
        &json!({ "tools": [
            { "name": "roll", "description": "first" },
            { "name": "roll", "description": "second" },
            { "name": "flip" }
        ] }),
    );
    let names: Vec<&str> = page.tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["demo__roll", "demo__flip"]);
    assert_eq!(page.tools[0].description, "first");
    assert_eq!(page.faults.len(), 1, "{:?}", page.faults);
}

#[test]
fn bad_tool_entries_are_left_out_and_the_rest_offered() {
    let page = tool_page(
        &demo(),
        &json!({ "tools": [
            { "name": 42 },
            {},
            "roll",
            { "name": "" },
            { "name": "t".repeat(39) },
            { "name": "Roll" },
            { "name": "roll.dice" },
            { "name": "a__b" },
            { "name": "dé" },
            { "name": "../x" },
            { "name": "ok", "inputSchema": "not a schema", "description": 7 }
        ] }),
    );
    assert_eq!(page.tools.len(), 1, "{:?}", page.tools);
    assert_eq!(page.tools[0].name, "demo__ok");
    assert_eq!(page.tools[0].input_schema, json!({ "type": "object" }));
    assert_eq!(page.tools[0].description, "");
    assert_eq!(page.faults.len(), 10, "{:?}", page.faults);
    for result in [json!({}), json!({ "tools": {} }), json!(null), json!([1])] {
        let page = tool_page(&demo(), &result);
        assert!(page.tools.is_empty() && page.faults.len() == 1, "{result}");
    }
}

#[test]
fn card_limits_are_exact_and_cut_on_characters() {
    let card = |data: Value, fallback: Value| {
        json!({ "content": [{ "type": "text", "text": "ok" }],
                "_meta": { "papote/card": { "kind": "dice", "data": data, "fallback": fallback } } })
    };
    // `data` serialized: the string plus its two quotes.
    let at_limit = json!("x".repeat(MAX_CARD_DATA - 2));
    let (out, fault) = tool_outcome(&card(at_limit, json!("f")));
    assert!(out.card.is_some() && fault.is_none(), "{fault:?}");
    let over = json!("x".repeat(MAX_CARD_DATA - 1));
    let (out, fault) = tool_outcome(&card(over, json!("f")));
    assert!(out.card.is_none() && fault.is_some());
    assert_eq!(out.content, "ok", "the result is kept without its card");

    let long = "é".repeat(MAX_FALLBACK + 5);
    let (out, _) = tool_outcome(&card(json!({}), json!(long)));
    let fallback = out.card.unwrap().fallback;
    assert_eq!(fallback.chars().count(), MAX_FALLBACK);

    for (kind, fallback) in [
        (json!("../x"), json!("f")),
        (json!("Dice"), json!("f")),
        (json!(""), json!("f")),
        (json!(1), json!("f")),
        (json!("dice"), json!("   ")),
        (json!("dice"), json!(null)),
        (json!("dice"), json!(["f"])),
    ] {
        let result = json!({ "_meta": { "papote/card": { "kind": kind, "data": {}, "fallback": fallback } } });
        let (out, fault) = tool_outcome(&result);
        assert!(out.card.is_none() && fault.is_some(), "{result}");
    }
}

#[test]
fn odd_tool_results_are_read_without_failing() {
    let (out, _) = tool_outcome(
        &json!({ "content": [1, null, { "type": "image" }, { "type": "text" }], "isError": "true" }),
    );
    assert_eq!(
        out.content,
        "[content omitted]\n[content omitted]\n[image content omitted: its data is missing or not base64]\n"
    );
    assert!(!out.is_error, "isError must be a boolean to count");
    let (out, fault) = tool_outcome(&json!(null));
    assert_eq!(
        (out.content.as_str(), out.is_error, fault),
        ("", false, None)
    );
}
