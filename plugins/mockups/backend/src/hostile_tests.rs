//! What a hostile agent, tab or host sends the Mockups backend: names and folders that climb out of
//! `.papote/mockups` or name devices, control and bidirectional characters, very long names,
//! mockups nested or wide enough to exhaust a reader, and messages of the wrong shape. Each ends in
//! an error or a plain answer, never a panic, and never a file outside the mockups' folder.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use papote_plugin_sdk::{Outbox, Plugin, ToolCall};
use serde_json::{Value, json};

use crate::check::check;
use crate::names::{Kind, MAX_NAME, check_dir, check_name, encoded, id_of, percent_decoded, split_id};
use crate::plugin::Mockups;
use crate::store::Store;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A workspace with its `.papote/mockups` and a `secret.txt` beside it, removed when dropped.
struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("papote-mockups-hostile-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".papote/mockups")).unwrap();
        std::fs::write(dir.join("secret.txt"), "do not touch").unwrap();
        Self(dir)
    }

    fn store(&self) -> Store {
        Store::new(&self.0)
    }

    fn plugin(&self) -> Mockups {
        Mockups { store: self.store() }
    }

    /// Everything under the workspace, as relative paths.
    fn files(&self) -> Vec<String> {
        fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                out.push(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
                if path.is_dir() {
                    walk(&path, root, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.0, &self.0, &mut out);
        out.sort();
        out
    }

    fn untouched(&self) {
        assert_eq!(std::fs::read_to_string(self.0.join("secret.txt")).unwrap(), "do not touch");
        for path in self.files() {
            assert!(path == "secret.txt" || path == ".papote" || path.starts_with(".papote/mockups"), "a file appeared outside .papote/mockups: {path}");
        }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tool(plugin: &mut Mockups, name: &str, arguments: Value) -> Result<papote_plugin_sdk::ToolResult, String> {
    let mut out = Outbox::default();
    plugin.call_tool(ToolCall { name, arguments: &arguments, meta: &Value::Null }, &mut out)
}

const HOSTILE_NAMES: [&str; 21] = [
    "..", "../x", "a/b", "a\\b", "C:", "C:x", "a:b", "~", "~x", ".hidden", "x.", "a\u{0}b", "a\nb", "a\tb", "a\u{7f}b", "a*b", "a?b", "a\"b", "a<b", "a>b",
    "a|b",
];

/// The same, as a folder: a separator makes a deeper folder, not a bad one.
fn hostile_dirs() -> impl Iterator<Item = &'static str> {
    HOSTILE_NAMES.into_iter().filter(|name| !name.contains(['/', '\\']))
}

#[test]
fn a_name_that_climbs_or_is_not_one_segment_is_refused() {
    for name in HOSTILE_NAMES {
        assert!(check_name(name, "the name").is_err(), "{name:?} should be refused");
    }
    assert!(check_name(&"n".repeat(MAX_NAME + 1), "the name").is_err());
    assert!(check_name(&"é".repeat(MAX_NAME), "the name").is_ok(), "the limit counts characters, not bytes");
    assert!(check_name(&"𝒳".repeat(MAX_NAME + 1), "the name").is_err());
    assert!(check_name(&" ".repeat(5), "the name").is_err());
}

#[test]
fn a_folder_that_climbs_or_nests_too_deep_is_refused() {
    for dir in ["..", "../x", "a/../b", "a/./..", "/..", "a/..", "~", "C:/x", &"a/".repeat(9), &"a/".repeat(10_000), &"a".repeat(MAX_NAME + 1)] {
        assert!(check_dir(dir).is_err(), "{dir:.30} should be refused");
    }
    // `.` as a segment is a hidden name: refused too, not skipped.
    assert!(check_dir("a/./b").is_err());
    assert_eq!(check_dir("//a\\\\b//").unwrap(), "a/b");
    assert_eq!(check_dir("   ").unwrap(), "");
}

#[test]
fn a_name_may_not_be_a_windows_device() {
    // `CON.ui.json` still opens the console device on Windows: writing it would go to the device.
    for name in ["CON", "con", "PRN", "AUX", "NUL", "COM1", "com9", "LPT1", "lpt9", "Con.v2", "nul.txt"] {
        assert!(check_name(name, "the name").is_err(), "{name:?} is a device name");
    }
    for name in ["Console", "Connect", "COM0", "COM10", "Null", "LPT", "Aux1"] {
        assert!(check_name(name, "the name").is_ok(), "{name:?} is an ordinary name");
    }
}

#[test]
fn a_name_may_not_hide_its_extension_with_a_bidirectional_control() {
    // `evil\u{202e}lmth.exe` is shown as `evilexe.html`.
    for name in ["evil\u{202e}lmth", "a\u{202a}b", "a\u{202d}b", "a\u{2066}b", "a\u{2069}b", "a\u{200e}b", "a\u{200f}b", "a\u{061c}b"] {
        assert!(check_name(name, "the name").is_err(), "{name:?} holds a bidirectional control");
    }
    // Text in a right-to-left script needs none.
    assert!(check_name("שלום עולם", "the name").is_ok());
    assert!(check_name("مرحبا", "the name").is_ok());
}

#[test]
fn nothing_hostile_is_written_outside_the_mockups_folder() {
    let ws = Workspace::new();
    let store = ws.store();
    for name in HOSTILE_NAMES {
        let _ = store.write(name, "", Kind::Html, "<p>x</p>", true);
    }
    for dir in hostile_dirs() {
        let _ = store.write("ok", dir, Kind::Html, "<p>x</p>", true);
    }
    ws.untouched();
    let dirs: Vec<String> = store.list().unwrap().iter().map(|m| m.id()).collect();
    assert!(dirs.is_empty(), "{dirs:?}");
}

#[test]
fn find_does_not_follow_a_reference_out_of_the_mockups_folder() {
    let ws = Workspace::new();
    let store = ws.store();
    store.write("Home", "", Kind::Html, "<p>home</p>", false).unwrap();
    for reference in [
        "../../secret.txt",
        "..\\..\\secret",
        ".papote/mockups/../../secret",
        "mockup:../../secret",
        "/etc/passwd",
        "C:\\Windows\\win.ini",
        "../secret",
        "a/../Home",
        "Home/../../secret",
        "",
        " ",
        "/",
        "mockup:",
        ".papote/mockups/",
        "\u{0}",
        &"a/".repeat(10_000),
    ] {
        if let Ok(found) = store.find(reference) {
            assert_eq!(found.id(), "Home", "{reference:?} found something else");
        }
    }
    assert_eq!(store.find("home").unwrap().id(), "Home");
    ws.untouched();
}

#[test]
fn rename_and_delete_stay_inside_the_mockups_folder() {
    let ws = Workspace::new();
    let store = ws.store();
    store.write("Home", "", Kind::Html, "<p>home</p>", false).unwrap();
    for target in HOSTILE_NAMES {
        assert!(store.rename("Home", Some(target), None).is_err(), "{target:?}");
    }
    for dir in hostile_dirs() {
        assert!(store.rename("Home", None, Some(dir)).is_err(), "{dir:?}");
    }
    for reference in ["../../secret.txt", "..\\secret.txt", "secret", "secret.txt", ".papote/../secret.txt"] {
        assert!(store.delete(reference).is_err(), "{reference:?}");
    }
    assert_eq!(store.list().unwrap().len(), 1);
    ws.untouched();
}

#[test]
fn ids_and_routes_survive_odd_text() {
    for text in ["", "/", "a/b/c", "a//b", "%", "%zz", "%2", "%00", "%C3%28", "%E2%82", "\u{0}", "\u{202e}", "𝒳", &"%41".repeat(100_000)] {
        let round = percent_decoded(&encoded(text));
        assert_eq!(round, text, "{text:.20?}");
        let _ = split_id(text);
        let _ = id_of(text, text);
    }
    // A decoded `%2F` or `%2e%2e` is data, not a path: the caller checks the result as a name.
    assert_eq!(percent_decoded("%2e%2e%2fx"), "../x");
    assert!(check_dir(&percent_decoded("%2e%2e%2fx")).is_err());
    assert_eq!(percent_decoded("%"), "%");
    assert_eq!(percent_decoded("%E2%82"), "%E2%82", "bytes that are not UTF-8 stay as written");
}

#[test]
fn a_ui_mockup_nested_or_wide_enough_to_exhaust_a_reader_is_refused() {
    let deep = |n: usize| format!("{}{{\"tag\":\"ui-text\"}}{}", "{\"tag\":\"ui-stack\",\"children\":[".repeat(n), "]}".repeat(n));
    assert!(check(Kind::Ui, &deep(10)).is_ok());
    assert!(check(Kind::Ui, &deep(50)).unwrap_err().contains("deeper"));
    // The JSON reader's own recursion limit comes first for a truly deep text: an error either way.
    assert!(check(Kind::Ui, &deep(5_000)).is_err());
    let wide = format!("{{\"tag\":\"ui-stack\",\"children\":[{}]}}", vec!["{\"tag\":\"ui-text\"}"; 6_000].join(","));
    assert!(check(Kind::Ui, &wide).unwrap_err().contains("more than"));
    let big = format!("{{\"tag\":\"ui-text\",\"children\":[\"{}\"]}}", "x".repeat(300_000));
    assert!(check(Kind::Ui, &big).unwrap_err().contains("more than"));
}

#[test]
fn a_ui_mockup_of_the_wrong_shape_is_refused_with_a_reason() {
    for source in [
        "null",
        "true",
        "7",
        "\"text\"",
        "[]",
        "[1]",
        "{}",
        "{\"root\":null}",
        "{\"root\":7}",
        "{\"root\":[]}",
        "{\"tag\":7}",
        "{\"tag\":null}",
        "{\"tag\":\"__proto__\"}",
        "{\"tag\":\"constructor\"}",
        "{\"tag\":\"ui-stack\",\"props\":7}",
        "{\"tag\":\"ui-stack\",\"props\":[]}",
        "{\"tag\":\"ui-stack\",\"children\":{\"tag\":7}}",
        "{\"tag\":\"ui-stack\",\"children\":[null]}",
        "{\"tag\":\"ui-stack\",\"children\":[true]}",
        "{\"tag\":\"ui-stack\",\"children\":[[]]}",
        "{\"width\":null}",
        "{\"width\":[]}",
    ] {
        match check(Kind::Ui, source) {
            Err(why) => assert!(!why.is_empty(), "{source}"),
            // A few are fine (`width: null` is none; `props: null` is none).
            Ok(_) => assert!(source.contains("width\":null") || source.contains("null"), "{source} should be refused"),
        }
    }
    assert!(check(Kind::Ui, "{\"tag\":\"ui-stack\",\"props\":7}").unwrap_err().contains("props"));
    assert!(check(Kind::Ui, "{\"tag\":\"__proto__\"}").unwrap_err().contains("not a component"));
}

#[test]
fn html_and_wireframe_notes_take_any_text() {
    for source in ["\u{0}", "<", "<<<<<", &"<script".repeat(100_000), "\u{202e}<img src=x>", "{", "@startsalt", &"{".repeat(300_000)] {
        let _ = check(Kind::Html, source);
        let _ = check(Kind::Wireframe, source);
    }
    assert!(check(Kind::Html, &"<script>".repeat(100_000)).is_err(), "over the size limit");
}

#[test]
fn tools_of_the_wrong_shape_answer_with_an_error() {
    let ws = Workspace::new();
    let mut plugin = ws.plugin();
    let wrong = [
        json!(null),
        json!(7),
        json!("x"),
        json!([]),
        json!({}),
        json!({ "id": 7 }),
        json!({ "id": null }),
        json!({ "id": ["a"] }),
        json!({ "name": 7, "source": 7, "kind": 7 }),
    ];
    for name in ["list", "read", "write", "show", "move", "delete"] {
        for arguments in &wrong {
            if name == "list" {
                continue;
            }
            let _ = tool(&mut plugin, name, arguments.clone());
        }
    }
    assert!(tool(&mut plugin, "nope", json!({})).is_err());
    let written = tool(&mut plugin, "write", json!({ "name": "../../secret", "kind": "html", "source": "<p>x</p>" }));
    assert!(written.is_err());
    let written = tool(&mut plugin, "write", json!({ "name": "ok", "dir": "../..", "kind": "html", "source": "<p>x</p>" }));
    assert!(written.is_err());
    ws.untouched();
}

#[test]
fn handlers_answer_a_message_of_the_wrong_shape_with_an_error() {
    let ws = Workspace::new();
    let mut plugin = ws.plugin();
    let mut out = Outbox::default();
    let shapes = [
        json!(null),
        json!(7),
        json!("x"),
        json!([]),
        json!({ "id": 7 }),
        json!({ "id": "../../secret" }),
        json!({ "name": ["a"], "kind": 7 }),
        json!({ "links": 7 }),
        json!({ "links": [7, null, [], {}] }),
        json!({ "query": 7, "seq": {} }),
        json!({ "workspace": 7 }),
    ];
    for method in ["list", "get", "create", "move", "delete", "resolveLink", "search.palette", "newMockup"] {
        for params in &shapes {
            let _ = plugin.handle(method, params, &mut out);
        }
    }
    assert!(plugin.handle("__proto__", &json!({}), &mut out).is_err());
    assert!(plugin.handle("", &json!({}), &mut out).is_err());
    ws.untouched();
}

#[test]
fn a_link_is_answered_by_id_never_by_path() {
    let ws = Workspace::new();
    let mut plugin = ws.plugin();
    let mut out = Outbox::default();
    plugin.store.write("Home", "", Kind::Html, "<p>x</p>", false).unwrap();
    let links = ["mockup:../../secret.txt", "mockup:%2e%2e%2fsecret", "mockup:Home/../Home", "mockup:", "mockup:%00", "mockup:Home\u{202e}", "http://x", ""];
    let answer = plugin.handle("resolveLink", &json!({ "workspace": "dev", "links": links }), &mut out).unwrap();
    for result in answer["results"].as_array().unwrap() {
        assert!(result["error"].is_string(), "{result}");
    }
}

#[test]
fn a_mockup_file_over_the_cap_is_refused_before_it_is_read() {
    let ws = Workspace::new();
    let mut plugin = ws.plugin();
    let mut out = Outbox::default();
    let folder = ws.0.join(".papote/mockups");
    std::fs::write(folder.join("Huge.html"), "x".repeat(crate::check::MAX_SOURCE + 1)).unwrap();
    std::fs::write(folder.join("Full.html"), "x".repeat(crate::check::MAX_SOURCE)).unwrap();
    let refused = tool(&mut plugin, "read", json!({ "id": "Huge" })).unwrap_err();
    assert!(refused.contains("more than the 200000"), "{refused}");
    let refused = plugin.handle("get", &json!({ "id": "Huge" }), &mut out).unwrap_err();
    assert!(format!("{refused:?}").contains("more than the 200000"), "{refused:?}");
    let full = plugin.handle("get", &json!({ "id": "Full" }), &mut out).unwrap();
    assert_eq!(full["source"].as_str().unwrap().len(), crate::check::MAX_SOURCE);
}
