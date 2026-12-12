// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use papote_core::plugin::manifest::parse;
use serde_json::json;

#[test]
fn what_runs_is_a_part_of_what_is_named() {
    let src = tempfile::tempdir().unwrap();
    for file in [
        "main.mjs",
        "README.md",
        "THIRD-PARTY-NOTICES.txt",
        "agents/a.md",
    ] {
        let path = src.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    let m = parse(
        &json!({ "id": "teller", "name": "T", "version": "0.0.1", "api": 1, "power": true,
        "backend": { "kind": "native", "run": ["node", "./main.mjs", "--flag"] },
        "permissions": { "programs": { "always": ["node"] } },
        "contribute": { "shell.tab": [{ "id": "t", "title": "T", "view": "views/tab.js" }] },
        "guide": "GUIDE.md", "agents": ["agents/*.md", "agents/b.md"] })
        .to_string(),
    )
    .unwrap();
    let named = named_files(src.path(), &m);
    let need = |runs, required| Named { runs, required };
    let listed: Vec<(&str, Named)> = named.iter().map(|(p, n)| (p.as_str(), *n)).collect();
    assert_eq!(
        listed,
        [
            ("GUIDE.md", need(false, true)),
            ("README.md", need(false, false)),
            ("THIRD-PARTY-NOTICES.txt", need(false, false)),
            ("agents/a.md", need(false, false)),
            ("agents/b.md", need(false, true)),
            ("main.mjs", need(true, false)),
            ("plugin.json", need(true, true)),
            ("views/tab.js", need(true, true)),
        ],
        "node is on the PATH, --flag is no file; GUIDE.md is named by `guide`, so required"
    );
    assert_eq!(
        run_files(src.path(), &m),
        ["main.mjs", "plugin.json", "views/tab.js"]
    );
}
