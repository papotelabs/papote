//! `search.rs`; the most hits listed is a parameter.

use crate::doc::{Doc, DocDetails, DocId, Limits, Source};
use crate::search::{Field, MAX_HITS, search};
use crate::store::StoredDoc;

fn with(id: &str, name: &str, description: &str, dir: &str, text: &str, sources: Vec<Source>) -> StoredDoc {
    let details = DocDetails {
        name: name.to_owned(),
        description: description.to_owned(),
        dir: dir.to_owned(),
        sources,
        documentation: text.to_owned(),
    };
    let doc = Doc::try_new(DocId::new(id), details, Limits::default()).expect("a valid doc");
    StoredDoc {
        doc,
        page: format!("wiki/{id}.md"),
        written: !text.is_empty(),
    }
}

fn stored(id: &str, name: &str, description: &str, dir: &str, text: &str) -> StoredDoc {
    with(id, name, description, dir, text, Vec::new())
}

#[test]
fn name_matches_come_before_description_and_text_ones_ignoring_case() {
    let docs = [
        stored("a", "Overview", "", "", "How the BRANCH picker works."),
        stored("b", "Branches", "", "git", ""),
        stored("c", "Tabs", "Lists every branch.", "", ""),
    ];

    let results = search(&docs, "  branch ", MAX_HITS);

    assert_eq!(results.query, "branch");
    assert_eq!(results.total, 3);
    let order: Vec<(&str, Field)> = results.hits.iter().map(|hit| (hit.id.as_str(), hit.field)).collect();
    assert_eq!(order, [("b", Field::Name), ("c", Field::Description), ("a", Field::Text)]);
    assert_eq!(results.hits[0].dir, "git");
}

#[test]
fn text_and_url_sources_match_but_file_paths_do_not() {
    let docs = [
        with(
            "a",
            "a",
            "",
            "",
            "",
            vec![Source::Text {
                text: "Offline mode is a requirement.".to_owned(),
            }],
        ),
        with(
            "b",
            "b",
            "",
            "",
            "",
            vec![Source::Url {
                url: "https://example.com/x".to_owned(),
                title: "Offline guide".to_owned(),
            }],
        ),
        with(
            "c",
            "c",
            "",
            "",
            "",
            vec![Source::File {
                path: "src/offline.rs".to_owned(),
            }],
        ),
    ];

    let results = search(&docs, "offline", MAX_HITS);

    assert_eq!(results.total, 2);
    assert_eq!(results.hits[0].field, Field::Source);
    assert_eq!(results.hits[0].excerpt, "Offline mode is a requirement.");
    assert_eq!(results.hits[1].excerpt, "Offline guide");
    assert_eq!(search(&docs, "example.com", MAX_HITS).hits[0].id, "b");
}

#[test]
fn the_excerpt_leaves_out_markdown_marks_unless_they_were_searched_for() {
    let shown = |text: &str, query: &str| search(&[stored("a", "A page", "", "", text)], query, MAX_HITS).hits[0].excerpt.clone();

    assert_eq!(
        shown("| Where | What |\n|---|:-:|\n| | **Worktree** | a `folder` |", "worktree"),
        "Where What Worktree a folder"
    );
    assert_eq!(shown("## Git\n\n> - See [[Git tab#Branches]]\n##", "see"), "Git See Git tab#Branches");
    assert_eq!(
        shown("Read [the guide](https://x.dev/offline).", "offline"),
        "Read the guide (https://x.dev/offline)."
    );
    assert_eq!(shown("Use **bold** here.", "**bold"), "Use **bold** here.");
}

#[test]
fn the_excerpt_is_one_line_around_the_match_with_ellipses_where_cut() {
    let text = format!("{}\nthe needle\nis here {}", "x ".repeat(80), "y ".repeat(80));
    let docs = [stored("a", "Page", "", "", &text)];

    let hit = &search(&docs, "NEEDLE", MAX_HITS).hits[0];

    assert!(hit.excerpt.starts_with('…') && hit.excerpt.ends_with('…'));
    assert!(hit.excerpt.contains("the needle is here"));
    assert!(!hit.excerpt.contains('\n'));
}

#[test]
fn a_name_match_shows_the_start_of_the_description() {
    let docs = [stored("a", "Runner", "Starts and restarts the app.", "", "")];

    assert_eq!(search(&docs, "run", MAX_HITS).hits[0].excerpt, "Starts and restarts the app.");
}

#[test]
fn a_blank_query_or_no_match_finds_nothing() {
    let docs = [stored("a", "Page", "About x", "", "text")];

    assert_eq!(search(&docs, "   ", MAX_HITS).total, 0);
    assert_eq!(search(&docs, "zzz", MAX_HITS).hits, []);
}

#[test]
fn folding_keeps_indexes_with_characters_whose_lowercase_is_longer() {
    let docs = [stored("a", "Page", "", "", "İstanbul and the needle")];

    assert_eq!(search(&docs, "needle", MAX_HITS).hits[0].excerpt, "İstanbul and the needle");
}

#[test]
fn at_most_the_setting_are_listed_and_all_are_counted() {
    let docs: Vec<StoredDoc> = (0..60)
        .map(|index| stored(&format!("d{index}"), &format!("Page {index}"), "", "", "x"))
        .collect();

    let fifty = search(&docs, "page", MAX_HITS);
    let ten = search(&docs, "page", 10);

    assert_eq!((fifty.total, fifty.hits.len()), (60, 50));
    assert_eq!((ten.total, ten.hits.len()), (60, 10));
}
