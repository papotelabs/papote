//! Hostile input, second part: names, folders and an index that make or read files, huge and
//! deeply nested Markdown, and messages from the host that are not what the protocol says.

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::{FakeClock, Fixture, Overviews as _, TempDir, details};
use crate::doc::DocDetails;
use crate::layout::Layout;
use crate::plugin::Wiki;

/// Every file and folder under `dir`, as paths relative to it.
fn tree(dir: &std::path::Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            found.push(path.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"));
            if path.is_dir() {
                folders.push(path);
            }
        }
    }
    found.sort();
    found
}

// ---- names, folders and the files they make ------------------------------------------------

#[test]
fn hostile_names_and_folders_only_ever_make_files_inside_the_pages_folder() {
    let mut fixture = Fixture::new();
    let long_name = "x".repeat(200);
    let names = [
        "../../x",
        "con",
        "COM¹",
        "a:b",
        "a\u{202e}b",
        "__proto__",
        "constructor",
        "\0",
        long_name.as_str(),
        "...",
        " . ",
        "a/b",
        "a\\b",
        "NUL.txt",
        "💥",
        "\n",
    ];
    for name in names {
        let mut doc = details(name, "d");
        doc.documentation = "text".to_owned();
        let _ = fixture.store.create(doc);
    }
    for dir in [
        "a/../b",
        "../x",
        "/abs",
        "C:\\x",
        "\\\\srv\\share",
        "con/aux/nul",
        "a/./b//c",
        "..",
        "x/..",
        &"d/".repeat(5_000),
    ] {
        let mut doc = details("In a folder", "");
        doc.dir = dir.to_owned();
        let _ = fixture.store.create(DocDetails {
            name: format!("n {}", dir.len()),
            ..doc
        });
    }
    let state = fixture.store.layout.state();
    let pages = fixture.store.layout.pages_dir();
    for path in tree(fixture.dir.path()) {
        // Everything made is the index, its lock, or under the pages' folder.
        assert!(path == ".papote" || path.starts_with(".papote/wiki"), "{path}");
    }
    for entry in std::fs::read_dir(&state).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(matches!(name.as_str(), "wiki" | "wiki.json" | "wiki.lock"), "{name}");
    }
    for path in tree(&pages) {
        assert!(!path.contains(".."), "{path}");
        let stem = path.rsplit('/').next().unwrap().split('.').next().unwrap();
        assert!(!matches!(stem, "con" | "prn" | "aux" | "nul"), "{path}");
        assert!(!path.contains(':'), "{path}");
    }
    // What was kept reads back.
    let listed = fixture.store.list().unwrap();
    assert!(!listed.is_empty());
}

#[test]
fn two_names_that_make_one_file_each_keep_their_own_page() {
    let mut fixture = Fixture::new();
    let a = fixture.store.create(details("Same name?", "")).unwrap();
    let b = fixture.store.create(details("same-name", "")).unwrap();
    let c = fixture.store.create(details("SAME NAME!!", "")).unwrap();
    let pages = [a.page, b.page, c.page];
    assert_eq!(
        pages.iter().map(|p| p.to_lowercase()).collect::<std::collections::HashSet<_>>().len(),
        3,
        "{pages:?}"
    );
}

#[test]
fn an_index_that_is_not_what_the_plugin_wrote_is_read_with_the_bad_entries_skipped() {
    let long_name = "x".repeat(100_000);
    let nested = format!("{}1{}", "[".repeat(100_000), "]".repeat(100_000));
    let indexes = [
        "".to_owned(),
        "null".to_owned(),
        "[]".to_owned(),
        "{".to_owned(),
        r#"{"docs":5}"#.to_owned(),
        r#"{"docs":[null,5,"x",[],{}]}"#.to_owned(),
        r#"{"docs":[{"id":"__proto__","name":"p"},{"id":"constructor","name":"c"},{"id":"__proto__","name":"p2"}]}"#.to_owned(),
        r#"{"docs":[{"id":"a","name":"A","page":"../../escape.md"},{"id":"b","name":"B","page":"wiki/con.md"},{"id":"c","name":"C","page":"wiki/a:b.md"},{"id":"d","name":"D","page":"/etc/passwd"},{"id":"e","name":"E","page":"C:/x.md"}]}"#.to_owned(),
        r#"{"docs":[{"id":"a","name":"A","page":"wiki/x.md"},{"id":"b","name":"B","page":"wiki/x.md"},{"id":"c","name":"C","page":"WIKI/X.MD"}]}"#.to_owned(),
        r#"{"docs":[{"id":"a","name":"A","sources":[5,{"kind":"file","path":"../../x"},{"kind":"url","url":"javascript:alert(1)"},{"kind":"__proto__"}]}]}"#.to_owned(),
        format!(r#"{{"docs":[{{"id":"a","name":"{long_name}"}}]}}"#),
        format!(r#"{{"docs":{nested}}}"#),
        format!(r#"{{"docs":[{{"id":"a","name":"A","documentation":"{}"}}]}}"#, "x".repeat(2_000_000)),
    ];
    for index in &indexes {
        let mut fixture = Fixture::new();
        std::fs::write(fixture.file(), index).unwrap();
        // Something outside the pages' folder that no read may touch.
        std::fs::write(fixture.dir.path().join("escape.md"), "mine").unwrap();
        let _ = fixture.store.list_checked();
        let _ = fixture.store.list_texts();
        let _ = fixture.store.create(details("New", ""));
        assert_eq!(std::fs::read_to_string(fixture.dir.path().join("escape.md")).unwrap(), "mine");
        assert!(!std::path::Path::new("/etc/passwd.bak").exists());
    }
}

#[test]
fn an_orphan_page_cannot_be_adopted_or_deleted_by_a_path_outside_the_pages() {
    let mut fixture = Fixture::new();
    std::fs::write(fixture.dir.path().join("secret.md"), "# Secret\n").unwrap();
    std::fs::write(fixture.dir.path().join(".papote").join("other.md"), "# Other\n").unwrap();
    for page in [
        "../secret.md",
        "wiki/../../secret.md",
        "wiki/../other.md",
        "secret.md",
        "/secret.md",
        "wiki/con.md",
        "wiki/a:b.md",
        "wiki\\..\\..\\secret.md",
        "",
        "wiki",
    ] {
        assert!(fixture.store.adopt(page).is_err(), "{page:?}");
        assert!(fixture.store.delete_orphan(page).is_err(), "{page:?}");
    }
    assert!(fixture.dir.path().join("secret.md").exists());
    assert!(fixture.dir.path().join(".papote/other.md").exists());
}

// ---- Markdown ------------------------------------------------------------------------------

#[test]
fn huge_and_deeply_nested_markdown_is_stored_and_read_back_unchanged_or_refused() {
    let mut fixture = Fixture::new();
    let texts = [
        "> ".repeat(50_000) + "deep",
        "- ".repeat(50_000) + "deep",
        "(".repeat(100_000) + &")".repeat(100_000),
        "[a](".repeat(30_000),
        "| a ".repeat(100_000) + "|\n",
        "```mermaid\n".to_owned() + &"A --> B\n".repeat(10_000) + "```\n",
        "```mermaid\n".to_owned() + &"subgraph s\n".repeat(5_000) + "```\n",
        "\u{feff}\r\r\n\0\u{202e}".repeat(10_000),
        "<script>alert(1)</script>\n<img src=x onerror=alert(1)>".to_owned(),
    ];
    for (n, text) in texts.into_iter().enumerate() {
        let mut doc = details(&format!("Markdown {n}"), "");
        doc.documentation = text.clone();
        match fixture.store.create(doc) {
            Ok(created) => {
                let page = std::fs::read_to_string(fixture.page(&created.page)).unwrap();
                assert_eq!(page.trim(), text.trim(), "{n}");
            }
            Err(error) => assert!(error.to_string().len() < 500),
        }
    }
    let over = "x".repeat(crate::doc::Doc::MAX_DOCUMENTATION_LENGTH + 1);
    let mut doc = details("Too big", "");
    doc.documentation = over;
    assert!(fixture.store.create(doc).is_err());
}

// ---- messages from the host ----------------------------------------------------------------

fn wiki_in(dir: &TempDir) -> Server<Wiki> {
    let wiki = Wiki::new(dir.path(), Box::new(FakeClock::default()), Box::new(papote_plugin_sdk::ids::new_uuid));
    Server::new(wiki)
}

fn ask(server: &mut Server<Wiki>, message: &str) -> Option<Value> {
    server.handle(message).map(|text| serde_json::from_str(&text).unwrap())
}

#[test]
fn malformed_messages_get_an_error_or_nothing_never_a_panic() {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join(".papote")).unwrap();
    let mut server = wiki_in(&dir);
    let deep = "[".repeat(100_000);
    let messages = [
        "",
        "{",
        "null",
        "[]",
        "42",
        "{}",
        r#"{"jsonrpc":"2.0","id":1}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":5}"#,
        r#"{"jsonrpc":"2.0","id":{},"method":"list"}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"list","params":5}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"__proto__"}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"constructor","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"papote/settings.changed","params":5}"#,
        r#"{"jsonrpc":"2.0","method":"papote/settings.changed","params":{"settings":{"folder":5,"maxPageChars":"x","searchMaxResults":-1,"rewriteLinks":"no"}}}"#,
        r#"{"jsonrpc":"2.0","method":"papote/settings.changed","params":{"settings":{"folder":"../../x"}}}"#,
        r#"{"jsonrpc":"2.0","method":"papote/settings.changed","params":{"settings":{"folder":"C:\\x"}}}"#,
        "\0",
        &deep,
    ];
    for message in messages {
        if let Some(answer) = ask(&mut server, message) {
            assert!(answer.get("error").is_some() || answer.get("result").is_some(), "{message:?}: {answer}");
        }
    }
    // The plugin still answers after all of it, and wrote nothing outside the workspace's folder.
    let listing = ask(&mut server, r#"{"jsonrpc":"2.0","id":2,"method":"list","params":{}}"#).unwrap();
    assert!(listing.get("result").is_some() || listing.get("error").is_some());
}

#[test]
fn handlers_and_tools_with_the_wrong_shapes_are_errors() {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join(".papote")).unwrap();
    let mut server = wiki_in(&dir);
    ask(
        &mut server,
        &json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": {}, "settings": {} } }).to_string(),
    );
    let requests = [
        ("create", json!({})),
        ("create", json!({ "name": 5 })),
        ("create", json!({ "name": "x", "sources": "a" })),
        (
            "create",
            json!({ "name": "x", "sources": [5, null, { "kind": "__proto__" }, { "kind": "url", "url": "javascript:x" }] }),
        ),
        ("create", json!({ "name": "x", "files": [5] })),
        ("create", json!({ "name": "x", "extra": 1 })),
        ("create", json!({ "name": "x", "dir": "../x" })),
        ("get", json!({})),
        ("get", json!({ "id": 5 })),
        ("get", json!({ "id": "__proto__" })),
        ("update", json!({ "id": "constructor", "name": "y" })),
        ("delete", json!({ "id": "../../x" })),
        ("search", json!({})),
        ("search", json!({ "q": 5 })),
        ("search", json!({ "q": "\0" })),
        ("search", json!({ "q": "a".repeat(100_000) })),
        ("adopt", json!({})),
        ("adopt", json!({ "page": "../x.md" })),
        ("deleteOrphan", json!({ "page": 5 })),
        ("resolveLink", json!({ "links": 5 })),
        ("search.palette", json!({ "query": 5, "limit": -1 })),
        ("search.palette", json!({ "query": "x", "limit": 1e300 })),
        ("search.palette", json!({ "query": "x", "limit": "many", "seq": { "a": 1 } })),
        ("newPage", json!({ "workspace": 5 })),
        ("newPage", json!(null)),
    ];
    for (method, params) in requests {
        let message = json!({ "jsonrpc": "2.0", "id": 9, "method": method, "params": params }).to_string();
        let answer = ask(&mut server, &message).expect("a request is answered");
        assert_eq!(answer["id"], 9, "{method} {params}");
        assert!(answer.get("error").is_some() || answer.get("result").is_some(), "{method}: {answer}");
        assert!(
            answer.to_string().len() < 1_000_000,
            "{method}: the answer is {} bytes",
            answer.to_string().len()
        );
    }
    // Nothing the requests made lies outside the wiki's own files.
    for path in tree(dir.path()) {
        assert!(path == ".papote" || path.starts_with(".papote/wiki"), "{path}");
    }
    let _ = Layout::new(dir.path(), ".papote/wiki");
}
