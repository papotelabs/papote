use super::*;

fn call(paths: Value) -> Result<ShowFileCall, String> {
    parse_show_file(&json!({ "paths": paths, "caption": "  The page  " }), 3)
}

#[test]
fn a_call_is_read_with_its_paths_cleaned_and_its_caption_trimmed() {
    let c = call(json!(["shots/a.png", ".\\b//c.pdf"])).unwrap();
    assert_eq!(c.caption.as_deref(), Some("The page"));
    assert_eq!(
        c.paths,
        vec![
            ("shots/a.png".to_owned(), "shots/a.png".to_owned()),
            (".\\b//c.pdf".to_owned(), "b/c.pdf".to_owned()),
        ]
    );
    let none = parse_show_file(&json!({ "paths": ["a"], "caption": "  " }), 3).unwrap();
    assert_eq!(none.caption, None);
}

#[test]
fn paths_that_leave_the_folder_or_name_nothing_are_refused_by_name() {
    for bad in [
        "/etc/passwd",
        "\\\\server\\share",
        "C:\\x.png",
        "C:x.png",
        "a/../b.png",
        "..",
        "../x.png",
        "",
        ".",
        "a/b\u{0}c",
    ] {
        let e = clean_path(bad).unwrap_err();
        assert!(e.starts_with(&format!("{bad}: ")), "{e}");
    }
    assert_eq!(clean_path("a b/c.png").unwrap(), "a b/c.png");
}

#[test]
fn the_count_and_the_caption_are_bounded() {
    assert!(call(json!([])).is_err());
    assert!(call(json!(["a", "b", "c", "d"])).is_err());
    assert!(call(json!(["a", "b", "c"])).is_ok());
    let long = "x".repeat(CAPTION_MAX + 1);
    assert!(parse_show_file(&json!({ "paths": ["a"], "caption": long }), 3).is_err());
    assert!(parse_show_file(&json!({ "paths": ["a"], "other": 1 }), 3).is_err());
    assert!(parse_show_file(&json!({ "paths": "a" }), 3).is_err());
}

#[test]
fn the_mime_of_a_file_comes_from_its_extension() {
    assert_eq!(mime_of("r.PDF"), "application/pdf");
    assert_eq!(mime_of("notes.txt"), "text/plain");
    assert_eq!(mime_of("blob"), "application/octet-stream");
    assert_eq!(mime_of(".env"), "application/octet-stream");
}
