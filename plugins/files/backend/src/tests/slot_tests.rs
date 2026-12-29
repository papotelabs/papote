//! The Explorer's actions, and the handlers of the slots Files fills: `file:` links
//! (`shell.link`), the Ctrl K provider (`shell.search`), the row menu (`shell.menu`) and the
//! commands (`shell.command`), with what they send the view and the shell.

use super::{CannedRg, Ws};
use crate::links::{FileLink, parse, path_of_route, route};
use crate::quick::{best, score, split_line};
use serde_json::{Value, json};

#[test]
fn new_files_and_folders_are_made_never_over_an_entry() {
    let mut ws = Ws::new("create", &[("a.txt", b"a")]);
    assert_eq!(
        ws.handler("file.create", json!({ "path": "src/new.rs" })).unwrap(),
        json!({ "path": "src/new.rs" })
    );
    assert_eq!(ws.file("src/new.rs"), "");
    assert!(ws.handler("file.create", json!({ "path": "a.txt" })).unwrap_err().contains("already exists"));
    assert_eq!(ws.file("a.txt"), "a");
    assert_eq!(ws.handler("folder.create", json!({ "path": "docs/img" })).unwrap()["path"], "docs/img");
    assert!(ws.path("docs/img").is_dir());
    assert!(ws.handler("folder.create", json!({ "path": "docs" })).unwrap_err().contains("already exists"));
    assert!(
        ws.handler("file.create", json!({ "path": "../out.txt" }))
            .unwrap_err()
            .contains("outside the workspace")
    );
    assert!(ws.handler("file.create", json!({ "path": ".git/x" })).unwrap_err().contains(".git"));
    assert!(ws.handler("file.create", json!({ "path": "a?.txt" })).unwrap_err().contains("not allowed"));
}

#[test]
fn copy_puts_a_copy_in_a_folder_under_a_free_name() {
    let mut ws = Ws::new(
        "copy",
        &[("a.txt", b"a"), (".env", b"e"), ("src/m.rs", b"m"), ("src/deep/n.rs", b"n"), ("docs/x", b"x")],
    );
    // Into another folder: its own name.
    let c = ws.handler("file.copy", json!({ "from": "a.txt", "into": "docs" })).unwrap();
    assert_eq!(c, json!({ "path": "docs/a.txt", "dir": false }));
    assert_eq!(ws.file("docs/a.txt"), "a");
    // Into its own folder: `copy`, then `copy 2`, before the extension; a dotfile keeps its name whole.
    assert_eq!(ws.handler("file.copy", json!({ "from": "a.txt", "into": "" })).unwrap()["path"], "a copy.txt");
    assert_eq!(ws.handler("file.copy", json!({ "from": "a.txt", "into": "" })).unwrap()["path"], "a copy 2.txt");
    assert_eq!(ws.file("a.txt"), "a");
    assert_eq!(ws.handler("file.copy", json!({ "from": ".env", "into": "" })).unwrap()["path"], ".env copy");
    // A folder, whole.
    let c = ws.handler("file.copy", json!({ "from": "src", "into": "docs" })).unwrap();
    assert_eq!(c, json!({ "path": "docs/src", "dir": true }));
    assert_eq!(ws.file("docs/src/deep/n.rs"), "n");
    assert_eq!(ws.handler("file.copy", json!({ "from": "src", "into": "" })).unwrap()["path"], "src copy");
    // Refusals.
    let into_itself = ws.handler("file.copy", json!({ "from": "src", "into": "src/deep" })).unwrap_err();
    assert!(into_itself.contains("into itself"), "{into_itself}");
    assert!(
        ws.handler("file.copy", json!({ "from": "a.txt", "into": "docs/x" }))
            .unwrap_err()
            .contains("not a folder")
    );
    assert!(ws.handler("file.copy", json!({ "from": "", "into": "docs" })).is_err());
    assert!(
        ws.handler("file.copy", json!({ "from": "gone", "into": "docs" }))
            .unwrap_err()
            .contains("not found")
    );
    assert!(
        ws.handler("file.copy", json!({ "from": "a.txt", "into": ".git" }))
            .unwrap_err()
            .contains(".git")
    );
    assert!(ws.handler("file.copy", json!({ "from": "a.txt", "into": "../" })).is_err());
}

#[test]
fn copy_never_writes_over_a_taken_name_and_refuses_git_stream_names() {
    let mut ws = Ws::new("copy-taken", &[("a.txt", b"a"), ("a copy.txt", b"keep"), ("d/x", b"x")]);
    let c = ws.handler("file.copy", json!({ "from": "a.txt", "into": "" })).unwrap();
    assert_eq!(c["path"], "a copy 2.txt");
    assert_eq!(ws.file("a copy.txt"), "keep");
    assert_eq!(ws.file("a copy 2.txt"), "a");
    for into in [".git::$INDEX_ALLOCATION", ".git:stream", ".git. "] {
        let err = ws.handler("file.copy", json!({ "from": "a.txt", "into": into })).unwrap_err();
        assert!(err.contains(".git"), "{into}: {err}");
    }
}

#[test]
fn rename_moves_inside_the_workspace_and_never_over_an_entry() {
    let mut ws = Ws::new("rename", &[("a.txt", b"a"), ("b.txt", b"b"), ("src/m.rs", b"m")]);
    let moved = ws.handler("file.rename", json!({ "from": "a.txt", "to": "docs/a.md" })).unwrap();
    assert_eq!(moved, json!({ "from": "a.txt", "to": "docs/a.md", "dir": false }));
    assert_eq!(ws.file("docs/a.md"), "a");
    assert!(
        ws.handler("file.rename", json!({ "from": "b.txt", "to": "docs/a.md" }))
            .unwrap_err()
            .contains("already exists")
    );
    assert!(
        ws.handler("file.rename", json!({ "from": "src", "to": "src/inner" }))
            .unwrap_err()
            .contains("into itself")
    );
    assert_eq!(ws.handler("file.rename", json!({ "from": "src", "to": "lib" })).unwrap()["dir"], true);
    assert_eq!(ws.file("lib/m.rs"), "m");
    assert!(ws.handler("file.rename", json!({ "from": "", "to": "x" })).is_err());
    assert!(
        ws.handler("file.rename", json!({ "from": "gone.txt", "to": "x" }))
            .unwrap_err()
            .contains("not found")
    );
}

#[test]
fn a_change_of_names_tells_the_shell_links_changed_at_most_every_two_seconds() {
    let mut ws = Ws::new("links-changed", &[]);
    ws.handler("file.create", json!({ "path": "a.txt" })).unwrap();
    let sent = ws.notes();
    assert_eq!(sent, [json!({ "jsonrpc": "2.0", "method": "linksChanged", "params": { "schemes": ["file"] } })]);
    ws.handler("file.create", json!({ "path": "b.txt" })).unwrap();
    assert!(ws.notes().is_empty(), "held back within 2 s");
    // A failed action changes nothing.
    ws.handler("file.create", json!({ "path": "b.txt" })).unwrap_err();
    assert!(ws.notes().is_empty());
}

#[test]
fn menu_items_and_commands_are_relayed_to_the_view() {
    let mut ws = Ws::new("menu", &[("src/m.rs", b"m")]);
    let params = json!({ "workspace": "dev", "place": "files.tree-row", "context": { "path": "src", "dir": true }, "item": "new-file" });
    assert_eq!(ws.handler("menu.run", params).unwrap(), json!({}));
    let note = ws.notes().remove(0);
    assert_eq!(note["method"], "view.event");
    assert_eq!(
        note["params"],
        json!({ "name": "action", "data": { "action": "new-file", "path": "src", "dir": true } })
    );
    // An editor tab's item, on a file gone from the disk: relayed all the same.
    let params = json!({ "workspace": "dev", "place": "files.editor-tab", "context": { "path": "src/gone.rs", "dirty": false }, "item": "tab-close-others" });
    assert_eq!(ws.handler("menu.run", params).unwrap(), json!({}));
    let note = ws.notes().remove(0);
    assert_eq!(
        note["params"]["data"],
        json!({ "action": "tab-close-others", "path": "src/gone.rs", "dir": false })
    );
    assert!(
        ws.handler("menu.run", json!({ "workspace": "dev", "place": "x", "context": {}, "item": "rename" }))
            .is_err()
    );
    assert!(
        ws.handler(
            "menu.run",
            json!({ "workspace": "dev", "place": "x", "context": { "path": "a" }, "item": "duplicate" })
        )
        .is_err()
    );
    // Delete is relayed as a menu item like the others: the view asks for it (and confirms a folder).
    let params = json!({ "workspace": "dev", "place": "files.tree-row", "context": { "path": "src/m.rs", "dir": false }, "item": "delete" });
    assert_eq!(ws.handler("menu.run", params).unwrap(), json!({}));
    assert_eq!(
        ws.notes().remove(0)["params"]["data"],
        json!({ "action": "delete", "path": "src/m.rs", "dir": false })
    );
    // On the Files tab, a command is relayed to the view: no route, the address stays.
    for here in ["/w/dev/files", "/w/dev/files/src/m.rs?c=x", "/w/dev/files?pane=y"] {
        let answer = ws.handler(
            "command.run",
            json!({ "workspace": "dev", "command": "quick-open", "context": { "route": here } }),
        );
        assert_eq!(answer.unwrap(), json!({}), "{here}");
        let note = ws.notes().remove(0);
        assert_eq!(note["params"]["data"], json!({ "action": "quick-open" }));
    }
    assert!(
        ws.handler("command.run", json!({ "workspace": "dev", "command": "format", "context": {} }))
            .is_err()
    );
}

#[test]
fn the_editor_commands_are_relayed_like_the_others() {
    let mut ws = Ws::new("editor-commands", &[]);
    for command in ["go-to-symbol", "go-back", "go-forward", "format-document", "rename-symbol", "quick-fix"] {
        let relayed = ws.handler(
            "command.run",
            json!({ "workspace": "dev", "command": command, "context": { "route": "/w/dev/files/a.rs" } }),
        );
        assert_eq!(relayed.unwrap(), json!({}), "{command}");
        assert_eq!(ws.notes().remove(0)["params"]["data"], json!({ "action": command }));
    }
}

#[test]
fn a_command_from_another_tab_routes_to_the_files_tab_with_a_hint() {
    let mut ws = Ws::new("command-route", &[]);
    for (here, command) in [
        ("/w/dev/git", "quick-open"),
        ("/w/dev/filesx", "search-files"),
        ("/w/other/files", "new-file"),
        ("", "new-folder"),
    ] {
        let context = if here.is_empty() { json!({}) } else { json!({ "route": here }) };
        let answer = ws
            .handler("command.run", json!({ "workspace": "dev", "command": command, "context": context }))
            .unwrap();
        assert_eq!(answer, json!({ "route": { "tab": "files", "query": { "do": command } } }), "{here}");
    }
    assert!(ws.notes().is_empty(), "nothing relayed: the view may not run");
}

// --- file: links ------------------------------------------------------------------------------

#[test]
fn link_syntax() {
    assert_eq!(
        parse("file:src/a.rs#16-17").unwrap(),
        FileLink {
            path: "src/a.rs".into(),
            lines: Some((16, 17))
        }
    );
    assert_eq!(
        parse("file:src\\a%20b.rs#4").unwrap(),
        FileLink {
            path: "src/a b.rs".into(),
            lines: Some((4, 4))
        }
    );
    assert_eq!(parse("file:./src/../a.rs").unwrap().path, "a.rs");
    assert_eq!(parse("file:/etc/hosts").unwrap_err().0, "forbidden");
    assert_eq!(parse("file:C:/x").unwrap_err().0, "forbidden");
    assert_eq!(parse("file:../x").unwrap_err().0, "forbidden");
    assert_eq!(parse("file:a.rs#9-3").unwrap_err().0, "invalid");
    assert_eq!(parse("file:a%zz").unwrap_err().0, "invalid");
    assert_eq!(parse("file:").unwrap_err().0, "invalid");
}

#[test]
fn links_resolve_to_the_files_tab() {
    let mut ws = Ws::new("links", &[("server/src/restart rs.rs", b"x\n"), (".env", b"S=1")]);
    let links = json!([
        "file:server/src/restart%20rs.rs#16-17",
        "file:server/",
        "file:.env",
        "file:gone.rs",
        "file:/etc/hosts",
        3
    ]);
    let answer = ws.handler("links.resolve", json!({ "workspace": "dev", "links": links })).unwrap();
    let r = answer["results"].as_array().unwrap();
    assert_eq!(r.len(), 6);
    assert_eq!(
        r[0],
        json!({ "route": "/w/dev/files/server/src/restart%20rs.rs?line=16-17", "target": { "lines": "16-17" }, "title": "restart rs.rs:16-17", "icon": "file-code" })
    );
    assert_eq!(r[1], json!({ "route": "/w/dev/files/server", "title": "server/", "icon": "folder" }));
    assert_eq!(r[2]["route"], "/w/dev/files/.env");
    assert_eq!(r[3]["error"], "not-found");
    assert_eq!(r[4]["error"], "forbidden");
    assert_eq!(r[5]["error"], "invalid");
}

#[test]
fn a_link_to_a_markdown_file_opens_it_as_text() {
    let mut ws = Ws::new("links-md", &[("docs/Guide.MD", b"# A\n"), ("notes.markdown", b"x"), ("md", b"x")]);
    let links = json!(["file:docs/Guide.MD", "file:docs/Guide.MD#1", "file:notes.markdown", "file:md"]);
    let answer = ws.handler("links.resolve", json!({ "workspace": "dev", "links": links })).unwrap();
    let r = answer["results"].as_array().unwrap();
    assert_eq!(r[0]["route"], "/w/dev/files/docs/Guide.MD?view=text");
    assert_eq!(r[1]["route"], "/w/dev/files/docs/Guide.MD?line=1");
    assert_eq!(r[2]["route"], "/w/dev/files/notes.markdown?view=text");
    assert_eq!(r[3]["route"], "/w/dev/files/md");
    assert!(!crate::links::is_markdown(".md") && crate::links::is_markdown("a/b.Markdown"));
}

#[test]
fn links_take_the_real_letter_case_on_a_case_insensitive_disk() {
    let mut ws = Ws::new("links-case", &[("Src/Main.rs", b"x")]);
    let answer = ws
        .handler("links.resolve", json!({ "workspace": "dev", "links": ["file:src/main.rs"] }))
        .unwrap();
    let r = &answer["results"][0];
    if ws.path("src/main.rs").exists() {
        assert_eq!(r["route"], "/w/dev/files/Src/Main.rs");
    } else {
        assert_eq!(r["error"], "not-found");
    }
}

#[test]
fn routes_and_back() {
    assert_eq!(route("dev", "a b/c#.rs"), "/w/dev/files/a%20b/c%23.rs");
    assert_eq!(path_of_route("dev", "/w/dev/files/a%20b/c%23.rs?line=3").as_deref(), Some("a b/c#.rs"));
    assert_eq!(path_of_route("dev", "/w/dev/files"), None);
    assert_eq!(path_of_route("dev", "/w/dev/git/a.rs"), None);
}

// --- Quick open and the palette ------------------------------------------------------------------

#[test]
fn names_match_by_letters_in_order_the_file_name_first() {
    assert!(score("rst", "server/restart.rs").is_some());
    assert!(score("xyz", "server/restart.rs").is_none());
    let files: Vec<String> = ["docs/restart-notes.md", "server/src/runner/restart.rs", "server/r/e/s/t.rs"]
        .map(String::from)
        .to_vec();
    let (hits, total) = best(&files, "restart.rs", 10);
    assert_eq!(total, 1);
    assert_eq!(hits[0].0, "server/src/runner/restart.rs");
    assert_eq!(split_line("main.rs:12"), ("main.rs", Some(12)));
    assert_eq!(split_line("a:b"), ("a:b", None));
}

#[test]
fn files_find_lists_names_without_rg() {
    let mut ws = Ws::new("find", &[("src/main.rs", b""), ("src/lib.rs", b""), ("target/x.rs", b"")]);
    let found = ws.handler("files.find", json!({ "query": "main:3" })).unwrap();
    assert_eq!(found, json!({ "files": [{ "path": "src/main.rs", "line": 3 }], "total": 1 }));
    let all = ws.handler("files.find", json!({ "query": "rs" })).unwrap();
    assert_eq!(all["total"], 2, "target/ is excluded");
}

fn palette(ws: &mut Ws, query: &str, route: &str, rg: &CannedRg) -> Value {
    let params = json!({ "workspace": "dev", "query": query, "seq": 7, "limit": 8, "context": { "route": route } });
    let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "search.palette", "params": params });
    let answer: Value = serde_json::from_str(&ws.send_with(&msg, rg.clone()).unwrap()).unwrap();
    answer["result"].clone()
}

#[test]
fn the_palette_lists_files_then_the_two_search_rows() {
    let mut ws = Ws::new("palette", &[("server/restart.rs", b"x"), ("README.md", b"x")]);
    let rg = CannedRg::new(vec!["server/restart.rs\nREADME.md\n"]);
    let r = palette(&mut ws, "rest", "/w/dev/files/README.md", &rg);
    assert_eq!(r["seq"], 7);
    let results = r["results"].as_array().unwrap();
    assert_eq!(results[0]["target"], "file:server/restart.rs");
    assert_eq!((results[0]["group"].clone(), results[0]["detail"].clone()), (json!("Files"), json!("server")));
    let find = &results[1];
    assert_eq!(find["action"]["route"], "/w/dev/files/README.md?find=rest");
    assert_eq!((find["group"].clone(), find["secondary"].clone()), (json!("Search"), json!(true)));
    assert_eq!(results[2]["action"]["route"], "/w/dev/files/README.md?search=rest");
    // No file open: no "Find in" row. The list is reused: rg ran once.
    let r = palette(&mut ws, "zzz q", "/w/dev/git", &rg);
    let ids: Vec<&str> = r["results"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["all"]);
    assert_eq!(r["results"][0]["action"]["route"], "/w/dev/files?search=zzz%20q");
    assert_eq!(rg.args.borrow().len(), 1);
    assert_eq!(palette(&mut ws, "  ", "/", &rg)["results"], json!([]));
}

#[test]
fn the_palette_counts_the_files_left_out_and_never_its_two_search_rows() {
    let mut ws = Ws::new(
        "palette-more",
        &[("src/restart.rs", b"x"), ("src/rest.rs", b"x"), ("docs/rest.md", b"x"), ("README.md", b"x")],
    );
    let rg = CannedRg::new(vec!["src/restart.rs\nsrc/rest.rs\ndocs/rest.md\nREADME.md\n"]);
    let mut ask = |limit: u64| {
        let params = json!({ "workspace": "dev", "query": "rest", "seq": 1, "limit": limit, "context": { "route": "/w/dev/files/README.md" } });
        let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "search.palette", "params": params });
        let answer: Value = serde_json::from_str(&ws.send_with(&msg, rg.clone()).unwrap()).unwrap();
        answer["result"].clone()
    };
    // Three names hold "rest"; README.md does not.
    for (limit, files, more) in [(1, 1, 2), (2, 2, 1), (100, 3, 0)] {
        let r = ask(limit);
        let (search, found): (Vec<&Value>, Vec<&Value>) = r["results"].as_array().unwrap().iter().partition(|x| x["secondary"] == true);
        assert_eq!((found.len(), r["more"].as_u64()), (files, Some(more)), "limit {limit}");
        // How the shell tells them apart: a file is a `file:` target and never secondary; the
        // search rows are secondary actions, after the files, whatever the limit.
        assert!(
            found
                .iter()
                .all(|x| x["target"].as_str().is_some_and(|t| t.starts_with("file:")) && x["secondary"].is_null())
        );
        assert_eq!(search.iter().map(|x| x["id"].as_str().unwrap()).collect::<Vec<_>>(), ["find", "all"]);
        assert!(search.iter().all(|x| x["target"].is_null() && x["action"]["route"].is_string()));
    }
}

#[test]
fn the_palette_takes_a_locale_and_falls_back_to_english() {
    let mut ws = Ws::new("palette-locale", &[("data.json", b"{}"), ("logo.png", b"x")]);
    for locale in [json!("fr-FR"), json!("en"), json!("")] {
        let params = json!({ "workspace": "dev", "query": ".", "seq": 1, "limit": 8, "context": { "route": "/w/dev/files/data.json" }, "locale": locale });
        let r = ws.handler("search.palette", params).unwrap();
        let rows = r["results"].as_array().unwrap();
        let find = rows.iter().find(|x| x["id"] == "find").unwrap();
        assert_eq!(find["title"], "Find \u{201c}.\u{201d} in data.json");
        assert_eq!(find["group"], "Search");
        let mut icons: Vec<&str> = rows.iter().filter(|x| x["group"] == "Files").map(|x| x["icon"].as_str().unwrap()).collect();
        icons.sort_unstable();
        assert_eq!(icons, ["file-json", "image"]);
    }
    let bad = json!({ "workspace": "dev", "query": "a", "seq": 1, "limit": 8, "context": {}, "locale": 3 });
    assert!(ws.handler("search.palette", bad).is_err());
}

#[test]
fn words_pick_the_language_and_fill_once() {
    use crate::words::{fill, language};
    assert_eq!(language(Some("fr-FR")).as_deref(), Some("fr"));
    assert_eq!(language(Some("EN_gb")).as_deref(), Some("en"));
    assert_eq!(language(Some("")), None);
    assert_eq!(language(None), None);
    assert_eq!(fill("Find {query} in {name}", &[("query", "{name}"), ("name", "a.rs")]), "Find {name} in a.rs");
    assert_eq!(fill("{x} and {", &[]), "{x} and {");
}
