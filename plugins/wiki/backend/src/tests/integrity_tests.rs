//! What a write must never lose (review of 2026-12-07): a page that is not UTF-8 text does not
//! block the rest of the wiki and is never written over; a page name given while reading the index
//! never takes an unlisted file; a file another writer changed between the read and the write stops
//! the write; names that break links are refused; a code fence closes only on a bare fence; and a
//! long source list stays linear.

use std::time::Instant;

use serde_json::json;

use super::{Fixture, details};
use crate::doc::{Doc, DocDetails, DocId, InvalidDoc, Limits, Source, relink};
use crate::store::{DocChange, DocError, StoredDoc};

/// Windows-1252 for "café": `é` is the byte 0xE9, which is not UTF-8.
const NOT_UTF8: &[u8] = b"# Caf\xe9\n\nMenu";

fn index(fixture: &Fixture, docs: serde_json::Value) {
    std::fs::write(fixture.file(), json!({ "docs": docs }).to_string()).unwrap();
}

fn with_a_page_not_utf8() -> Fixture {
    let fixture = Fixture::new();
    index(
        &fixture,
        json!([
            { "id": "bad", "name": "Café", "page": "wiki/cafe.md" },
            { "id": "ok", "name": "Menu", "page": "wiki/menu.md" },
        ]),
    );
    fixture.write_page("wiki/menu.md", "Starters and the menu of the day.");
    std::fs::write(fixture.page("wiki/cafe.md"), NOT_UTF8).unwrap();
    fixture
}

fn rename(name: &str) -> DocChange {
    DocChange {
        name: Some(name.to_owned()),
        ..DocChange::default()
    }
}

#[test]
fn a_page_not_utf8_blocks_no_other_page_search_or_write() {
    let mut fixture = with_a_page_not_utf8();

    let other = fixture.store.get(&DocId::new("ok")).expect("another page opens");
    let found = crate::search::search(&fixture.store.list_texts().expect("a search reads"), "menu", 10);
    fixture.store.create(details("Wines", "")).expect("a create writes");
    fixture.store.update(&DocId::new("ok"), rename("Menus")).expect("an update writes");

    assert_eq!(other.doc.documentation(), "Starters and the menu of the day.");
    assert_eq!(found.total, 2, "the page not UTF-8 is searched as far as it reads");
    assert_eq!(std::fs::read(fixture.page("wiki/cafe.md")).unwrap(), NOT_UTF8, "left byte for byte");
}

#[test]
fn a_page_not_utf8_opens_as_far_as_it_reads_and_is_never_written_over_or_moved() {
    let mut fixture = with_a_page_not_utf8();
    let id = DocId::new("bad");

    let opened = fixture.store.get(&id).expect("opens");
    let rewritten = fixture.store.update(
        &id,
        DocChange {
            documentation: Some("new".to_owned()),
            ..DocChange::default()
        },
    );
    let moved = fixture.store.update(&id, rename("Coffee"));

    assert_eq!(opened.doc.documentation(), "# Caf\u{FFFD}\n\nMenu");
    for refused in [rewritten, moved] {
        let error = refused.expect_err("refused");
        assert_eq!(error, DocError::Unreadable(".papote/wiki/cafe.md".to_owned()));
        assert!(error.to_string().contains("is not UTF-8 text"), "{error}");
    }
    assert_eq!(std::fs::read(fixture.page("wiki/cafe.md")).unwrap(), NOT_UTF8);
    fixture
        .store
        .update(
            &id,
            DocChange {
                description: Some("Coffee".to_owned()),
                ..DocChange::default()
            },
        )
        .expect("its entry still changes");
    fixture.store.delete(&id).expect("and it deletes");
    assert!(!fixture.page("wiki/cafe.md").exists());
}

#[test]
fn a_page_named_while_reading_the_index_never_takes_an_unlisted_file() {
    let mut fixture = Fixture::new();
    // An old entry with its page inline, and no page: the rule's name is an unlisted file's.
    index(&fixture, json!([{ "id": "a", "name": "Git tab", "documentation": "Inline text." }]));
    fixture.write_page("wiki/git-tab.md", "Someone's notes.");

    let listed = fixture.store.list().expect("lists");

    assert_eq!(listed[0].page, "wiki/git-tab-2.md");
    assert_eq!(fixture.read_page("wiki/git-tab.md"), "Someone's notes.");
    assert_eq!(fixture.read_page("wiki/git-tab-2.md"), "Inline text.\n");
}

#[test]
fn the_second_entry_naming_a_page_gets_an_empty_page_of_its_own() {
    let mut fixture = Fixture::new();
    index(
        &fixture,
        json!([
            { "id": "a", "name": "Git tab", "page": "wiki/git.md" },
            { "id": "b", "name": "Git pane", "page": "wiki/GIT.md" },
        ]),
    );
    fixture.write_page("wiki/git.md", "The tab.");

    let listed = fixture.store.list_texts().expect("lists");

    assert_eq!(listed[1].page, "wiki/git-pane.md");
    assert_eq!(listed[1].doc.documentation(), "", "not a copy of the first entry's page");
    assert_eq!(fixture.read_page("wiki/git.md"), "The tab.");
    assert_eq!(fixture.read_page("wiki/git-pane.md"), "");
}

/// `fixture`'s wiki with one page, "Git tab", whose id is returned.
fn with_one_page(fixture: &mut Fixture) -> DocId {
    let created = fixture
        .store
        .create(DocDetails {
            documentation: "The tab.".to_owned(),
            ..details("Git tab", "")
        })
        .expect("created");
    created.doc.id().clone()
}

fn edited(stored: &StoredDoc, text: &str) -> StoredDoc {
    let details = DocDetails {
        documentation: text.to_owned(),
        ..stored.doc.details()
    };
    StoredDoc {
        doc: Doc::try_new(stored.doc.id().clone(), details, Limits::default()).unwrap(),
        ..stored.clone()
    }
}

#[test]
fn a_page_an_agent_writes_between_the_read_and_the_write_stops_the_write() {
    let mut fixture = Fixture::new();
    with_one_page(&mut fixture);
    let page = fixture.page("wiki/git-tab.md");

    let error = fixture
        .store
        .change(|docs| {
            // An agent's files.write lands while the plugin holds what it read.
            std::fs::write(&page, "The agent's version.\n").unwrap();
            docs[0] = edited(&docs[0], "The plugin's version.");
            Ok(())
        })
        .expect_err("stopped");

    assert_eq!(error, DocError::Changed(".papote/wiki/git-tab.md".to_owned()));
    assert!(error.to_string().contains("changed while the wiki was being written"), "{error}");
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "The agent's version.\n");
}

#[test]
fn a_rename_does_not_carry_off_a_page_edited_meanwhile() {
    let mut fixture = Fixture::new();
    let id = with_one_page(&mut fixture);
    let page = fixture.page("wiki/git-tab.md");
    let layout = fixture.store.layout.clone();

    let error = fixture
        .store
        .change(|docs| {
            std::fs::write(&page, "Edited meanwhile.\n").unwrap();
            let index = docs.iter().position(|stored| stored.doc.id() == &id).unwrap();
            docs[index].page = layout.page_for(&docs[index].doc, &["wiki/git-tab.md"]);
            Ok(())
        })
        .expect_err("stopped");

    assert!(matches!(error, DocError::Changed(_)), "{error:?}");
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "Edited meanwhile.\n");
}

#[test]
fn an_index_edited_by_hand_meanwhile_stops_the_write() {
    let mut fixture = Fixture::new();
    with_one_page(&mut fixture);
    let file = fixture.file();
    let by_hand = r#"{"docs":[{"name":"Added by hand"}]}"#;

    let error = fixture
        .store
        .change(|_| {
            std::fs::write(&file, by_hand).unwrap();
            Ok(())
        })
        .expect_err("stopped");

    assert_eq!(error, DocError::Changed(".papote/wiki.json".to_owned()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), by_hand);
}

#[test]
fn a_file_made_meanwhile_at_a_new_page_name_is_not_written_over() {
    let mut fixture = Fixture::new();
    let page = fixture.page("wiki/release.md");

    // The folder of the index exists (the fixture made it), so the read comes before the edit.
    let error = fixture
        .store
        .change(|docs| {
            std::fs::create_dir_all(page.parent().unwrap()).unwrap();
            std::fs::write(&page, "An agent's draft.").unwrap();
            let mine = DocDetails {
                documentation: "Mine.".to_owned(),
                ..details("Release", "")
            };
            docs.push(StoredDoc {
                doc: Doc::try_new(DocId::new("r"), mine, Limits::default()).unwrap(),
                page: "wiki/release.md".to_owned(),
                written: true,
            });
            Ok(())
        })
        .expect_err("stopped");

    assert!(matches!(error, DocError::Changed(_)), "{error:?}");
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "An agent's draft.");
}

#[test]
fn a_name_a_link_cannot_name_is_refused_when_written_but_still_read() {
    let mut fixture = Fixture::new();
    for name in ["C#", "A|B", "[x]", "two\nlines"] {
        let error = fixture.store.create(details(name, "")).expect_err(name);
        assert_eq!(error, DocError::Invalid(InvalidDoc::NameBreaksLinks { name: name.to_owned() }), "{name}");
    }
    let id = with_one_page(&mut fixture);
    assert!(matches!(
        fixture.store.update(&id, rename("Git # tab")),
        Err(DocError::Invalid(InvalidDoc::NameBreaksLinks { .. }))
    ));

    index(&fixture, json!([{ "id": "c", "name": "C#", "page": "wiki/c.md" }]));
    let listed = fixture.store.list().expect("an existing page named so still lists");
    assert_eq!(listed[0].doc.name(), "C#");
    fixture
        .store
        .update(
            &DocId::new("c"),
            DocChange {
                description: Some("Kept.".to_owned()),
                ..DocChange::default()
            },
        )
        .expect("and its other fields change");
}

#[test]
fn a_folder_stored_with_a_drive_is_still_listed_and_updated_to_a_valid_one() {
    let mut fixture = Fixture::new();
    index(&fixture, json!([{ "id": "d", "name": "Drive", "dir": "C:/x", "page": "wiki/drive.md" }]));
    fixture.write_page("wiki/drive.md", "Kept.");

    let listed = fixture.store.list().expect("an entry stored with a drive still lists");
    assert_eq!(listed[0].doc.name(), "Drive");
    assert_eq!(listed[0].doc.dir(), "C/x");
    assert_eq!(listed[0].doc.documentation(), "Kept.", "its page is readable");

    // A new absolute folder is still refused, an existing page moves to a valid one.
    let absolute = DocChange {
        dir: Some("C:/y".to_owned()),
        ..DocChange::default()
    };
    assert!(matches!(
        fixture.store.update(&DocId::new("d"), absolute),
        Err(DocError::Invalid(InvalidDoc::InvalidDir { .. }))
    ));
    let valid = DocChange {
        dir: Some("pages/ok".to_owned()),
        ..DocChange::default()
    };
    let moved = fixture.store.update(&DocId::new("d"), valid).expect("updated");
    assert_eq!(moved.doc.dir(), "pages/ok");
    assert_eq!(fixture.store.list().expect("lists")[0].doc.dir(), "pages/ok");
}

#[test]
fn an_unlisted_page_whose_heading_a_link_cannot_name_is_added_under_its_file_name() {
    let mut fixture = Fixture::new();
    fixture.write_page("wiki/c-sharp.md", "# C# notes\n\nText.");

    let adopted = fixture.store.adopt("wiki/c-sharp.md").expect("added");

    assert_eq!(adopted.doc.name(), "c-sharp");
}

#[test]
fn a_fence_with_an_info_string_does_not_close_a_code_block() {
    let page = "```\n[[Old]]\n```rust\n[[Old]]\n```\n[[Old]]\n";

    assert_eq!(relink(page, "Old", "New"), "```\n[[Old]]\n```rust\n[[Old]]\n```\n[[New]]\n");
}

#[test]
fn many_sources_are_deduplicated_in_linear_time() {
    let sources: Vec<Source> = (0..60_000).map(|n| Source::File { path: format!("src/{n}.rs") }).collect();
    let started = Instant::now();

    let doc = Doc::try_new(
        DocId::new("a"),
        DocDetails {
            sources,
            ..details("Many", "")
        },
        Limits::READ,
    )
    .expect("read");

    assert_eq!(doc.sources().len(), 60_000);
    assert!(started.elapsed().as_secs() < 2, "took {:?}", started.elapsed());
}
