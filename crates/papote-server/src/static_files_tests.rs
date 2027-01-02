use super::*;
use std::fs;

fn shell() -> (tempfile::TempDir, ShellDir) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("dist");
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join("index.html"), "<html>shell</html>").unwrap();
    fs::write(root.join("assets/app.js"), "console.log(1)").unwrap();
    fs::write(root.join(".env"), "SECRET=1").unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".git/config"), "x").unwrap();
    fs::write(dir.path().join("outside.txt"), "outside").unwrap();
    let shell = ShellDir::open(&root).unwrap();
    (dir, shell)
}

fn is_index(l: &Lookup) -> bool {
    matches!(l, Lookup::File(p) if p.file_name().is_some_and(|n| n == "index.html"))
}

#[tokio::test]
async fn serves_files_and_falls_back_to_the_index_for_pages() {
    let (_dir, shell) = shell();
    assert!(is_index(&shell.resolve("/").await));
    assert!(is_index(&shell.resolve("/?x=1").await));
    assert!(
        is_index(&shell.resolve("/w/default/c/42").await),
        "an SPA route"
    );
    assert!(
        is_index(&shell.resolve("/assets").await),
        "a folder is no listing"
    );
    assert!(is_index(&shell.resolve("/assets/").await));
    let js = shell.resolve("/assets/app.js?v=3").await;
    assert!(matches!(&js, Lookup::File(p) if p.ends_with("app.js")));
    assert_eq!(shell.resolve("/assets/missing.js").await, Lookup::NotFound);
    assert_eq!(shell.resolve("/missing.png").await, Lookup::NotFound);
}

#[tokio::test]
async fn hostile_paths_are_refused_or_not_found() {
    let (_dir, shell) = shell();
    let bad = [
        "/../outside.txt",
        "/assets/../../outside.txt",
        "/%2e%2e/outside.txt",
        "/%2E%2E/outside.txt",
        "/assets/%2e%2e/%2e%2e/outside.txt",
        "/..%2foutside.txt",
        "/%2e%2e%2foutside.txt",
        "/assets%2f..%2f..%2foutside.txt",
        "/..\\outside.txt",
        "/assets\\..\\..\\outside.txt",
        "/%5c..%5coutside.txt",
        "/C:/Windows/win.ini",
        "/C%3A/Windows/win.ini",
        "/c:\\windows\\win.ini",
        "/index.html::$DATA",
        "/assets/app.js:stream",
        "//etc/passwd",
        "/assets//app.js",
        "/%00",
        "/app.js%00.png",
        "/assets/a%ZZ.js",
        "/../%zz",
        "/.git/%zz",
        "/.env",
        "/%2eenv",
        "/.git/config",
        "/assets/.hidden",
        "/.well-known/x",
        "/./assets/app.js",
        "/assets/.",
        "/assets/app.js.",
        "/assets/app.js ",
        "/assets/app.js%20",
        "/CON",
        "/nul.txt",
        "/com1",
        "/LPT9.log",
        "/%252e%252e/outside.txt",
        "/a#b",
        "relative/path",
        "*",
        "",
    ];
    for target in bad {
        let found = shell.resolve(target).await;
        assert!(
            matches!(found, Lookup::Bad | Lookup::NotFound),
            "{target:?} gave {found:?}"
        );
        if let Lookup::File(p) = &found {
            panic!("{target:?} served {p:?}");
        }
    }
    // The outside file is never the answer.
    assert!(!matches!(
        shell.resolve("/../outside.txt").await,
        Lookup::File(_)
    ));
}

#[tokio::test]
async fn a_route_with_a_malformed_escape_gets_the_index() {
    let (_dir, shell) = shell();
    for target in ["/%zz", "/%e0%a4%a", "/w/%E0%A4%A", "/w/dev/%ZZ", "/w/%A"] {
        let found = shell.resolve(target).await;
        assert!(is_index(&found), "{target:?} gave {found:?}");
    }
}

#[test]
fn segments_refuse_a_malformed_escape() {
    for target in ["/%zz", "/%e0%a4%a", "/%ff", "/w/%E0%A4%A"] {
        assert!(segments(target).is_none(), "{target}");
    }
}

#[tokio::test]
async fn an_asset_with_a_malformed_escape_stays_bad() {
    let (_dir, shell) = shell();
    // Escapes that decode to bytes that are not UTF-8 (an overlong `/`) are no mistyped address.
    for target in [
        "/assets/a%ZZ.js",
        "/../%zz",
        "/.git/%zz",
        "/%ff",
        "/%c0%af",
        "/w/%c0%ae%c0%ae",
    ] {
        assert_eq!(shell.resolve(target).await, Lookup::Bad, "{target}");
    }
}

#[tokio::test]
async fn an_absolute_path_is_not_a_root() {
    let (dir, shell) = shell();
    let outside = dir.path().join("outside.txt");
    let target = format!("/{}", outside.display()).replace('\\', "/");
    let found = shell.resolve(&target).await;
    assert!(
        !matches!(&found, Lookup::File(p) if p.ends_with("outside.txt")),
        "{found:?}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_leaving_the_folder_is_not_followed() {
    let (dir, shell) = shell();
    let root = dir.path().join("dist");
    std::os::unix::fs::symlink(dir.path().join("outside.txt"), root.join("link.txt")).unwrap();
    std::os::unix::fs::symlink(dir.path(), root.join("up")).unwrap();
    std::os::unix::fs::symlink(root.join(".env"), root.join("env.txt")).unwrap();
    for target in ["/link.txt", "/up/outside.txt", "/env.txt"] {
        assert_eq!(shell.resolve(target).await, Lookup::NotFound, "{target}");
    }
    std::os::unix::fs::symlink(root.join("assets/app.js"), root.join("inside.js")).unwrap();
    assert!(matches!(shell.resolve("/inside.js").await, Lookup::File(_)));
}

#[test]
fn opening_needs_a_folder_with_an_index() {
    let dir = tempfile::tempdir().unwrap();
    assert!(ShellDir::open(&dir.path().join("nope")).is_err());
    let e = ShellDir::open(dir.path()).unwrap_err();
    assert!(e.to_string().contains("index.html"), "{e}");
}

#[tokio::test]
async fn reads_a_file_and_gives_content_types() {
    let (_dir, shell) = shell();
    let Lookup::File(p) = shell.resolve("/assets/app.js").await else {
        panic!("not found");
    };
    let (mut file, len) = open_file(&p).await.unwrap();
    assert_eq!(len, 14);
    let mut text = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut file, &mut text)
        .await
        .unwrap();
    assert_eq!(text, b"console.log(1)");
    assert!(open_file(&p.with_file_name("gone.js")).await.is_none());
    for (name, expected) in [
        ("a.html", "text/html; charset=utf-8"),
        ("a.JS", "text/javascript; charset=utf-8"),
        ("a.mjs", "text/javascript; charset=utf-8"),
        ("a.css", "text/css; charset=utf-8"),
        ("a.json", "application/json"),
        ("a.svg", "image/svg+xml"),
        ("a.png", "image/png"),
        ("a.woff2", "font/woff2"),
        ("a.wasm", "application/wasm"),
        ("a.unknown", "application/octet-stream"),
        ("noext", "application/octet-stream"),
    ] {
        assert_eq!(content_type(Path::new(name)), expected, "{name}");
    }
}

#[test]
fn segments_decode_once_and_keep_unicode() {
    assert_eq!(segments("/a/b%20c/d").unwrap(), ["a", "b c", "d"]);
    assert_eq!(segments("/caf%C3%A9").unwrap(), ["café"]);
    assert_eq!(segments("/").unwrap(), Vec::<String>::new());
    assert!(segments("/%25").is_none(), "a literal percent is refused");
}
