//! What the code review of 2026-11-18 found (wiki: Code review TODO): a rename onto a different
//! letter case, writes that leave no half-written file, a scoped search and the scope's own
//! `.gitignore`, `exclude` relative to the workspace, globs without a `/`, the one shape of
//! `skipped`, `more` with context, rg's time, line endings of an edit, range reads.

use super::{CannedRg, NoRg, RealRg, Ws};
use crate::rg::{Budget, Programs, RunOutput, TIMED_OUT};
use crate::workspace::version_of;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

fn search(ws: &mut Ws, args: Value, rg: impl Programs + 'static) -> Value {
    let (text, err) = ws.call_with("search", args, rg);
    assert!(!err, "{text}");
    serde_json::from_str(&text).unwrap()
}

fn paths(v: &Value) -> Vec<String> {
    v["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_rename_to_another_letter_case_renames_and_never_replaces_another_entry() {
    let mut ws = Ws::new("rename-case", &[("README", b"mine")]);
    let case_sensitive = !ws.path("readme").exists();
    if case_sensitive {
        std::fs::write(ws.path("readme"), "another file").unwrap();
        let refused = ws.handler("file.rename", json!({ "from": "README", "to": "readme" })).unwrap_err();
        assert!(refused.contains("already exists"), "{refused}");
        assert_eq!((ws.file("README"), ws.file("readme")), ("mine".to_owned(), "another file".to_owned()));
        std::fs::remove_file(ws.path("readme")).unwrap();
    }
    // The same file under another case: renamed, on either kind of disk.
    ws.handler("file.rename", json!({ "from": "README", "to": "readme" })).unwrap();
    let names: Vec<String> = std::fs::read_dir(&ws.root)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["readme"]);
    assert_eq!(ws.file("readme"), "mine");
}

/// No `.files-tmp` left beside the files written.
fn no_temp_left(ws: &Ws, dir: &str) {
    let left: Vec<String> = std::fs::read_dir(ws.path(dir))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".files-tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn writes_go_through_a_temporary_file_that_is_gone_after() {
    let mut ws = Ws::new("atomic", &[("a.txt", b"one\n")]);
    let version = ws.version("a.txt");
    ws.ok_json("write", json!({ "path": "a.txt", "content": "two\n", "version": version }));
    ws.ok_json("write", json!({ "path": "new/b.txt", "content": "made\n" }));
    ws.ok_json("edit", json!({ "path": "a.txt", "old": "two", "new": "three" }));
    assert_eq!((ws.file("a.txt"), ws.file("new/b.txt")), ("three\n".to_owned(), "made\n".to_owned()));
    no_temp_left(&ws, "");
    no_temp_left(&ws, "new");
    // A file the agent has not read is still never written over.
    std::fs::write(ws.path("c.txt"), "theirs").unwrap();
    assert!(ws.err("write", json!({ "path": "c.txt", "content": "mine" })).contains("needs the version"));
    assert_eq!(ws.file("c.txt"), "theirs");
}

#[test]
fn an_edit_by_lines_can_add_the_final_line_break() {
    let mut ws = Ws::new("final-eol", &[("a.txt", b"a\nb")]);
    let version = ws.version("a.txt");
    ws.ok_json("edit", json!({ "path": "a.txt", "lines": "2", "new": "B\n", "version": version }));
    assert_eq!(ws.file("a.txt"), "a\nB\n");
    // Without a break in the new text, the line keeps the ending it had.
    let version = ws.version("a.txt");
    ws.ok_json("edit", json!({ "path": "a.txt", "lines": "1", "new": "A", "version": version }));
    assert_eq!(ws.file("a.txt"), "A\nB\n");
}

#[test]
fn an_edit_by_text_keeps_a_crlf_file_crlf() {
    let mut ws = Ws::new("crlf-text", &[("a.txt", b"x\r\ny\r\nlast")]);
    ws.ok_json("edit", json!({ "path": "a.txt", "old": "x", "new": "x1\nx2" }));
    assert_eq!(ws.file("a.txt"), "x1\r\nx2\r\ny\r\nlast");
    ws.ok_json("edit", json!({ "path": "a.txt", "old": "last", "new": "l1\nl2" }));
    assert_eq!(ws.file("a.txt"), "x1\r\nx2\r\ny\r\nl1\r\nl2");
}

fn scoped() -> Ws {
    Ws::new(
        "scoped",
        &[
            ("pkg/.gitignore", b"gen/\n*.out\n"),
            ("pkg/a.rs", b"restart\n"),
            ("pkg/a.out", b"restart\n"),
            ("pkg/gen/x.rs", b"restart\n"),
            ("pkg/sub/target/y.rs", b"restart\n"),
            ("pkg/sub/z.rs", b"restart\n"),
            ("top.rs", b"restart\n"),
        ],
    )
}

#[test]
fn a_search_scoped_to_a_folder_honours_that_folders_gitignore() {
    let mut ws = scoped();
    let whole = search(&mut ws, json!({ "query": "restart" }), NoRg::default());
    let scoped = search(&mut ws, json!({ "query": "restart", "path": "pkg" }), NoRg::default());
    assert_eq!(paths(&scoped), ["pkg/a.rs", "pkg/sub/z.rs"]);
    assert_eq!(paths(&whole), ["pkg/a.rs", "pkg/sub/z.rs", "top.rs"]);
    assert_eq!(scoped["skipped"]["gitignored"], 2);
    let names = search(&mut ws, json!({ "query": "", "names": true, "path": "pkg" }), NoRg::default());
    assert_eq!(names["files"], json!(["pkg/.gitignore", "pkg/a.rs", "pkg/sub/z.rs"]));
}

#[test]
fn an_anchored_exclude_is_relative_to_the_workspace_whatever_the_scope() {
    let mut ws = scoped();
    ws.server.plugin.limits.exclude = vec!["pkg/sub/".to_owned()];
    let scoped = search(&mut ws, json!({ "query": "restart", "path": "pkg" }), NoRg::default());
    assert_eq!(paths(&scoped), ["pkg/a.rs"]);
    assert_eq!(scoped["skipped"]["excluded"], json!(["pkg/sub/"]));
    // As the tree marks it.
    let tree = ws.handler("tree.list", json!({ "path": "pkg" })).unwrap();
    let sub = tree["entries"].as_array().unwrap().iter().find(|e| e["name"] == "sub").unwrap().clone();
    assert_eq!(sub["excluded"], "exclude");
}

#[test]
fn a_glob_without_a_slash_matches_names_at_any_depth_without_rg() {
    let mut ws = scoped();
    let v = search(&mut ws, json!({ "query": "restart", "path": "*.rs" }), NoRg::default());
    assert_eq!(paths(&v), ["pkg/a.rs", "pkg/sub/z.rs", "top.rs"]);
    // With a `/` the glob is the whole path.
    let v = search(&mut ws, json!({ "query": "restart", "path": "pkg/*.rs" }), NoRg::default());
    assert_eq!(paths(&v), ["pkg/a.rs"]);
}

#[test]
fn a_glob_without_a_slash_goes_to_rg_as_given_and_agrees_with_the_real_one() {
    let mut ws = scoped();
    let rg = CannedRg::new(vec![]);
    search(&mut ws, json!({ "query": "restart", "path": "*.rs" }), rg.clone());
    assert!(rg.args.borrow()[0].windows(2).any(|w| w == ["--glob", "*.rs"]), "{:?}", rg.args.borrow()[0]);
    if !RealRg::installed() {
        eprintln!("rg is not installed: the comparison is skipped");
        return;
    }
    let real = RealRg;
    for path in ["*.rs", "pkg/*.rs", "pkg"] {
        let with = search(&mut ws, json!({ "query": "restart", "path": path }), real.clone());
        let without = search(&mut ws, json!({ "query": "restart", "path": path }), NoRg::default());
        assert_eq!(with["searchedWith"], "rg");
        assert_eq!(paths(&with), paths(&without), "{path}");
    }
}

#[test]
fn skipped_has_one_shape_whoever_searched() {
    let mut ws = scoped();
    let walked = search(&mut ws, json!({ "query": "restart" }), NoRg::default());
    let rg = CannedRg::new(vec!["./top.rs\u{0}1\n"]);
    let with_rg = search(&mut ws, json!({ "query": "restart" }), rg.clone());
    assert_eq!(with_rg["searchedWith"], "rg");
    // Sorted: the object's own order follows serde_json's `preserve_order`, which another crate of
    // the workspace may turn on.
    let keys = |v: &Value| -> Vec<String> {
        let mut keys: Vec<String> = v["skipped"].as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(keys(&walked), ["binary", "excluded", "gitignored", "note"]);
    assert_eq!(keys(&with_rg), keys(&walked));
    assert!(walked["skipped"]["excluded"].is_array() && walked["skipped"]["gitignored"].is_u64());
    for key in ["excluded", "binary", "gitignored"] {
        assert!(with_rg["skipped"][key].is_null(), "{key}: rg names nothing it skips");
    }
    assert!(with_rg["skipped"]["note"].as_str().unwrap().contains("target/"));
}

#[test]
fn a_match_shown_as_trailing_context_is_not_counted_in_more() {
    let mut ws = Ws::new("more-ctx", &[("a.txt", b"hit\nhit\nx\nhit\n")]);
    let v = search(
        &mut ws,
        json!({ "query": "hit", "path": "a.txt", "maxMatches": 1, "context": 1 }),
        NoRg::default(),
    );
    assert_eq!(
        v["matches"],
        json!([{ "line": 1, "text": "hit", "match": true }, { "line": 2, "text": "hit", "match": true }])
    );
    assert_eq!((v["total"].clone(), v["more"].clone()), (json!(3), json!(1)));
}

/// `rg` that always passes its time, and the timeouts it was given.
#[derive(Clone, Default)]
struct SlowRg {
    timeouts: Rc<RefCell<Vec<Option<u32>>>>,
}

impl Programs for SlowRg {
    fn run(&mut self, _: &std::path::Path, _: &str, _: &[String], timeout_ms: Option<u32>) -> Result<RunOutput, String> {
        self.timeouts.borrow_mut().push(timeout_ms);
        Ok(RunOutput {
            timed_out: true,
            ..RunOutput::default()
        })
    }
}

#[test]
fn rg_gets_the_time_of_its_call_and_a_timeout_is_not_followed_by_files_own_search() {
    let mut ws = scoped();
    let rg = SlowRg::default();
    let (text, err) = ws.call_with("search", json!({ "query": "restart" }), rg.clone());
    assert!(err && text.contains(TIMED_OUT) && text.contains("narrow"), "{text}");
    let tool = rg.timeouts.borrow()[0].unwrap();
    assert!((90_000..=100_000).contains(&tool), "{tool}");
    let rg = SlowRg::default();
    let msg = json!({ "jsonrpc": "2.0", "id": 3, "method": "search.run", "params": { "query": "restart" } });
    let answer: Value = serde_json::from_str(&ws.send_with(&msg, rg.clone()).unwrap()).unwrap();
    assert!(answer["error"]["message"].as_str().unwrap().contains(TIMED_OUT), "{answer}");
    let handler = rg.timeouts.borrow()[0].unwrap();
    assert!((9_000..=10_000).contains(&handler), "{handler}");
    // A budget spent starts no run.
    let rg = SlowRg::default();
    assert_eq!(
        Budget::new(&mut rg.clone(), 0).run(std::path::Path::new("."), "rg", &[], None).err().as_deref(),
        Some(TIMED_OUT)
    );
    assert!(rg.timeouts.borrow().is_empty());
}

#[test]
fn a_range_read_answers_the_whole_files_version_and_line_count() {
    let body: String = (1..=5000).map(|n| format!("line {n}\n")).collect();
    let mut ws = Ws::new("range-index", &[("big.log", body.as_bytes())]);
    // Settled, so the kept index is used from the second read on.
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(ws.path("big.log"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    for _ in 0..2 {
        let (text, err) = ws.call("read", json!({ "path": "big.log", "from": 4000, "to": 4002 }));
        assert!(!err, "{text}");
        let want = format!(
            "big.log · lines 4000-4002 of 5000 · version {}\n4000\tline 4000\n4001\tline 4001\n4002\tline 4002\n",
            version_of(body.as_bytes())
        );
        assert_eq!(text, want);
    }
    let (text, _) = ws.call("read", json!({ "path": "big.log", "from": 4999, "to": 6000 }));
    assert!(text.ends_with("5000\tline 5000\n(the file ends at line 5000)\n"), "{text}");
}

#[test]
fn initialize_answers_files_own_protocol_version_whatever_was_asked() {
    let mut ws = Ws::new("init-version", &[]);
    for asked in [json!("1999-01-01"), json!("2025-06-18"), json!(null)] {
        let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": asked } });
        let answer: Value = serde_json::from_str(&ws.send_with(&msg, NoRg::default()).unwrap()).unwrap();
        assert_eq!(answer["result"]["protocolVersion"], "2025-06-18");
    }
}

#[test]
fn the_palette_never_looks_outside_the_workspace_for_the_open_file() {
    let mut ws = Ws::new("palette-outside", &[("a.txt", b"x")]);
    let params = json!({ "workspace": "dev", "query": "q", "seq": 1, "limit": 8, "context": { "route": "/w/dev/files/../outside.txt" } });
    let r = ws.handler("search.palette", params).unwrap();
    let ids: Vec<&str> = r["results"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["all"]);
}
