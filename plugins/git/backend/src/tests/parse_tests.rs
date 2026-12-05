//! The parsers, on samples of git's own output formats.

use crate::blame::{self, iso_date};
use crate::diff::{FileStat, cut_patch, parse_numstat};
use crate::history;
use crate::limits::{Limits, Whitespace};
use crate::status::{self, Change, Conflict};

#[test]
fn status_v2_branch_headers_changes_renames_conflicts_and_untracked() {
    let raw = concat!(
        "# branch.oid 4e1c2a9f00000000000000000000000000000000\0",
        "# branch.head main\0",
        "# branch.upstream origin/main\0",
        "# branch.ab +3 -1\0",
        "1 .M N... 100644 100644 100644 aaaa bbbb src/main rs.rs\0",
        "1 A. N... 000000 100644 100644 0000 cccc new.txt\0",
        "2 R. N... 100644 100644 100644 dddd dddd R100 docs/new name.md\0docs/old.md\0",
        "1 .M SC.. 160000 160000 160000 eeee eeee vendor/lib\0",
        "u UU N... 100644 100644 100644 100644 1111 2222 3333 both.rs\0",
        "? notes/todo.md\0",
    );
    let s = status::parse(raw.as_bytes());
    assert_eq!(s.oid.as_deref(), Some("4e1c2a9f00000000000000000000000000000000"));
    assert_eq!(s.branch.as_deref(), Some("main"));
    assert_eq!(s.upstream.as_deref(), Some("origin/main"));
    assert_eq!((s.ahead, s.behind), (Some(3), Some(1)));
    assert_eq!(
        s.changes,
        vec![
            Change { path: "src/main rs.rs".into(), from: None, staged: '.', unstaged: 'M', submodule: false },
            Change { path: "new.txt".into(), from: None, staged: 'A', unstaged: '.', submodule: false },
            Change { path: "docs/new name.md".into(), from: Some("docs/old.md".into()), staged: 'R', unstaged: '.', submodule: false },
            Change { path: "vendor/lib".into(), from: None, staged: '.', unstaged: 'M', submodule: true },
            Change { path: "notes/todo.md".into(), from: None, staged: '?', unstaged: '?', submodule: false },
        ]
    );
    assert_eq!(s.conflicts, vec![Conflict { path: "both.rs".into(), code: "UU".into() }]);
}

#[test]
fn status_v2_detached_and_initial() {
    let detached = status::parse(b"# branch.oid 4e1c2a9f00000000000000000000000000000000\0# branch.head (detached)\0");
    assert_eq!(detached.branch, None);
    assert!(detached.oid.is_some());
    let initial = status::parse(b"# branch.oid (initial)\0# branch.head main\0");
    assert_eq!((initial.oid, initial.branch.as_deref()), (None, Some("main")));
}

#[test]
fn log_records_with_and_without_the_trailer() {
    let raw = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678\x1fp1 p2\x1fAda\x1fada@example.com\x1f2026-11-20T10:00:00+01:00\x1fFix the restart\x1fconv-1\x1fconv-2\x1e\n\
               b1b2c3d4e5f60718293a4b5c6d7e8f9012345678\x1f\x1fBob\x1fbob@example.com\x1f2026-11-19T09:00:00+00:00\x1fFirst\x1f\x1e\n";
    let commits = history::parse(raw.as_bytes());
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0].parents, vec!["p1", "p2"]);
    assert_eq!(commits[0].subject, "Fix the restart");
    assert_eq!(commits[0].conversation.as_deref(), Some("conv-2"), "the last trailer wins");
    assert_eq!(commits[1].conversation, None);
    assert!(commits[1].parents.is_empty());
}

#[test]
fn blame_porcelain_groups_consecutive_lines_and_reads_each_commit_once() {
    let a = "1111111111111111111111111111111111111111";
    let z = "0000000000000000000000000000000000000000";
    let raw = format!(
        "{a} 1 1 2\nauthor Ada\nauthor-mail <ada@example.com>\nauthor-time 1795431681\nauthor-tz +0100\nsummary First\nfilename f\n\tone\n\
         {a} 2 2\n\ttwo\n\
         {z} 3 3 1\nauthor Not Committed Yet\nauthor-mail <not.committed.yet>\nauthor-time 1795431700\nauthor-tz +0100\nsummary Version of f from f\nfilename f\n\tthree\n\
         {a} 3 4 1\n\tfour\n"
    );
    let b = blame::parse(raw.as_bytes());
    let rows: Vec<(u32, u32, &str)> = b.rows.iter().map(|r| (r.start, r.end, r.hash.as_str())).collect();
    assert_eq!(rows, vec![(1, 2, a), (3, 3, z), (4, 4, a)]);
    assert_eq!(b.commits[a].author, "Ada");
    assert_eq!(b.commits[a].email, "ada@example.com");
    assert_eq!(b.commits[a].summary, "First");
}

#[test]
fn iso_dates_from_unix_time_and_offset() {
    assert_eq!(iso_date(0, "+0000"), "1970-01-01T00:00:00+00:00");
    assert_eq!(iso_date(1_795_431_681, "+0100"), "2026-11-23T12:01:21+01:00");
    assert_eq!(iso_date(951_782_400, "-0230"), "2000-02-28T21:30:00-02:30");
}

#[test]
fn numstat_with_a_rename_and_a_binary_file() {
    let files = parse_numstat(b"3\t1\tsrc/a.rs\0-\t-\tlogo.png\x000\t0\t\0old.md\0new.md\0");
    assert_eq!(
        files,
        vec![
            FileStat { path: "src/a.rs".into(), from: None, added: Some(3), removed: Some(1) },
            FileStat { path: "logo.png".into(), from: None, added: None, removed: None },
            FileStat { path: "new.md".into(), from: Some("old.md".into()), added: Some(0), removed: Some(0) },
        ]
    );
    assert!(files[1].binary());
}

#[test]
fn a_patch_is_cut_at_a_line_end() {
    assert_eq!(cut_patch(b"ab\ncd\n", 0, 100), ("ab\ncd\n".to_owned(), false));
    assert_eq!(cut_patch(b"ab\ncd\nef\n", 0, 7), ("ab\ncd\n".to_owned(), true));
    assert_eq!(cut_patch(b"ab\n", 5, 100), ("ab\n".to_owned(), true), "bytes the runner dropped count as a cut");
}

#[test]
fn the_defaults_are_the_manifests() {
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    let defaults: serde_json::Map<String, serde_json::Value> =
        manifest["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v["default"].clone())).collect();
    let mut limits = Limits::default();
    limits.apply(&serde_json::Value::Object(defaults));
    assert_eq!(limits, Limits::default());
}

#[test]
fn settings_change_the_limits_and_bad_values_keep_them() {
    let mut limits = Limits::default();
    limits.apply(&serde_json::json!({ "commitsListed": 900, "whitespace": "ignore-all", "maxAgentDiffKB": 2, "diffContext": 0, "timeoutReadS": 5 }));
    assert_eq!(limits.commits_listed, 500, "capped at the schema's maximum");
    assert_eq!(limits.whitespace, Whitespace::IgnoreAll);
    assert_eq!(limits.max_agent_diff_bytes, 2048);
    assert_eq!(limits.diff_context, 0);
    assert_eq!(limits.timeout_read_ms, 5000);
    limits.apply(&serde_json::json!({ "whitespace": "none", "maxDiffKB": 0, "commitsListed": "x" }));
    assert_eq!(limits.whitespace, Whitespace::IgnoreAll);
    assert_eq!(limits.max_diff_bytes, Limits::default().max_diff_bytes);
    assert_eq!(limits.commits_listed, 500);
}
