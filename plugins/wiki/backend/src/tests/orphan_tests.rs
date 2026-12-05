//! Unlisted pages.

use super::Fixture;
use crate::store::{DocError, Orphan};

fn orphans(fixture: &mut Fixture) -> Vec<Orphan> {
    let listed = fixture.store.list().unwrap();
    fixture.store.orphans(&listed).expect("readable")
}

#[test]
fn the_pages_no_doc_lists_are_orphans_at_any_depth() {
    let mut fixture = Fixture::new();
    let listed = fixture.add("Git tab");
    fixture.write_page("wiki/feature/system/local-models.md", "Intro\n# Local models\n");
    fixture.write_page("wiki/untitled.md", "no heading");
    fixture.write_page("wiki/notes.txt", "not a page");

    let found = orphans(&mut fixture);

    assert_eq!(
        found,
        [
            Orphan {
                page: "wiki/feature/system/local-models.md".to_owned(),
                title: "Local models".to_owned()
            },
            Orphan {
                page: "wiki/untitled.md".to_owned(),
                title: "untitled".to_owned()
            },
        ]
    );
    assert!(found.iter().all(|orphan| orphan.page != listed.page));
}

#[test]
fn a_workspace_without_pages_has_no_orphans() {
    assert_eq!(orphans(&mut Fixture::new()), []);
}

#[test]
fn an_adopted_orphan_keeps_its_page_and_is_filed_in_its_folder() {
    let mut fixture = Fixture::new();
    fixture.write_page("wiki/feature/system/local-models.md", "# Local models\n\nOllama.\n");

    let adopted = fixture.store.adopt("wiki/feature/system/local-models.md").expect("an orphan");

    assert_eq!(adopted.page, "wiki/feature/system/local-models.md");
    assert_eq!(adopted.doc.name(), "Local models");
    assert_eq!(adopted.doc.dir(), "feature/system");
    assert_eq!(adopted.doc.documentation(), "# Local models\n\nOllama.");
    assert_eq!(fixture.store.list_texts().unwrap(), [adopted]);
    assert_eq!(orphans(&mut fixture), []);
    assert_eq!(fixture.read_page("wiki/feature/system/local-models.md"), "# Local models\n\nOllama.\n");
}

/// "The file stays as it is": not even its line endings, BOM or blank ends are touched.
#[test]
fn adopting_an_orphan_leaves_its_file_byte_for_byte() {
    let mut fixture = Fixture::new();
    let text = "\u{feff}# Windows page\r\n\r\nBody.\r\n\r\n\r\n";
    fixture.write_page("wiki/win.md", text);

    let adopted = fixture.store.adopt("wiki/win.md").expect("an orphan");

    assert_eq!(adopted.doc.name(), "Windows page");
    assert_eq!(std::fs::read(fixture.page("wiki/win.md")).unwrap(), text.as_bytes());
    assert_eq!(fixture.index()["docs"][0]["page"], "wiki/win.md");
}

#[test]
fn an_orphan_titled_as_another_page_is_refused() {
    let mut fixture = Fixture::new();
    fixture.add("Git tab");
    fixture.write_page("wiki/old/git.md", "# Git tab\n");

    let error = fixture.store.adopt("wiki/old/git.md").expect_err("taken");

    assert_eq!(error, DocError::Taken("Git tab".to_owned()));
}

#[test]
fn an_orphan_is_deleted_with_the_folders_it_leaves_empty() {
    let mut fixture = Fixture::new();
    fixture.write_page("wiki/old/stale.md", "# Stale");

    fixture.store.delete_orphan("wiki/old/stale.md").expect("an orphan");

    assert!(!fixture.page("wiki/old").exists());
    assert!(fixture.page("wiki").exists(), "the pages' folder stays");
    assert_eq!(orphans(&mut fixture), []);
}

/// An index with one invalid entry (a bad url) that names `wiki/links.md`, whose file is there.
fn fixture_with_a_kept_invalid_entry(page: &str) -> Fixture {
    let fixture = Fixture::new();
    let bad = serde_json::json!({ "id": "f1", "name": "Links", "description": "", "page": page, "sources": [{ "kind": "url", "url": "not a url" }] });
    std::fs::write(fixture.file(), serde_json::json!({ "docs": [bad] }).to_string()).unwrap();
    fixture.write_page("wiki/links.md", "# Links");
    fixture.write_page("wiki/other.md", "# Other");
    fixture
}

#[test]
fn the_page_of_a_kept_invalid_entry_is_not_an_orphan() {
    let mut fixture = fixture_with_a_kept_invalid_entry("wiki/links.md");

    let found = orphans(&mut fixture);

    assert_eq!(found.iter().map(|orphan| orphan.page.as_str()).collect::<Vec<_>>(), ["wiki/other.md"]);
}

#[test]
fn the_page_of_a_kept_invalid_entry_is_not_deleted_as_an_orphan() {
    // Named with a different spelling than the page's canonical path.
    let mut fixture = fixture_with_a_kept_invalid_entry("wiki//links.md");

    let error = fixture.store.delete_orphan("wiki/links.md").expect_err("kept");

    assert!(matches!(error, DocError::NotAnOrphan(_)), "got {error:?}");
    assert_eq!(fixture.read_page("wiki/links.md"), "# Links");
    fixture.store.delete_orphan("wiki/other.md").expect("a real orphan");
}

#[test]
fn the_page_of_a_kept_invalid_entry_is_not_adopted() {
    let mut fixture = fixture_with_a_kept_invalid_entry("wiki//links.md");

    let error = fixture.store.adopt("wiki/links.md").expect_err("kept");

    assert!(matches!(error, DocError::NotAnOrphan(_)), "got {error:?}");
    assert_eq!(fixture.store.list_texts().unwrap(), []);
    fixture.store.adopt("wiki/other.md").expect("a real orphan");
}

#[test]
fn an_invalid_entry_without_a_readable_page_hides_no_page() {
    let mut fixture = Fixture::new();
    std::fs::write(
        fixture.file(),
        r#"{"docs":["oops",{"id":"f1","name":"Bad","page":"../outside.md","sources":[{"kind":"url","url":"x y"}]}]}"#,
    )
    .unwrap();
    fixture.write_page("wiki/links.md", "# Links");

    assert_eq!(orphans(&mut fixture).len(), 1);
}

#[test]
fn a_listed_page_one_not_there_one_outside_or_not_text_is_not_an_orphan() {
    let mut fixture = Fixture::new();
    let listed = fixture.add("Git tab");
    fixture.write_page(&listed.page, "# Git tab");
    std::fs::write(fixture.page("wiki/binary.md"), [0xff, 0xfe]).unwrap();

    let adopt_listed = fixture.store.adopt(&listed.page).map(|_| ());
    let delete_listed = fixture.store.delete_orphan(&listed.page);
    let missing = fixture.store.delete_orphan("wiki/nope.md");
    let outside = fixture.store.delete_orphan("../project.json");
    let not_text = fixture.store.adopt("wiki/binary.md").map(|_| ());

    for result in [adopt_listed, delete_listed, missing, outside, not_text] {
        assert!(matches!(result, Err(DocError::NotAnOrphan(_))), "got {result:?}");
    }
    assert!(fixture.page(&listed.page).exists());
}
