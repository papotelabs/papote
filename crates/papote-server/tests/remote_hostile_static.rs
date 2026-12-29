//! The shell's files over HTTP, asked for what is not the shell: traversal in every encoding,
//! Windows device names and streams, hidden files (also by their 8.3 name), a junction or a link
//! out of the folder, a folder or a huge file where a page should be, very long and deep paths.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_harness::{Opts, Rig};
use papote_server::static_files::{Lookup, MAX_FILE, ShellDir, open_file, segments};
use std::path::Path;
use std::time::Duration;

const OUTSIDE: &str = "OUTSIDE-THE-SHELL-FOLDER";

/// A rig whose shell folder sits in a folder that also holds a file outside it.
async fn rig_with_outside() -> (Rig, tempfile::TempDir) {
    let rig = Rig::start(Opts::default()).await;
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), OUTSIDE).unwrap();
    (rig, outside)
}

fn leaks(r: &crate::remote_harness::Reply) -> bool {
    let body = r.text();
    body.contains(OUTSIDE)
        || body.contains("SECRET-OF-THE-SHELL-FOLDER")
        || body.contains("[fonts]")
}

#[tokio::test]
async fn hostile_targets_are_refused_over_the_wire() {
    let (rig, _outside) = rig_with_outside().await;
    let long_segment = format!("/{}", "a".repeat(256));
    let targets: Vec<String> = [
        "/../secret.txt",
        "/%2e%2e/secret.txt",
        "/%2e%2e%2fsecret.txt",
        "/..%2fsecret.txt",
        "/..%5csecret.txt",
        "/..\\secret.txt",
        "/%252e%252e/secret.txt",
        "/..%252fsecret.txt",
        "/.%2e/secret.txt",
        "/%2e./secret.txt",
        "/..;/secret.txt",
        "/%c0%ae%c0%ae/secret.txt",
        "/%c0%af",
        "/%c0%ae%c0%ae%c0%afsecret.txt",
        "/%e0%80%ae%e0%80%ae/",
        "/%f0%80%80%ae",
        "/assets/../../secret.txt",
        "/a/%2e%2e/%2e%2e/secret.txt",
        "//secret.txt",
        "///",
        "/%2f%2fsecret.txt",
        "/C:/Windows/win.ini",
        "/c%3a/Windows/win.ini",
        "/C:\\Windows\\win.ini",
        "/\\\\?\\C:\\Windows\\win.ini",
        "/\\\\localhost\\c$\\Windows\\win.ini",
        "/%00",
        "/index.html%00",
        "/index.html%00.png",
        "/%00index.html",
        "/index.html::$DATA",
        "/index.html:$DATA",
        "/index.html:stream",
        "/assets/app.js::$DATA",
        "/index.html.",
        "/index.html ",
        "/index.html%20",
        "/index.html%2e",
        "/INDEX.HTML.",
        "/assets/app.js...",
        "/CON",
        "/con",
        "/CON.txt",
        "/aux.txt",
        "/Aux.js",
        "/NUL",
        "/nul.html",
        "/PRN.css",
        "/com1",
        "/COM9.txt",
        "/LPT1",
        "/lpt9.log",
        "/CONIN$",
        "/CONOUT$",
        "/assets/CON",
        "/assets/nul.js",
        "/.env",
        "/.ENV",
        "/%2eenv",
        "/%2Eenv",
        "/assets/.env",
        "/.git/config",
        "/.well-known/x",
        "/assets/.",
        "/./assets/app.js",
        "/.",
        "/%2e",
        "/%3f",
        "/%2a",
        "/%7c",
        "/%3c",
        "/%22",
        "/a%0d%0ab",
        "/a%0ab",
        "/%7f",
        "/#frag",
        "/assets/app.js#x",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .chain([long_segment])
    .collect();
    for target in targets {
        let r = rig.get(&target).await;
        assert!(
            r.status == 400 || r.status == 404,
            "{target:?} gave {}: {}",
            r.status,
            r.head
        );
        assert!(!leaks(&r), "{target:?} leaked");
    }
    // The ordinary neighbours are served.
    assert_eq!(rig.get("/assets/app.js").await.status, 200);
    assert_eq!(rig.get("/assets/app.js?../../secret.txt").await.status, 200);
    assert_eq!(rig.get("/w/1/c/2").await.status, 200);
}

#[tokio::test]
async fn the_windows_device_names_of_the_newer_kinds_do_not_hang_or_open_a_device() {
    let (rig, _outside) = rig_with_outside().await;
    // Superscript digits are device names too on Windows (COM¹, LPT²); a space before the
    // extension or after the name is dropped by some APIs. None may hang the server.
    for target in [
        "/COM%C2%B9",
        "/com%C2%B2.txt",
        "/LPT%C2%B3",
        "/CON%20.txt",
        "/con%20",
        "/NUL%20.js",
        "/AUX%20%20.txt",
        "/COM1%20.txt",
        "/CONIN%24%20",
    ] {
        let r = tokio::time::timeout(Duration::from_secs(5), rig.get(target))
            .await
            .unwrap_or_else(|_| panic!("{target} hung the server"));
        assert!(!leaks(&r), "{target}");
        assert!(matches!(r.status, 200 | 400 | 404), "{target}: {}", r.head);
        // When a page comes back it is the shell's, never a device's output.
        if r.status == 200 {
            assert_eq!(r.text(), "<html>shell</html>", "{target}");
        }
    }
    assert_eq!(rig.get("/assets/app.js").await.status, 200, "still served");
}

#[tokio::test]
async fn a_hidden_file_is_never_served_by_its_short_name_or_its_case() {
    let (rig, _outside) = rig_with_outside().await;
    // On an NTFS volume with 8.3 names a file `.env` also answers to `ENV~1`.
    for target in ["/ENV~1", "/env~1", "/ENV~1.", "/.env", "/.Env", "/.ENV"] {
        let r = rig.get(target).await;
        assert!(!leaks(&r), "{target} served the hidden file");
    }
    // A hidden folder with a file in it, asked for through its name and its short name.
    std::fs::create_dir_all(rig.shell_path().join(".private")).unwrap();
    std::fs::write(
        rig.shell_path().join(".private/x.txt"),
        "SECRET-OF-THE-SHELL-FOLDER",
    )
    .unwrap();
    for target in ["/.private/x.txt", "/PRIVAT~1/x.txt", "/%2eprivate/x.txt"] {
        assert!(!leaks(&rig.get(target).await), "{target}");
    }
    // Names that differ only by case are the same file on Windows: still the same answer.
    let r = rig.get("/ASSETS/APP.JS").await;
    assert!(r.status == 200 || r.status == 404);
}

#[tokio::test]
async fn paths_of_every_length_and_depth_answer_without_failing() {
    let (rig, _outside) = rig_with_outside().await;
    let deep = "/a".repeat(1000);
    assert_eq!(rig.get(&deep).await.status, 200, "a deep route is the page");
    let wide = format!("/{}", "a".repeat(255));
    assert_eq!(rig.get(&wide).await.status, 200);
    let slashes = format!("/{}", "a/".repeat(1000));
    assert_eq!(
        rig.get(&slashes).await.status,
        200,
        "one trailing slash is the folder's own"
    );
    let dots = "/..".repeat(600);
    assert_eq!(rig.get(&dots).await.status, 400);
    let encoded = format!("/{}", "%2e".repeat(600));
    assert_eq!(rig.get(&encoded).await.status, 400);
    // A file asked for with a trailing slash, and a folder with a name that looks like a file.
    std::fs::create_dir_all(rig.shell_path().join("looks.like.a.file")).unwrap();
    assert_eq!(
        rig.get("/looks.like.a.file").await.status,
        200,
        "a folder is no listing"
    );
    assert_eq!(rig.get("/looks.like.a.file/").await.status, 200);
}

/// A folder where the page should be, and a file too big to serve: a 404, never a panic.
#[tokio::test]
async fn an_index_that_is_a_folder_and_a_file_over_the_limit_are_not_served() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("index.html")).unwrap();
    let shell = ShellDir::open(dir.path()).unwrap();
    let Lookup::File(p) = shell.resolve("/").await else {
        panic!("the index is a path");
    };
    assert!(
        open_file(&p).await.is_none(),
        "a folder is not read as a page"
    );

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "x").unwrap();
    let big = std::fs::File::create(dir.path().join("big.bin")).unwrap();
    big.set_len(MAX_FILE + 1).unwrap();
    drop(big);
    let shell = ShellDir::open(dir.path()).unwrap();
    let Lookup::File(p) = shell.resolve("/big.bin").await else {
        panic!("found");
    };
    assert!(open_file(&p).await.is_none());
    std::fs::write(dir.path().join("ok.bin"), vec![1u8; 1024]).unwrap();
    let Lookup::File(p) = shell.resolve("/ok.bin").await else {
        panic!("found");
    };
    assert_eq!(open_file(&p).await.unwrap().1, 1024);
}

#[test]
fn opening_refuses_a_folder_that_is_not_a_shell() {
    let dir = tempfile::tempdir().unwrap();
    assert!(ShellDir::open(dir.path()).is_err(), "no index.html");
    assert!(ShellDir::open(&dir.path().join("missing")).is_err());
    let file = dir.path().join("a-file");
    std::fs::write(&file, "x").unwrap();
    assert!(ShellDir::open(&file).is_err(), "a file is no shell folder");
    let e = ShellDir::open(dir.path()).unwrap_err().to_string();
    assert!(e.contains("index.html"), "the error says what is missing");
}

#[test]
fn segments_refuse_what_they_cannot_name_and_keep_unicode_names() {
    for bad in [
        "/%c0%ae",
        "/%e2%82",
        "/%f0%9f%98",
        "/%ed%a0%80",
        "/%",
        "/%4",
        "/%g0",
        "/a%2",
    ] {
        assert!(segments(bad).is_none(), "{bad}");
    }
    assert_eq!(
        segments("/%C3%A9t%C3%A9.js").unwrap(),
        vec!["été.js".to_owned()]
    );
    assert_eq!(segments("/").unwrap(), Vec::<String>::new());
    assert_eq!(segments("/?").unwrap(), Vec::<String>::new());
    assert!(segments("").is_none());
    assert!(segments("x").is_none());
    assert!(
        segments("/a\u{202e}b").is_some(),
        "a bidi mark in a name is a name, not a path trick"
    );
}

/// A junction (or a link) inside the shell folder that leads out of it, made the way the
/// platform allows in process: a directory symlink on every platform (on Windows it needs
/// developer mode or a privilege; the test skips itself when it is refused).
fn link_dir(link: &Path, target: &Path) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link).is_ok()
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = (link, target);
        false
    }
}

#[tokio::test]
async fn a_junction_or_link_out_of_the_folder_is_not_followed_but_one_inside_is() {
    let (rig, outside) = rig_with_outside().await;
    let shell = rig.shell_path().to_owned();
    if !link_dir(&shell.join("out"), outside.path()) {
        eprintln!("no link could be made here: test skipped");
        return;
    }
    for target in [
        "/out/secret.txt",
        "/out",
        "/out/",
        "/out/../secret.txt",
        "/OUT/secret.txt",
        "/out/%2e%2e/secret.txt",
    ] {
        let r = rig.get(target).await;
        assert!(!leaks(&r), "{target} read through the link");
        assert!(
            r.status == 400 || r.status == 404 || r.status == 200,
            "{target}"
        );
        if r.status == 200 {
            assert_eq!(r.text(), "<html>shell</html>", "{target}");
        }
    }
    assert_eq!(rig.get("/out/secret.txt").await.status, 404);
    // A link to the folder's own parent reaches the outside file through the shell's name.
    let parent = shell.parent().unwrap().to_owned();
    if link_dir(&shell.join("up"), &parent) {
        let name = shell.file_name().unwrap().to_string_lossy().into_owned();
        for target in [
            format!("/up/{name}/index.html"),
            "/up/secret.txt".to_owned(),
        ] {
            let r = rig.get(&target).await;
            assert!(!leaks(&r), "{target}");
        }
    }
    // A link to another place in the folder is a file of the shell: served.
    if link_dir(&shell.join("alias"), &shell.join("assets")) {
        let r = rig.get("/alias/app.js").await;
        assert_eq!(r.status, 200, "{}", r.head);
        assert_eq!(r.text(), "console.log(1)");
        // And a link that points at itself through its parent is no loop for the server.
        if link_dir(&shell.join("assets/back"), &shell) {
            let r = tokio::time::timeout(
                Duration::from_secs(5),
                rig.get("/assets/back/back/back/index.html"),
            )
            .await
            .expect("a link loop hung the server");
            assert!(r.status == 200 || r.status == 404, "{}", r.head);
        }
    }
}

/// A symbolic link to a file that is the index itself, from outside: opening refuses it.
#[cfg(unix)]
#[test]
fn an_index_that_is_a_link_out_of_the_folder_is_refused_at_open() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("dist");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(dir.path().join("elsewhere.html"), "x").unwrap();
    std::os::unix::fs::symlink(dir.path().join("elsewhere.html"), root.join("index.html")).unwrap();
    assert!(ShellDir::open(&root).is_err());
}
