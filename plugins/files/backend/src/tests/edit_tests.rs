use super::Ws;
use std::path::Path;

fn exists(p: &Path) -> bool {
    p.exists()
}

use crate::trash::{RestoreError, Trash};
use crate::workspace::version_of;
use serde_json::{Value, json};

const SRC: &str = "fn main() {\n    a();\n    b();\n}\n";

#[test]
fn edits_by_exact_text_without_a_version_and_answers_the_new_one() {
    let mut ws = Ws::new("edit-old", &[("m.rs", SRC.as_bytes())]);
    let v = ws.ok_json("edit", json!({ "path": "m.rs", "old": "    b();\n", "new": "    b();\n    c();\n    d();\n" }));
    assert_eq!(ws.file("m.rs"), "fn main() {\n    a();\n    b();\n    c();\n    d();\n}\n");
    assert_eq!(
        v,
        json!({ "path": "m.rs", "replaced": "3", "now": "3-5", "added": 3, "removed": 1,
        "version": version_of(ws.file("m.rs").as_bytes()) })
    );
}

#[test]
fn an_exact_text_found_twice_or_never_changes_nothing() {
    let src = "x\ny\nx\n";
    let mut ws = Ws::new("edit-twice", &[("a.txt", src.as_bytes())]);
    let err = ws.err("edit", json!({ "path": "a.txt", "old": "x", "new": "z" }));
    assert_eq!(
        err,
        "The text to replace appears 2 times (lines 1 and 3). Nothing was changed: give more context, or a line range."
    );
    assert_eq!(
        ws.err("edit", json!({ "path": "a.txt", "old": "q", "new": "z" })),
        "text not found; nothing was changed"
    );
    assert_eq!(ws.file("a.txt"), src);
}

#[test]
fn edits_by_lines_with_the_version_of_the_read() {
    let mut ws = Ws::new("edit-lines", &[("m.rs", SRC.as_bytes())]);
    let version = ws.version("m.rs");
    let v = ws.ok_json("edit", json!({ "path": "m.rs", "lines": "2-3", "new": "    z();", "version": version }));
    assert_eq!(ws.file("m.rs"), "fn main() {\n    z();\n}\n");
    assert_eq!(v["replaced"], "2-3");
    assert_eq!(v["now"], "2");
    assert_eq!((v["added"].as_u64(), v["removed"].as_u64()), (Some(1), Some(2)));
    // Its answer's version is good for the next edit; the old one is not.
    let next = v["version"].as_str().unwrap().to_owned();
    let v = ws.ok_json("edit", json!({ "path": "m.rs", "lines": "2", "new": "", "version": next }));
    assert_eq!(ws.file("m.rs"), "fn main() {\n}\n");
    assert_eq!(v["now"], Value::Null);
    let err = ws.err("edit", json!({ "path": "m.rs", "lines": "1", "new": "x", "version": version }));
    assert_eq!(err, "m.rs changed since your read; nothing was changed: read it again");
}

#[test]
fn decision_16_two_agents_on_one_file() {
    let mut ws = Ws::new("edit-two", &[("m.rs", SRC.as_bytes())]);
    let a = ws.version("m.rs"); // agent A reads
    let b = ws.version("m.rs"); // agent B reads
    ws.ok_json("edit", json!({ "path": "m.rs", "lines": "2", "new": "    b_was_here();", "version": b }));
    let before = ws.file("m.rs");
    let err = ws.err("edit", json!({ "path": "m.rs", "lines": "2", "new": "    a_was_here();", "version": a }));
    assert!(err.contains("changed since your read; nothing was changed: read it again"), "{err}");
    assert_eq!(ws.file("m.rs"), before);
    // A write over it with A's stale version is refused too, and with none.
    let err = ws.err("write", json!({ "path": "m.rs", "content": "gone", "version": a }));
    assert!(err.contains("changed since your read"), "{err}");
    let err = ws.err("write", json!({ "path": "m.rs", "content": "gone" }));
    assert!(err.contains("needs the version"), "{err}");
    assert_eq!(ws.file("m.rs"), before);
    // A change made by another program counts the same: the hash, not the time.
    std::fs::write(ws.path("m.rs"), "changed by a command\n").unwrap();
    let fresh = ws.version("m.rs");
    let err = ws.err("edit", json!({ "path": "m.rs", "lines": "1", "new": "x", "version": a }));
    assert!(err.contains("changed since your read"), "{err}");
    // Touched without a change: still the same version.
    std::fs::write(ws.path("m.rs"), "changed by a command\n").unwrap();
    ws.ok_json("edit", json!({ "path": "m.rs", "lines": "1", "new": "x", "version": fresh }));
}

#[test]
fn a_lines_edit_needs_a_version_and_a_range_in_the_file() {
    let mut ws = Ws::new("edit-needs", &[("m.rs", SRC.as_bytes())]);
    let err = ws.err("edit", json!({ "path": "m.rs", "lines": "1", "new": "x" }));
    assert!(err.contains("needs the version") && err.ends_with("read it again"), "{err}");
    let version = ws.version("m.rs");
    let err = ws.err("edit", json!({ "path": "m.rs", "lines": "4-9", "new": "x", "version": version }));
    assert_eq!(err, "range outside the file: it has 4 lines; nothing was changed");
    assert!(
        ws.err("edit", json!({ "path": "m.rs", "lines": "3-2", "new": "x", "version": version }))
            .contains("give a range")
    );
    assert!(
        ws.err("edit", json!({ "path": "m.rs", "old": "a", "lines": "1", "new": "x" }))
            .contains("not both")
    );
    assert!(
        ws.err("edit", json!({ "path": "new.rs", "old": "a", "new": "x" }))
            .contains("files.write creates one")
    );
    assert_eq!(ws.file("m.rs"), SRC);
}

#[test]
fn keeps_crlf_bom_and_the_other_lines_byte_for_byte() {
    let src = "\u{feff}one\r\ntwo\r\nthree\nfour";
    let mut ws = Ws::new("edit-eol", &[("w.txt", src.as_bytes())]);
    // `\n` from the agent matches the file's `\r\n`.
    ws.ok_json("edit", json!({ "path": "w.txt", "old": "one\ntwo", "new": "1\n2" }));
    assert_eq!(ws.file("w.txt"), "\u{feff}1\r\n2\r\nthree\nfour");
    let version = ws.version("w.txt");
    ws.ok_json("edit", json!({ "path": "w.txt", "lines": "4", "new": "4\n5", "version": version }));
    assert_eq!(ws.file("w.txt"), "\u{feff}1\r\n2\r\nthree\n4\r\n5");
}

#[test]
fn refuses_binary_non_utf8_and_files_over_the_editor_limit() {
    let big = vec![b'a'; 10 * 1024 * 1024 + 1];
    let mut ws = Ws::new("edit-refuse", &[("b.bin", b"a\0b"), ("l.txt", b"caf\xe9"), ("big.txt", &big)]);
    assert!(ws.err("edit", json!({ "path": "b.bin", "old": "a", "new": "b" })).contains("binary"));
    assert!(ws.err("edit", json!({ "path": "l.txt", "old": "caf", "new": "b" })).contains("not UTF-8"));
    assert!(
        ws.err("edit", json!({ "path": "big.txt", "old": "a", "new": "b" }))
            .contains("over maxOpenMB 10")
    );
    assert_eq!(std::fs::read(ws.path("l.txt")).unwrap(), b"caf\xe9");
}

#[test]
fn writes_a_new_file_and_its_folder_without_a_version() {
    let mut ws = Ws::new("write-new", &[]);
    let v = ws.ok_json("write", json!({ "path": "tests/deep/t.rs", "content": "a\nb\n" }));
    assert_eq!(
        v,
        json!({ "path": "tests/deep/t.rs", "created": true, "lines": 2, "version": version_of(b"a\nb\n") })
    );
    assert_eq!(ws.file("tests/deep/t.rs"), "a\nb\n");
    // Created meanwhile by someone else: the next "create" is refused, not an overwrite.
    let err = ws.err("write", json!({ "path": "tests/deep/t.rs", "content": "mine" }));
    assert!(err.contains("exists") && err.contains("nothing was changed"), "{err}");
    // A version for a file that was deleted since.
    let err = ws.err("write", json!({ "path": "gone.rs", "content": "x", "version": "abcdefabcdef" }));
    assert!(err.contains("deleted since your read"), "{err}");
    assert!(!exists(&ws.path("gone.rs")));
    assert!(ws.err("write", json!({ "path": "../x", "content": "x" })).contains("outside the workspace"));
    assert!(ws.err("write", json!({ "path": "tests", "content": "x" })).contains("is a folder"));
}

#[test]
fn replaces_an_existing_file_with_the_version_keeping_its_line_ending() {
    let mut ws = Ws::new("write-replace", &[("c.txt", b"a\r\nb\r\n")]);
    let version = ws.version("c.txt");
    let v = ws.ok_json("write", json!({ "path": "c.txt", "content": "x\ny\nz\n", "version": version }));
    assert_eq!(ws.file("c.txt"), "x\r\ny\r\nz\r\n");
    assert_eq!(v["replaced"], true);
    assert_eq!(v["lines"], 3);
    assert_eq!(v["version"], version_of(b"x\r\ny\r\nz\r\n"));
}

/// A trash that removes what it is given (natively the guest path is the host path), as the
/// system trash does, and answers a token.
struct RemovingTrash;

impl Trash for RemovingTrash {
    fn trash(&mut self, guest: &str) -> Result<Option<String>, String> {
        std::fs::remove_file(guest).map_err(|e| e.to_string())?;
        Ok(Some("tok".into()))
    }

    fn restore(&mut self, _: &str) -> Result<(), RestoreError> {
        Err(RestoreError::Gone)
    }
}

/// A workspace whose deletes go to [`RemovingTrash`].
fn trashing(name: &str, files: &[(&str, &[u8])]) -> Ws {
    let mut ws = Ws::new(name, files);
    ws.server.plugin.trash = Box::new(RemovingTrash);
    ws
}

#[test]
fn deletes_one_file_to_the_trash_and_says_what() {
    let mut ws = trashing("delete-one", &[("t/trace.ts", b"x\n"), ("keep.txt", b"k\n")]);
    let v = ws.ok_json("delete", json!({ "path": "t/trace.ts" }));
    assert_eq!(v["path"], "t/trace.ts");
    assert_eq!(v["deleted"], true);
    assert_eq!((v["trash"].as_bool(), v["undo"].as_bool()), (Some(true), Some(true)));
    // The Files tab is told, with the token for its Undo.
    let notes = ws.notes();
    assert!(
        notes.iter().any(|n| n.to_string().contains("trashed") && n.to_string().contains("tok")),
        "{notes:?}"
    );
    // The token is remembered: file.restore asks the host for it.
    assert_eq!(
        ws.handler("file.restore", json!({ "token": "tok" })).unwrap_err(),
        "that delete can no longer be undone"
    );
    assert!(!exists(&ws.path("t/trace.ts")));
    assert!(exists(&ws.path("keep.txt")));
    assert!(ws.err("delete", json!({ "path": "t/trace.ts" })).contains("not found"));
}

#[test]
fn delete_is_refused_for_a_folder_the_workspace_and_outside_paths() {
    let mut ws = trashing("delete-refused", &[("d/a.txt", b"a\n")]);
    assert!(ws.err("delete", json!({ "path": "d" })).contains("is a folder"));
    assert!(ws.err("delete", json!({ "path": "" })).contains("workspace folder"));
    assert!(ws.err("delete", json!({ "path": "../x" })).contains("outside the workspace"));
    assert!(ws.err("delete", json!({ "path": "/etc/x" })).contains("outside the workspace"));
    assert!(exists(&ws.path("d/a.txt")));
}

#[test]
fn delete_with_a_stale_version_changes_nothing() {
    let mut ws = trashing("delete-stale", &[("m.rs", SRC.as_bytes())]);
    let old = ws.version("m.rs");
    std::fs::write(ws.path("m.rs"), "changed\n").unwrap();
    let err = ws.err("delete", json!({ "path": "m.rs", "version": old }));
    assert!(err.contains("changed since your read"), "{err}");
    assert!(exists(&ws.path("m.rs")));
    let fresh = ws.version("m.rs");
    ws.ok_json("delete", json!({ "path": "m.rs", "version": fresh }));
    assert!(!exists(&ws.path("m.rs")));
}

#[test]
fn without_a_trash_the_agent_deletes_nothing() {
    let mut ws = Ws::new("delete-no-trash", &[("a.txt", b"a\n")]);
    let err = ws.err("delete", json!({ "path": "a.txt" }));
    assert!(err.contains("nothing was deleted"), "{err}");
    assert!(exists(&ws.path("a.txt")));
}

#[cfg(unix)]
#[test]
fn delete_never_follows_a_link() {
    let mut ws = trashing("delete-link", &[("a.txt", b"a\n")]);
    let outside = super::temp_dir("delete-link-outside");
    std::fs::write(outside.join("secret.txt"), "s").unwrap();
    std::os::unix::fs::symlink(&outside, ws.path("out")).unwrap();
    std::os::unix::fs::symlink(ws.path("a.txt"), ws.path("l.txt")).unwrap();
    let err = ws.err("delete", json!({ "path": "out/secret.txt" }));
    assert!(err.contains("goes through a link"), "{err}");
    assert!(exists(&outside.join("secret.txt")));
    // A link at the end is removed itself, not what it points to.
    ws.ok_json("delete", json!({ "path": "l.txt" }));
    assert!(!exists(&ws.path("l.txt")) && exists(&ws.path("a.txt")));
}

const GIT_REFUSED: &str = ".git is Git's own folder: Files does not change it";

/// `.git/config` can name a program Git runs outside the sandbox: no tool changes anything in
/// `.git`, `edit` (which does not ask) included, whatever the path's spelling.
#[test]
fn no_tool_changes_what_is_in_git() {
    let config = "[core]\n\tbare = false\n";
    let mut ws = Ws::new(
        "edit-git",
        &[(".git/config", config.as_bytes()), ("sub/.git", b"gitdir: ../x\n"), ("a.txt", b"a")],
    );
    let version = ws.version(".git/config");
    let spellings = [
        ".git/config",
        "./.git/config",
        "sub/../.git/config",
        ".GIT/config",
        ".git./config",
        "GIT~1/config",
        "sub/.git",
        ".git\\config",
        ".git::$INDEX_ALLOCATION/config",
        ".git:stream",
        ".git.:x/config",
        ".git ::$INDEX_ALLOCATION",
    ];
    for path in spellings {
        let err = ws.err("edit", json!({ "path": path, "old": "[core]", "new": "[core]\n\tfsmonitor = x" }));
        assert_eq!(err, GIT_REFUSED, "edit {path}");
        let err = ws.err("edit", json!({ "path": path, "lines": "1", "new": "x", "version": version }));
        assert_eq!(err, GIT_REFUSED, "edit by lines {path}");
        let err = ws.err("write", json!({ "path": path, "content": "x", "version": version }));
        assert_eq!(err, GIT_REFUSED, "write over {path}");
        let err = ws.err("delete", json!({ "path": path }));
        assert_eq!(err, GIT_REFUSED, "delete {path}");
    }
    // A new file in `.git` is refused too, and no folder is made for it.
    assert_eq!(ws.err("write", json!({ "path": ".git/hooks/pre-commit", "content": "x" })), GIT_REFUSED);
    assert!(!exists(&ws.path(".git/hooks")));
    assert_eq!(ws.file(".git/config"), config);
    assert_eq!(ws.file("sub/.git"), "gitdir: ../x\n");
    // The Explorer's rename refuses to move something out of `.git` too.
    assert_eq!(
        ws.handler("file.rename", json!({ "from": ".git/config", "to": "c.txt" })).unwrap_err(),
        GIT_REFUSED
    );
    assert!(exists(&ws.path(".git/config")) && !exists(&ws.path("c.txt")));
}

/// Files that only look like Git's own are edited as any: `.gitignore`, `.github/…`, `a.git`.
#[test]
fn files_named_like_git_are_not_refused() {
    let mut ws = Ws::new("edit-gitlike", &[(".gitignore", b"x\n"), (".github/ci.yml", b"a\n"), ("a.git", b"b\n")]);
    ws.ok_json("edit", json!({ "path": ".gitignore", "old": "x", "new": "y" }));
    ws.ok_json("edit", json!({ "path": ".github/ci.yml", "old": "a", "new": "b" }));
    ws.ok_json("edit", json!({ "path": "a.git", "old": "b", "new": "c" }));
    assert_eq!(ws.file(".gitignore"), "y\n");
}
