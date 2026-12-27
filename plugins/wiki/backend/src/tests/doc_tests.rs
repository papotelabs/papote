//! `doc.rs`: a page's and the sources' limits are settings, and a rename keeps a link's heading.

use crate::doc::*;

fn new(details: DocDetails) -> Result<Doc, InvalidDoc> {
    Doc::try_new(DocId::new("f1"), details, Limits::default())
}

fn details(name: &str, description: &str) -> DocDetails {
    DocDetails {
        name: name.to_owned(),
        description: description.to_owned(),
        dir: String::new(),
        sources: Vec::new(),
        documentation: String::new(),
    }
}

fn file(path: &str) -> Source {
    Source::File { path: path.to_owned() }
}

fn url(url: &str, title: &str) -> Source {
    Source::Url {
        url: url.to_owned(),
        title: title.to_owned(),
    }
}

fn text(text: &str) -> Source {
    Source::Text { text: text.to_owned() }
}

fn with_sources(sources: Vec<Source>) -> DocDetails {
    DocDetails {
        sources,
        ..details("Git tab", "")
    }
}

fn with_files(files: &[&str]) -> DocDetails {
    with_sources(files.iter().map(|path| file(path)).collect())
}

fn refusal(sources: Vec<Source>) -> String {
    new(with_sources(sources)).expect_err("refused").to_string()
}

#[test]
fn a_doc_keeps_its_id_and_trimmed_details() {
    let doc = new(details("  Git tab ", "\n Shows the branch. ")).expect("valid");

    assert_eq!(doc.id(), &DocId::new("f1"));
    assert_eq!(doc.name(), "Git tab");
    assert_eq!(doc.description(), "Shows the branch.");
}

#[test]
fn a_doc_may_have_no_description() {
    assert_eq!(new(details("Git tab", "")).expect("valid").description(), "");
}

#[test]
fn a_blank_name_is_rejected() {
    assert_eq!(new(details("  ", "x")).expect_err("blank"), InvalidDoc::EmptyName);
    assert_eq!(InvalidDoc::EmptyName.to_string(), "doc name must not be empty");
}

#[test]
fn a_name_or_description_over_its_limit_is_rejected_by_field() {
    let name = new(details(&"n".repeat(Doc::MAX_NAME_LENGTH + 1), "")).expect_err("name too long");
    let description = new(details("ok", &"d".repeat(Doc::MAX_DESCRIPTION_LENGTH + 1))).expect_err("description too long");

    assert_eq!(name.to_string(), "a doc's name must be at most 200 characters");
    assert_eq!(description.to_string(), "a doc's description must be at most 10000 characters");
}

#[test]
fn the_limits_count_characters_not_bytes() {
    new(details(&"é".repeat(Doc::MAX_NAME_LENGTH), "")).expect("200 characters");
}

#[test]
fn files_are_normalised_and_kept_once_in_order() {
    let doc = new(with_files(&[
        "crates\\server\\src\\git.rs",
        "./web//src/features/git/GitPage.tsx",
        " crates/server/src/git.rs ",
    ]))
    .expect("valid paths");

    assert_eq!(doc.sources(), [file("crates/server/src/git.rs"), file("web/src/features/git/GitPage.tsx")]);
}

/// A file outside the workspace is not the page's to list.
#[test]
fn files_outside_the_project_are_rejected_naming_the_source() {
    for path in ["/etc/passwd", "C:\\Windows\\win.ini", "c:/x", "../secret", "src/../../x", " ", "./"] {
        let message = refusal(vec![file("ok.rs"), file(path)]);

        assert_eq!(
            message,
            format!("source 2 (file {path:?}) is not valid: a file must be a path inside the project, like src/main.rs")
        );
    }
}

#[test]
fn the_three_kinds_are_kept_trimmed_in_order_and_once() {
    let doc = new(with_sources(vec![
        url(" https://example.com/spec ", " The spec "),
        text("  Must work offline.\n"),
        file("./a.rs"),
        url("https://example.com/spec", "The spec"),
        text("Must work offline."),
        file("a.rs"),
        url("HTTP://Example.com", ""),
    ]))
    .expect("valid");

    assert_eq!(
        doc.sources(),
        [
            url("https://example.com/spec", "The spec"),
            text("Must work offline."),
            file("a.rs"),
            url("HTTP://Example.com", "")
        ]
    );
}

#[test]
fn a_url_must_be_http_or_https_with_a_host() {
    for bad in [
        "ftp://example.com",
        "example.com",
        "https://",
        "javascript:alert(1)",
        "https://exa mple.com",
        "https:///path",
        "",
    ] {
        let message = refusal(vec![url(bad, "")]);

        assert!(
            message.starts_with("source 1 (url ") && message.ends_with("must start with http:// or https:// and name a host"),
            "{bad}: {message}"
        );
    }
}

#[test]
fn a_url_and_its_title_have_limits() {
    let long_url = format!("https://example.com/{}", "a".repeat(Doc::MAX_URL_LENGTH));
    let long_title = "t".repeat(Doc::MAX_SOURCE_TITLE_LENGTH + 1);

    assert!(refusal(vec![url(&long_url, "")]).ends_with("a URL must be at most 2000 characters"));
    assert!(refusal(vec![url("https://example.com", &long_title)]).ends_with("a title must be at most 200 characters"));
}

#[test]
fn a_text_must_be_filled_and_within_its_limit() {
    let long = "x".repeat(Doc::MAX_SOURCE_TEXT_LENGTH + 1);
    let fits = "é".repeat(Doc::MAX_SOURCE_TEXT_LENGTH);

    assert_eq!(
        refusal(vec![text("  \n ")]),
        "source 1 (text \"  \\n \") is not valid: a text must not be empty"
    );
    assert_eq!(
        refusal(vec![file("a.rs"), text(&long)]),
        format!("source 2 (text \"{}\"…) is not valid: a text must be at most 4000 characters", "x".repeat(40))
    );
    new(with_sources(vec![text(&fits)])).expect("4000 characters");
}

#[test]
fn too_many_sources_are_rejected() {
    let sources: Vec<Source> = (0..=Doc::MAX_SOURCES).map(|n| file(&format!("src/{n}.rs"))).collect();

    assert_eq!(refusal(sources), "a doc may list at most 500 sources");
}

#[test]
fn a_source_is_stored_tagged_by_its_kind() {
    let stored = serde_json::to_value([
        file("a.rs"),
        url("https://example.com", "Example"),
        url("https://example.com", ""),
        text("Note"),
    ])
    .expect("serialisable");

    assert_eq!(
        stored,
        serde_json::json!([
            { "kind": "file", "path": "a.rs" },
            { "kind": "url", "url": "https://example.com", "title": "Example" },
            { "kind": "url", "url": "https://example.com" },
            { "kind": "text", "text": "Note" },
        ])
    );
    let read: Vec<Source> = serde_json::from_value(stored).expect("readable");
    assert_eq!(read[2], url("https://example.com", ""));
}

#[test]
fn documentation_is_kept_trimmed_and_bounded() {
    let doc = new(DocDetails {
        documentation: "\n# Git tab\n\n```mermaid\nclassDiagram\n```\n".to_owned(),
        ..details("Git tab", "")
    })
    .expect("valid");
    let too_long = new(DocDetails {
        documentation: "d".repeat(Doc::MAX_DOCUMENTATION_LENGTH + 1),
        ..details("Git tab", "")
    })
    .expect_err("too long");

    assert_eq!(doc.documentation(), "# Git tab\n\n```mermaid\nclassDiagram\n```");
    assert_eq!(too_long.to_string(), "a doc's documentation must be at most 200000 characters");
}

#[test]
fn a_doc_gives_back_the_details_it_was_made_from() {
    let doc = new(DocDetails {
        documentation: "doc".to_owned(),
        ..with_files(&["a.rs"])
    })
    .expect("valid");

    assert_eq!(
        doc.details(),
        DocDetails {
            name: "Git tab".to_owned(),
            description: String::new(),
            dir: String::new(),
            sources: vec![file("a.rs")],
            documentation: "doc".to_owned()
        }
    );
}

#[test]
fn a_folder_is_normalised_and_may_be_empty() {
    let filed = |dir: &str| {
        new(DocDetails {
            dir: dir.to_owned(),
            ..details("Git tab", "")
        })
    };

    assert_eq!(filed("").expect("top level").dir(), "");
    assert_eq!(filed("backend\\api\\").expect("valid").dir(), "backend/api");
    assert_eq!(filed("./Server / Routes//").expect("valid").dir(), "Server/Routes");
}

/// A folder is a name to file docs under; `..` names no folder in particular.
#[test]
fn a_folder_that_climbs_is_rejected() {
    let error = new(DocDetails {
        dir: "backend/../api".to_owned(),
        ..details("Git tab", "")
    })
    .expect_err("climbs");

    assert_eq!(
        error,
        InvalidDoc::InvalidDir {
            dir: "backend/../api".to_owned()
        }
    );
    assert_eq!(
        error.to_string(),
        "a doc's folder must be a relative path like backend/api, without .., a drive (C:) or a leading / or \\, got \"backend/../api\""
    );
}

/// An absolute path, a drive or a UNC path is a place on disk, not a folder.
#[test]
fn an_absolute_folder_is_rejected() {
    for dir in [
        "C:\\Windows\\Temp\\qaesc",
        "C:",
        "c:/x",
        "/abs",
        "\\abs",
        "\\\\server\\share",
        "//server/share",
        " / ",
        "\\backend\\api",
        // A drive behind segments that are dropped once normalised.
        "./C:/x",
        ".\\c:\\x",
        " . / C:/x",
    ] {
        let error = new(DocDetails {
            dir: dir.to_owned(),
            ..details("Git tab", "")
        })
        .expect_err(dir);
        assert_eq!(error, InvalidDoc::InvalidDir { dir: dir.to_owned() });
        assert!(error.to_string().contains("a drive (C:)"), "{error}");
    }
}

/// An entry stored while drives were accepted is read under a safe label, never refused.
#[test]
fn a_folder_stored_with_a_drive_is_migrated_and_others_are_left_alone() {
    use crate::doc::migrated_dir;

    assert_eq!(migrated_dir("C:/x").as_deref(), Some("C/x"));
    assert_eq!(migrated_dir("./c:\\x\\y").as_deref(), Some("c/x/y"));
    assert_eq!(migrated_dir("/abs").as_deref(), Some("abs"));
    assert_eq!(migrated_dir("backend/api"), None, "valid as it is");
    assert_eq!(migrated_dir("a/../b"), None, "climbing is still refused");
}

#[test]
fn a_name_over_the_limit_is_rejected_with_it() {
    let error = new(details(&"a".repeat(Doc::MAX_NAME_LENGTH + 1), "")).expect_err("too long");
    assert_eq!(error.to_string(), "a doc's name must be at most 200 characters");
    assert!(new(details(&"a".repeat(Doc::MAX_NAME_LENGTH), "")).is_ok());
}

#[test]
fn the_page_and_sources_limits_are_the_settings_given() {
    let small = Limits { page_chars: 10, sources: 1 };

    let long = Doc::try_new(
        DocId::new("f1"),
        DocDetails {
            documentation: "x".repeat(11),
            ..details("Git tab", "")
        },
        small,
    );
    let many = Doc::try_new(DocId::new("f1"), with_files(&["a.rs", "b.rs"]), small);
    let read = Doc::try_new(
        DocId::new("f1"),
        DocDetails {
            documentation: "x".repeat(300_000),
            ..with_files(&["a.rs", "b.rs"])
        },
        Limits::READ,
    );

    assert_eq!(long.expect_err("too long").to_string(), "a doc's documentation must be at most 10 characters");
    assert_eq!(many.expect_err("too many").to_string(), "a doc may list at most 1 sources");
    assert!(read.is_ok(), "a read is never refused for its size");
}

#[test]
fn limits_allow_what_a_doc_already_holds() {
    let doc = Doc::try_new(
        DocId::new("f1"),
        DocDetails {
            documentation: "x".repeat(20),
            ..with_files(&["a.rs", "b.rs"])
        },
        Limits::READ,
    )
    .expect("read");

    let allowed = Limits { page_chars: 10, sources: 1 }.allowing(&doc);

    assert_eq!(allowed, Limits { page_chars: 20, sources: 2 });
}

#[test]
fn a_link_to_the_renamed_doc_follows_it() {
    assert_eq!(relink("See [[Git tab]] for more.", "Git tab", "Git page"), "See [[Git page]] for more.");
}

/// A link matches as the Wiki tab resolves it, so every link that led to the doc still does.
#[test]
fn links_match_ignoring_case_and_inner_spaces() {
    assert_eq!(
        relink("[[git TAB]], [[ Git tab ]] and [[Git tab]]", " Git tab", "Git page"),
        "[[Git page]], [[Git page]] and [[Git page]]"
    );
}

#[test]
fn links_to_other_docs_are_left_alone() {
    let page = "[[Git tab extra]], [[Docs tab]], [[Git]], [Git tab], [[Git tab]";

    assert_eq!(relink(page, "Git tab", "Git page"), page);
}

/// Decided 5: a link to a heading of the page follows it too.
#[test]
fn a_heading_link_follows_the_rename_and_keeps_its_heading() {
    assert_eq!(
        relink(
            "[[Git tab#Setup]], [[ git tab #the-branch]], [[Git tab|the tab]], [[Git tabs#x]]",
            "Git tab",
            "Git page"
        ),
        "[[Git page#Setup]], [[Git page#the-branch]], [[Git page|the tab]], [[Git tabs#x]]"
    );
}

/// `[[...]]` in code is an example of the syntax, not a link.
#[test]
fn code_is_left_as_written() {
    // A fence closes on a run of its own character at least as long as the one that opened it
    // (CommonMark): a shorter one, or tildes, are code.
    let page = "\
Link: [[Git tab]]; inline `[[Git tab]]` and ``a ` [[Git tab]]``.
````markdown
[[Git tab]]
```
still code: [[Git tab]]
~~~
`````
Between: [[Git tab]]
  ~~~
[[Git tab]]
  ~~~
After: [[Git tab]]
";

    assert_eq!(
        relink(page, "Git tab", "Git page"),
        "\
Link: [[Git page]]; inline `[[Git tab]]` and ``a ` [[Git tab]]``.
````markdown
[[Git tab]]
```
still code: [[Git tab]]
~~~
`````
Between: [[Git page]]
  ~~~
[[Git tab]]
  ~~~
After: [[Git page]]
"
    );
}

/// A backtick with no closing run is plain text, and the link after it is still a link.
#[test]
fn an_unclosed_backtick_is_plain_text() {
    assert_eq!(relink("it`s [[Git tab]]\r\nnext", "Git tab", "Git page"), "it`s [[Git page]]\r\nnext");
}
