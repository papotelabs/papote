//! Hostile input: arguments built to inject an option into git's argv, to slow a parser or to make
//! an answer huge; git's output that is malformed or not UTF-8; a git that fails, hangs or is
//! missing; and messages from the host that are not what the protocol says.

use std::time::Instant;

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::{Rig, call, handler, plugin, repo, sh, write};
use crate::host::{Host, Run, RunError, RunOutput};
use crate::paths::{clip, normalize, redact, relative_to, repo_path, revision};
use crate::plugin::GitPlugin;
use crate::status;

/// What a scripted git answers to the arguments it is run with.
type Answer = Box<dyn FnMut(&[String]) -> Result<RunOutput, RunError>>;

/// A host whose git answers what the test scripts.
struct Scripted {
    answer: Answer,
}

impl Host for Scripted {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        (self.answer)(run.args)
    }
    fn file_size(&self, _: &str) -> Option<u64> {
        None
    }
    fn exists(&self, _: &str) -> bool {
        false
    }
    fn read(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn modified(&self, _: &str) -> Option<u64> {
        None
    }
}

fn output(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> RunOutput {
    RunOutput { exit_code: code, timed_out: false, stdout: stdout.to_vec(), stderr: stderr.to_vec(), dropped: 0 }
}

fn scripted(answer: impl FnMut(&[String]) -> Result<RunOutput, RunError> + 'static) -> Rig {
    Server::new(GitPlugin::new(Box::new(Scripted { answer: Box::new(answer) })))
}

// ---- argv injection ------------------------------------------------------------------------

#[test]
fn a_revision_that_looks_like_an_option_is_refused_before_git_runs() {
    let lab = repo();
    let mut p = plugin(&lab);
    for rev in ["--output=pwned.txt", "-n1", "--upload-pack=x", "-"] {
        for tool in ["log", "show", "blame"] {
            let args = if tool == "blame" { json!({ "rev": rev, "path": "a.txt" }) } else { json!({ "rev": rev }) };
            let error = call(&mut p, tool, args).unwrap_err();
            assert!(error.contains("not a revision"), "{tool} {rev}: {error}");
        }
    }
    assert!(!lab.ws().join("pwned.txt").exists());
}

#[test]
fn a_path_that_looks_like_an_option_is_only_ever_a_path() {
    let lab = repo();
    let mut p = plugin(&lab);
    for path in ["--output=pwned.txt", "-p", "--no-index", "--exec=x"] {
        // git is told `--` first, so this is a path that does not exist, not an option.
        for tool in ["log", "diff"] {
            let answer = call(&mut p, tool, json!({ "path": path }));
            assert!(answer.is_ok(), "{tool} {path}: {answer:?}");
        }
        assert!(call(&mut p, "blame", json!({ "path": path })).is_err());
    }
    assert!(!lab.ws().join("pwned.txt").exists());
}

#[test]
fn a_search_text_that_starts_with_a_dash_is_the_pickaxe_text() {
    let lab = repo();
    let mut p = plugin(&lab);
    let log = call(&mut p, "log", json!({ "search": "--output=pwned.txt" })).unwrap();
    assert_eq!(log["commits"].as_array().unwrap().len(), 0);
    assert!(!lab.ws().join("pwned.txt").exists());
}

#[test]
fn the_pathspec_magic_of_a_path_is_taken_literally() {
    let lab = repo();
    let mut p = plugin(&lab);
    let diff = call(&mut p, "diff", json!({ "path": ":(exclude)a.txt" })).unwrap();
    assert!(diff["note"].as_str().unwrap().contains("has no change"), "{diff}");
    // `:/` would otherwise name the whole repository.
    let log = call(&mut p, "log", json!({ "path": ":/" })).unwrap();
    assert_eq!(log["commits"].as_array().unwrap().len(), 0);
}

#[test]
fn the_branch_handlers_refuse_names_git_would_read_as_something_else() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let huge = "x".repeat(2_000_000);
    let names = [
        "-x",
        "--orphan",
        "-",
        "@",
        "@{-1}",
        "a..b",
        "a b",
        "a\nb",
        "a\u{7}b",
        "a~1",
        "a^",
        "a:b",
        "a?b",
        "a*b",
        "a[b",
        "a\\b",
        "x.lock",
        "/a",
        "a/",
        "a//b",
        ".a",
        "a.",
        "refs/heads/../x",
        "",
        &huge,
    ];
    for name in names {
        let answer = handler(&mut p, "branch.create", json!({ "name": name })).unwrap();
        assert_eq!(answer["ok"], false, "{:?}: {answer}", clip(name));
        assert_eq!(answer["reason"], "invalid-name", "{:?}: {answer}", clip(name));
        assert!(answer["message"].as_str().unwrap().len() < 1000, "the message repeats a megabyte name");
        let answer = handler(&mut p, "branch.switch", json!({ "branch": name })).unwrap();
        assert_eq!(answer["ok"], false);
        assert!(answer["message"].as_str().unwrap().len() < 1000);
    }
    let branches = sh(&ws, &["branch", "--format=%(refname:short)"]);
    assert_eq!(branches.lines().collect::<Vec<_>>(), ["main"]);
}

#[test]
fn a_track_of_a_huge_ref_does_not_echo_it() {
    let lab = repo();
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.track", json!({ "ref": "o/".repeat(500_000) })).unwrap();
    assert_eq!(answer["ok"], false);
    assert!(answer["message"].as_str().unwrap().len() < 1000);
}

// ---- the path helpers ----------------------------------------------------------------------

#[test]
fn a_multibyte_path_beside_the_workspace_prefix_does_not_panic() {
    // The first four bytes of "/wsé" cut the é in two.
    assert_eq!(relative_to("/wsé", "/ws"), None);
    assert_eq!(relative_to("/ws/é", "/ws"), Some("é".to_owned()));
    assert_eq!(relative_to("C:/wsé/x", "C:/ws"), None);
    assert_eq!(relative_to("", "/ws"), None);
    assert_eq!(relative_to("/ws/a/../b", "/ws"), None);
}

#[test]
fn the_helpers_refuse_what_leaves_the_repository() {
    for path in ["../x", "a/../../x", "a\\..\\x", "/etc/passwd", "C:\\Windows", "//server/share", "a\0b", "", "  ", "./", "././"] {
        assert!(repo_path(path).is_err(), "{path:?}");
    }
    assert_eq!(repo_path("-rf").unwrap(), "-rf");
    assert!(repo_path(&"a/".repeat(100_000)).is_ok());
    for rev in ["", " ", "-x", "a b", "a\nb", "a\0b", &"x".repeat(257)] {
        assert!(revision(rev).is_err(), "{rev:?}");
    }
    assert!(revision("HEAD~2").is_ok());
    assert!(repo_path(&"é".repeat(300_000)).is_ok());
    assert!(repo_path(&format!("../{}", "é".repeat(300_000))).unwrap_err().len() < 1000);
}

#[test]
fn clip_cuts_on_a_character_boundary() {
    assert_eq!(clip("short"), "short");
    let clipped = clip(&"é".repeat(1000));
    assert_eq!(clipped.chars().count(), 201);
    assert!(clipped.ends_with('…'));
    assert_eq!(clip(&"日".repeat(200)).chars().count(), 200);
}

#[test]
fn redact_and_normalize_are_linear_on_hostile_text() {
    let started = Instant::now();
    let text = "://@".repeat(200_000);
    assert!(redact(&text).len() <= text.len());
    assert!(redact(&"://a:b@".repeat(100_000)).len() < 700_000);
    assert_eq!(normalize(&"/".repeat(100_000)), "/");
    assert!(started.elapsed().as_secs() < 5, "took {:?}", started.elapsed());
    assert_eq!(redact("fatal: https://user:pass@host/x failed"), "fatal: https://host/x failed");
}

// ---- git's output --------------------------------------------------------------------------

#[test]
fn a_status_with_garbage_entries_is_parsed_without_panicking() {
    let junk: Vec<&[u8]> = vec![
        b"",
        b"\0\0\0",
        b"1",
        b"1 M.",
        b"2 R. N... 100644 100644 100644 a b R100 new",
        b"u UU N...",
        b"? ",
        b"# branch.ab +x -y",
        b"# branch.ab",
        b"# ",
        b"1 \xff\xfe N... 1 1 1 a b c \xc3\x28",
        b"\xff\xff\xff",
    ];
    for entry in junk {
        let _ = status::parse(entry);
    }
    let parsed = status::parse(b"1 .M N... 100644 100644 100644 a b caf\xc3\xa9\xff.txt\0");
    assert_eq!(parsed.changes.len(), 1);
    assert!(parsed.changes[0].path.starts_with("caf"));
    // A rename whose original path is missing.
    let parsed = status::parse(b"2 R. N... 100644 100644 100644 aaaaaaa bbbbbbb R100 new.txt");
    assert_eq!(parsed.changes[0].from, None);
}

#[test]
fn a_status_of_many_entries_is_parsed_in_bounded_time() {
    let one = "1 .M N... 100644 100644 100644 aaaaaaa bbbbbbb f.txt\0";
    let started = Instant::now();
    let parsed = status::parse(one.repeat(200_000).as_bytes());
    assert_eq!(parsed.changes.len(), 200_000);
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn the_status_tool_caps_a_huge_listing() {
    let lab = repo();
    let ws = lab.ws();
    for n in 0..200 {
        write(&ws, &format!("f{n}.txt"), "x\n");
    }
    let mut p = plugin(&lab);
    p.plugin.limits.apply(&json!({ "maxStatusFiles": 50 }));
    let status = call(&mut p, "status", json!({})).unwrap();
    assert_eq!(status["changes"].as_array().unwrap().len(), 50);
    assert_eq!(status["truncated"], true);
}

#[test]
fn binary_and_huge_files_give_bounded_answers() {
    let lab = repo();
    let ws = lab.ws();
    std::fs::write(ws.join("bin.dat"), [0u8, 159, 146, 150, 0, 1, 2]).unwrap();
    sh(&ws, &["add", "bin.dat"]);
    sh(&ws, &["commit", "-q", "-m", "bin"]);
    std::fs::write(ws.join("bin.dat"), [0u8, 1, 2, 3, 4, 255, 254]).unwrap();
    let mut p = plugin(&lab);
    let diff = call(&mut p, "diff", json!({ "path": "bin.dat" })).unwrap();
    assert_eq!(diff["binary"], true);
    assert_eq!(diff["patch"], "");
    let changes = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(changes["unstaged"][0]["binary"], true);
    // A text file of several MB changed whole: the agent's patch is cut, the handler's read is capped.
    let big: String = (0..100_000).map(|n| format!("line {n} of a very long file\n")).collect();
    write(&ws, "big.txt", &big);
    sh(&ws, &["add", "big.txt"]);
    sh(&ws, &["commit", "-q", "-m", "big"]);
    write(&ws, "big.txt", &big.replace("line", "LINE"));
    let diff = call(&mut p, "diff", json!({ "path": "big.txt" })).unwrap();
    assert_eq!(diff["truncated"], true);
    assert!(diff["patch"].as_str().unwrap().len() <= 70 * 1024);
    let whole = call(&mut p, "diff", json!({})).unwrap();
    assert!(whole["patch"].as_str().unwrap().len() <= 70 * 1024);
    let file = handler(&mut p, "file", json!({ "path": "big.txt", "side": "unstaged" })).unwrap();
    assert!(file.to_string().len() < 4 * 1024 * 1024, "{}", file.to_string().len());
}

#[test]
fn a_file_name_with_markup_quotes_and_bidi_marks_is_data() {
    let lab = repo();
    let ws = lab.ws();
    let name = "\u{202e}&amp;'q'.txt";
    write(&ws, name, "x\n");
    let mut p = plugin(&lab);
    let changes = handler(&mut p, "changes", json!({})).unwrap();
    let rows = changes["untracked"].as_array().unwrap();
    assert!(rows.iter().any(|r| r["path"] == name), "{changes}");
}

// ---- a git that fails, hangs or is missing --------------------------------------------------

#[test]
fn a_git_that_hangs_ends_every_tool_and_handler_with_a_timeout() {
    let mut p = scripted(|_| Ok(RunOutput { exit_code: None, timed_out: true, stdout: Vec::new(), stderr: Vec::new(), dropped: 0 }));
    for tool in ["status", "diff", "log", "show"] {
        let error = call(&mut p, tool, json!({})).unwrap_err();
        assert!(error.contains("took longer") || error.contains("stopped"), "{tool}: {error}");
    }
    let changes = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(changes["state"], "timeout");
    assert_eq!(handler(&mut p, "badge", json!({})).unwrap()["text"], "");
    assert_eq!(handler(&mut p, "branches", json!({})).unwrap()["state"], "timeout");
    let write = handler(&mut p, "branch.create", json!({ "name": "x" })).unwrap();
    assert_eq!((write["ok"].as_bool(), write["reason"].as_str()), (Some(false), Some("timeout")));
}

#[test]
fn a_git_that_fails_with_a_credential_in_its_message_leaks_nothing() {
    let stderr = format!("fatal: unable to access 'https://bob:hunter2@example.com/r.git/': {}", "boom ".repeat(10_000));
    let mut p = scripted(move |_| Ok(output(Some(128), b"", stderr.as_bytes())));
    for tool in ["status", "diff", "log"] {
        let error = call(&mut p, tool, json!({})).unwrap_err();
        assert!(!error.contains("hunter2"), "{error}");
        assert!(error.len() < 4000, "{}", error.len());
    }
    let changes = handler(&mut p, "changes", json!({})).unwrap();
    assert!(!changes.to_string().contains("hunter2"));
}

#[test]
fn a_missing_or_ungranted_git_is_an_edge_state_not_a_crash() {
    for error in [RunError::ProgramMissing("git".into()), RunError::NotGranted("git".into()), RunError::Failed("spawn failed".into())] {
        let mut p = scripted(move |_| Err(error.clone()));
        let changes = handler(&mut p, "changes", json!({})).unwrap();
        assert!(changes["state"].is_string(), "{changes}");
        assert!(call(&mut p, "status", json!({})).is_err());
        let write = handler(&mut p, "branch.switch", json!({ "branch": "x" })).unwrap();
        assert_eq!(write["ok"], false);
    }
}

#[test]
fn a_git_that_answers_nonsense_is_an_error_or_an_edge_state() {
    let nonsense: Vec<Vec<u8>> = vec![Vec::new(), vec![0xff; 4096], b"true\n".to_vec(), b"false\ntrue\n\n/x\n/y\n".to_vec(), "é".repeat(100_000).into_bytes()];
    for stdout in nonsense {
        let mut p = scripted(move |_| Ok(output(Some(0), &stdout, b"")));
        for tool in ["status", "diff", "log", "show"] {
            let _ = call(&mut p, tool, json!({}));
        }
        for method in ["changes", "badge", "branches"] {
            let _ = handler(&mut p, method, json!({}));
        }
    }
}

// ---- messages from the host ----------------------------------------------------------------

fn raw(p: &mut Rig, message: &str) -> Option<Value> {
    p.handle(message).map(|text| serde_json::from_str(&text).unwrap())
}

#[test]
fn malformed_messages_get_a_json_rpc_error_not_a_panic() {
    let lab = repo();
    let mut p = plugin(&lab);
    let deep = "[".repeat(100_000);
    let messages = [
        "",
        "{",
        "null",
        "[]",
        "42",
        "\"x\"",
        "{}",
        r#"{"jsonrpc":"2.0"}"#,
        r#"{"jsonrpc":"2.0","id":1}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":5}"#,
        "\0\0",
        &deep,
    ];
    for message in messages {
        if let Some(answer) = raw(&mut p, message) {
            assert!(answer.get("error").is_some() || answer.get("result").is_some(), "{message:?}: {answer}");
        }
    }
}

#[test]
fn tool_calls_with_the_wrong_shapes_never_panic() {
    let lab = repo();
    let mut p = plugin(&lab);
    let calls = [
        json!({ "name": 5 }),
        json!({ "name": "__proto__" }),
        json!({ "name": "constructor", "arguments": {} }),
        json!({ "name": "log", "arguments": "x" }),
        json!({ "name": "log", "arguments": [] }),
        json!({ "name": "log", "arguments": { "limit": -1 } }),
        json!({ "name": "log", "arguments": { "limit": 1.5 } }),
        json!({ "name": "log", "arguments": { "limit": 1e300 } }),
        json!({ "name": "log", "arguments": { "limit": "5" } }),
        json!({ "name": "log", "arguments": { "path": 5 } }),
        json!({ "name": "log", "arguments": { "__proto__": {} } }),
        json!({ "name": "blame", "arguments": { "path": "a.txt", "start": 5, "end": 2 } }),
        json!({ "name": "blame", "arguments": { "path": "a.txt", "start": 0 } }),
        json!({ "name": "blame", "arguments": { "path": "a.txt", "start": 99_999_999_999u64 } }),
        json!({ "name": "diff", "arguments": { "against": "__proto__" } }),
        json!({ "name": "diff", "arguments": { "whitespace": "constructor" } }),
        json!({ "name": "status", "arguments": { "x": 1 } }),
    ];
    for params in calls {
        let message = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": params }).to_string();
        let answer = raw(&mut p, &message).expect("a request is answered");
        assert_eq!(answer["id"], 7, "{params}");
        assert!(answer.get("error").is_some() || answer.get("result").is_some(), "{answer}");
    }
}

#[test]
fn argument_errors_are_tool_errors() {
    let lab = repo();
    let mut p = plugin(&lab);
    for (tool, args) in [
        ("log", json!({ "limit": -1 })),
        ("log", json!({ "limit": "5" })),
        ("log", json!({ "path": 5 })),
        ("log", json!({ "__proto__": {} })),
        ("diff", json!({ "against": "__proto__" })),
        ("diff", json!({ "whitespace": "constructor" })),
        ("blame", json!({ "path": "a.txt", "start": 5, "end": 2 })),
        ("blame", json!({ "path": "a.txt", "start": 0 })),
        ("status", json!({ "x": 1 })),
    ] {
        assert!(call(&mut p, tool, args.clone()).is_err(), "{tool} {args}");
    }
}

#[test]
fn handlers_with_the_wrong_shapes_answer_without_panicking() {
    let lab = repo();
    let mut p = plugin(&lab);
    for (method, params) in [
        ("changes", json!({ "filter": 5 })),
        ("changes", json!("x")),
        ("changes", json!([1, 2])),
        ("file", json!({})),
        ("file", json!({ "path": "a.txt", "side": "__proto__" })),
        ("file", json!({ "path": "../x", "side": "staged" })),
        ("file", json!({ "path": "a.txt", "side": "staged", "from": "../../x" })),
        ("side.open", json!({ "path": "a.txt", "ref": "constructor" })),
        ("side.read", json!({ "path": "a.txt", "ref": "head", "from": -1, "to": "x" })),
        ("branch.switch", json!({ "branch": 5 })),
        ("branch.create", json!({})),
        ("branch.track", json!({ "ref": ["a"] })),
        ("compare", json!({ "base": 5, "head": "main" })),
        ("compare", json!({ "base": "__proto__", "head": "constructor" })),
        ("compare", json!("x")),
        ("compare.file", json!({ "base": "main", "head": "main", "path": "a.txt" })),
        ("compare.file", json!({ "base": [], "head": {}, "path": 5 })),
        ("side.open", json!({ "path": "a.txt", "ref": "commit", "commit": "--output=x" })),
    ] {
        let _ = handler(&mut p, method, params);
    }
    assert!(handler(&mut p, "no.such.handler", json!({})).is_err());
    assert!(handler(&mut p, "__proto__", json!({})).is_err());
    assert!(handler(&mut p, "constructor", json!({})).is_err());
}

#[test]
fn settings_of_the_wrong_type_keep_the_held_values() {
    let lab = repo();
    let mut p = plugin(&lab);
    let before = p.plugin.limits.max_status_files;
    p.plugin.limits.apply(&json!({ "maxStatusFiles": "lots", "commitsListed": -5, "maxDiffKB": 1e300, "whitespace": "__proto__", "timeoutReadS": null }));
    assert_eq!(p.plugin.limits.max_status_files, before);
    p.plugin.limits.apply(&json!("not an object"));
    p.plugin.limits.apply(&json!(null));
    assert!(call(&mut p, "status", json!({})).is_ok());
}
