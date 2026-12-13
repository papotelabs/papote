//! `store.rs`: a duplicate name is refused, a heading
//! link follows a rename, `rewriteLinks` off leaves links alone, the limits are settings checked
//! when writing only, and a lock file guards the writes.

use serde_json::json;

use super::{Fixture, Overviews as _, TempDir, details, store_in};
use crate::doc::{DocDetails, DocId, InvalidDoc, Limits, Source};
use crate::layout::DEFAULT_FOLDER;
use crate::lock;
use crate::store::{DocChange, DocError, StoredDoc};

impl Fixture {
    fn listed(&mut self) -> Vec<StoredDoc> {
        self.store.list_texts().expect("readable")
    }

    fn names(&mut self) -> Vec<String> {
        self.listed().iter().map(|stored| stored.doc.name().to_owned()).collect()
    }

    pub fn add(&mut self, name: &str) -> StoredDoc {
        self.store.create(details(name, "what it does")).expect("valid")
    }

    pub fn edit(&mut self, stored: &StoredDoc, change: DocChange) -> StoredDoc {
        self.store.update(stored.doc.id(), change).expect("exists")
    }
}

fn file(path: &str) -> Source {
    Source::File { path: path.to_owned() }
}

fn documentation_change(files: &[&str], documentation: &str) -> DocChange {
    DocChange {
        sources: Some(files.iter().map(|path| file(path)).collect()),
        documentation: Some(documentation.to_owned()),
        ..DocChange::default()
    }
}

fn renamed(name: &str) -> DocChange {
    DocChange {
        name: Some(name.to_owned()),
        ..DocChange::default()
    }
}

fn written(text: &str) -> DocChange {
    DocChange {
        documentation: Some(text.to_owned()),
        ..DocChange::default()
    }
}

#[test]
fn a_workspace_without_a_listing_has_no_docs() {
    let mut fixture = Fixture::new();

    assert!(fixture.names().is_empty());
    assert!(!fixture.file().exists(), "a read writes nothing");
}

/// Decided 1: the default folder gives `.papote/wiki.json`, `.papote/wiki.lock`, `wiki/…` pages.
#[test]
fn the_default_folder_keeps_the_index_beside_the_pages() {
    let fixture = Fixture::new();
    let layout = &fixture.store.layout;

    assert_eq!(layout.index_file(), fixture.dir.path().join(".papote").join("wiki.json"));
    assert_eq!(layout.lock_file(), fixture.dir.path().join(".papote").join("wiki.lock"));
    assert_eq!(layout.index_in_workspace(), ".papote/wiki.json");
    assert_eq!(layout.in_workspace("wiki/x.md"), ".papote/wiki/x.md");
}

#[test]
fn another_folder_gives_its_own_index_lock_and_pages() {
    let mut fixture = Fixture::with_folder("docs/notes");
    let created = fixture.add("Git tab");

    assert_eq!(created.page, "notes/git-tab.md");
    assert!(fixture.dir.path().join("docs").join("notes.json").exists());
    assert!(fixture.dir.path().join("docs").join("notes").join("git-tab.md").exists());
    assert_eq!(fixture.store.layout.lock_file(), fixture.dir.path().join("docs").join("notes.lock"));
    assert_eq!(fixture.store.layout.in_workspace(&created.page), "docs/notes/git-tab.md");
}

#[test]
fn docs_are_added_edited_and_deleted_in_the_index_and_their_pages() {
    let mut fixture = Fixture::new();
    let git = fixture.add("Git tab");
    let docs = fixture.add("Docs tab");
    assert_eq!(fixture.read_page("wiki/docs-tab.md"), "", "a new doc has a page");

    fixture.edit(
        &git,
        DocChange {
            name: Some("Git page".to_owned()),
            dir: Some("tabs".to_owned()),
            ..documentation_change(&["src/git.rs"], "# Git")
        },
    );
    fixture.store.delete(docs.doc.id()).expect("exists");

    assert_eq!(
        fixture.index(),
        json!({ "docs": [{
            "id": git.doc.id().as_str(), "name": "Git page", "description": "what it does", "dir": "tabs",
            "sources": [{ "kind": "file", "path": "src/git.rs" }], "page": "wiki/tabs/git-page.md",
        }] })
    );
    assert_eq!(fixture.read_page("wiki/tabs/git-page.md"), "# Git\n");
    assert!(!fixture.page("wiki/git-tab.md").exists(), "the page moved");
    assert!(!fixture.page("wiki/docs-tab.md").exists(), "a deleted doc's page goes");
}

/// Sources and the page are saved on their own; neither may wipe the other, nor the name.
#[test]
fn an_edit_changes_only_what_it_names() {
    let mut fixture = Fixture::new();
    let git = fixture.add("Git tab");
    fixture.edit(&git, documentation_change(&["src/git.rs"], "# Git"));

    let renamed = fixture.edit(&git, renamed("Git page"));

    assert_eq!(renamed.doc.name(), "Git page");
    assert_eq!(renamed.doc.sources(), [file("src/git.rs")]);
    assert_eq!(renamed.doc.documentation(), "# Git");
    assert_eq!(fixture.read_page(&renamed.page), "# Git\n");
}

/// An agent writes a page by editing its file; the next read has it.
#[test]
fn a_page_edited_on_disk_is_what_is_read() {
    let mut fixture = Fixture::new();
    let git = fixture.add("Git tab");

    std::fs::write(fixture.page(&git.page), "# Git\r\n\r\nWritten by an agent.\r\n").unwrap();

    assert_eq!(fixture.listed()[0].doc.documentation(), "# Git\r\n\r\nWritten by an agent.");
    assert!(fixture.store.list().unwrap()[0].written, "a listing sees it written without its text");
}

/// The index's `page` is what counts: a page put elsewhere in `wiki/` is read there, and one not
/// written yet is empty.
#[test]
fn the_index_names_the_page_and_a_missing_one_is_empty() {
    let mut fixture = Fixture::new();
    fixture.write_page("wiki/notes/GIT.md", "# Git");
    std::fs::write(
        fixture.file(),
        r#"{"docs":[
            {"id":"f1","name":"Git tab","description":"","page":"wiki\\notes\\GIT.md"},
            {"id":"f2","name":"Docs tab","description":"","page":"wiki/docs.md"}
        ]}"#,
    )
    .unwrap();

    let listed = fixture.listed();

    assert_eq!(listed[0].page, "wiki/notes/GIT.md");
    assert_eq!(listed[0].doc.documentation(), "# Git");
    assert_eq!(listed[1].doc.documentation(), "");
    assert_eq!(fixture.index()["docs"][0]["page"], "wiki/notes/GIT.md");
}

/// The plugin writes and removes pages, so a page outside its own folder is refused, not read:
/// the entry is skipped and reported, and the others still list.
#[test]
fn a_page_outside_the_wiki_folder_is_refused() {
    let mut fixture = Fixture::new();
    for page in ["../README.md", "wiki/../settings.md", "settings.json", "C:/x.md", "wiki/x.txt"] {
        std::fs::write(
            fixture.file(),
            json!({ "docs": [{ "id": "f1", "name": "Git tab", "description": "", "page": page }, { "id": "f2", "name": "Fine" }] }).to_string(),
        )
        .unwrap();

        let (listed, problems) = fixture.store.list_checked().expect("lists");

        assert_eq!(listed.len(), 1, "{page}");
        assert_eq!(listed[0].doc.name(), "Fine");
        assert!(
            problems[0].contains("invalid page") && problems[0].contains("Git tab"),
            "{page}: got {problems:?}"
        );
    }
}

/// One bad hand-written entry must not make the wiki unreadable.
#[test]
fn an_entry_without_a_description_reads() {
    let mut fixture = Fixture::new();
    std::fs::write(fixture.file(), r#"{"docs":[{"id":"f1","name":"Git tab"}]}"#).unwrap();

    let (listed, problems) = fixture.store.list_checked().expect("lists");

    assert_eq!((listed[0].doc.description(), problems.len()), ("", 0));
}

#[test]
fn an_entry_with_a_bad_url_is_skipped_and_kept() {
    let mut fixture = Fixture::new();
    let bad = json!({ "id": "f1", "name": "Links", "description": "", "page": "wiki/links.md", "sources": [{ "kind": "url", "url": "not a url" }] });
    std::fs::write(
        fixture.file(),
        json!({ "docs": [bad, { "id": "f2", "name": "Fine", "description": "" }] }).to_string(),
    )
    .unwrap();
    fixture.write_page("wiki/links.md", "kept");

    let (listed, problems) = fixture.store.list_checked().expect("lists");
    fixture.store.create(details("New", "x")).expect("writes beside the skipped entry");

    assert_eq!(listed.iter().map(|stored| stored.doc.name()).collect::<Vec<_>>(), ["Fine"]);
    assert!(problems[0].contains("\"Links\"") && problems[0].contains("invalid doc"), "{problems:?}");
    assert_eq!(fixture.index()["docs"][2], bad, "the entry is written back as it was");
    assert_eq!(fixture.read_page("wiki/links.md"), "kept", "its page stays");
}

#[test]
fn an_entry_that_is_not_an_object_is_skipped() {
    let mut fixture = Fixture::new();
    std::fs::write(fixture.file(), r#"{"docs":["oops",{"description":"no name"},{"id":"f2","name":"Fine"}]}"#).unwrap();

    let (listed, problems) = fixture.store.list_checked().expect("lists");

    assert_eq!((listed.len(), problems.len()), (1, 2));
}

/// Listings written before docs had folders, sources and pages still read.
#[test]
fn a_listing_without_folders_files_or_documentation_reads() {
    let mut fixture = Fixture::new();
    std::fs::write(fixture.file(), r#"{"docs":[{"id":"f1","name":"Git tab","description":"old"}]}"#).unwrap();

    let listed = fixture.listed();

    assert_eq!(listed[0].doc.dir(), "");
    assert_eq!(listed[0].doc.sources(), [] as [Source; 0]);
    assert_eq!(listed[0].doc.documentation(), "");
}

/// An entry's old `files` load as file sources, written back as `sources` alone; an inline
/// `documentation` moves to the page.
#[test]
fn old_files_and_inline_documentation_are_read_and_written_back_as_sources_and_pages() {
    let mut fixture = Fixture::new();
    std::fs::write(
        fixture.file(),
        r##"{"docs":[
            {"id":"f1","name":"Git tab","description":"","dir":"tabs","files":["src\\git.rs","./web/Git.tsx","src/git.rs"],"documentation":"# Git"},
            {"id":"f2","name":"Both","description":"","files":["a.rs"],"sources":[{"kind":"url","url":"https://example.com","title":"Spec"},{"kind":"text","text":"Note"}]}
        ]}"##,
    )
    .unwrap();

    let listed = fixture.listed();

    assert_eq!(listed[0].doc.sources(), [file("src/git.rs"), file("web/Git.tsx")]);
    assert_eq!(fixture.read_page("wiki/tabs/git-tab.md"), "# Git\n");
    let index = fixture.index();
    assert_eq!(
        index["docs"][0],
        json!({ "id": "f1", "name": "Git tab", "description": "", "dir": "tabs", "sources": [{ "kind": "file", "path": "src/git.rs" }, { "kind": "file", "path": "web/Git.tsx" }], "page": "wiki/tabs/git-tab.md" })
    );
    assert_eq!(
        index["docs"][1]["sources"],
        json!([{ "kind": "file", "path": "a.rs" }, { "kind": "url", "url": "https://example.com", "title": "Spec" }, { "kind": "text", "text": "Note" }])
    );
    assert_eq!(fixture.listed(), listed, "the same on every read");
}

/// A rename carries the links to the doc along, in every doc and in the same write.
#[test]
fn a_rename_updates_the_links_to_the_doc() {
    let mut fixture = Fixture::new();
    let git = fixture.add("Git tab");
    let docs = fixture.add("Docs tab");
    fixture.edit(&docs, written("See [[git tab]], [[Git tab#Setup]] and [[Docs tab]]; `[[Git tab]]` is code."));
    fixture.edit(&git, written("Back to [[Docs tab]]. This is [[Git tab]]."));

    let renamed = fixture.edit(&git, renamed("Git page"));

    assert_eq!(renamed.doc.documentation(), "Back to [[Docs tab]]. This is [[Git page]].");
    assert_eq!(
        fixture.read_page(&docs.page),
        "See [[Git page]], [[Git page#Setup]] and [[Docs tab]]; `[[Git tab]]` is code.\n"
    );
}

#[test]
fn with_rewrite_links_off_a_rename_leaves_the_links_alone() {
    let mut fixture = Fixture::new();
    let git = fixture.add("Git tab");
    let docs = fixture.add("Docs tab");
    fixture.edit(&docs, written("See [[Git tab]]."));
    fixture.store.rewrite_links = false;

    fixture.edit(&git, renamed("Git page"));

    assert_eq!(fixture.read_page(&docs.page), "See [[Git tab]].\n");
}

/// Decided 5: a name another page has, ignoring case and surrounding space, is refused.
#[test]
fn a_name_another_page_has_is_refused() {
    let mut fixture = Fixture::new();
    fixture.add("Git tab");
    let docs = fixture.add("Docs tab");

    let created = fixture.store.create(details(" git TAB ", ""));
    let onto = fixture.store.update(docs.doc.id(), renamed("Git tab"));
    let own = fixture.store.update(docs.doc.id(), renamed("docs TAB"));

    assert_eq!(created.expect_err("taken").to_string(), "another page is already named \"Git tab\"");
    assert_eq!(onto.expect_err("taken"), DocError::Taken("Git tab".to_owned()));
    assert_eq!(own.expect("its own name").doc.name(), "docs TAB");
    assert_eq!(fixture.names(), ["Git tab", "docs TAB"]);
}

/// A page no entry lists (an agent's half-written one) is never written over by a create.
#[test]
fn a_create_never_writes_over_an_unlisted_page() {
    let mut fixture = Fixture::new();
    fixture.add("Other");
    fixture.write_page("wiki/Runner.md", "# Half written\n");

    let created = fixture
        .store
        .create(DocDetails {
            documentation: "# Runner".to_owned(),
            ..details("Runner", "")
        })
        .expect("valid");

    assert_eq!(created.page, "wiki/runner-2.md");
    assert_eq!(fixture.read_page("wiki/Runner.md"), "# Half written\n");
    assert_eq!(fixture.read_page("wiki/runner-2.md"), "# Runner\n");
}

/// The same for a rename or a move onto an unlisted page's name.
#[test]
fn a_rename_never_writes_over_an_unlisted_page() {
    let mut fixture = Fixture::new();
    let doc = fixture
        .store
        .create(DocDetails {
            documentation: "# Mine".to_owned(),
            ..details("Draft", "")
        })
        .expect("valid");
    fixture.write_page("wiki/runner.md", "# Half written\n");

    let renamed = fixture.edit(&doc, renamed("Runner"));

    assert_eq!(renamed.page, "wiki/runner-2.md");
    assert_eq!(fixture.read_page("wiki/runner.md"), "# Half written\n");
    assert_eq!(fixture.read_page("wiki/runner-2.md"), "# Mine\n");
    assert!(!fixture.page("wiki/draft.md").exists(), "the old page goes");

    fixture.write_page("wiki/sub/runner.md", "# Also unlisted\n");
    let moved = fixture.edit(
        &renamed,
        DocChange {
            dir: Some("sub".to_owned()),
            ..DocChange::default()
        },
    );

    assert_eq!(moved.page, "wiki/sub/runner-2.md");
    assert_eq!(fixture.read_page("wiki/sub/runner.md"), "# Also unlisted\n");
}

#[test]
fn a_doc_moves_to_another_folder_and_the_empty_folders_go() {
    let mut fixture = Fixture::new();
    let git = fixture
        .store
        .create(DocDetails {
            dir: "tabs/git".to_owned(),
            documentation: "# Git".to_owned(),
            ..details("Git tab", "")
        })
        .unwrap();
    assert_eq!(git.page, "wiki/tabs/git/git-tab.md");

    let moved = fixture.edit(
        &git,
        DocChange {
            dir: Some(" pages\\git ".to_owned()),
            ..DocChange::default()
        },
    );

    assert_eq!(moved.doc.dir(), "pages/git");
    assert_eq!(fixture.read_page("wiki/pages/git/git-tab.md"), "# Git\n");
    assert!(!fixture.page("wiki/tabs").exists(), "the empty folders go");
}

#[test]
fn a_listing_says_whether_each_page_is_written_without_reading_it() {
    let mut fixture = Fixture::new();
    fixture.add("Git tab");
    let docs = fixture.add("Docs tab");
    fixture.edit(&docs, written("# Docs"));

    let listed = fixture.store.list().unwrap();

    assert_eq!(listed.iter().map(|stored| stored.written).collect::<Vec<_>>(), [false, true]);
    assert_eq!(listed[1].doc.documentation(), "", "no text read");
}

#[test]
fn an_unknown_doc_is_not_found() {
    let mut fixture = Fixture::new();

    assert_eq!(
        fixture.store.delete(&DocId::new("nope")).expect_err("no such doc").to_string(),
        "no doc has id nope"
    );
}

#[test]
fn an_invalid_doc_is_refused_and_not_written() {
    let mut fixture = Fixture::new();

    let error = fixture.store.create(details(" ", "x")).expect_err("blank name");

    assert_eq!(error, DocError::Invalid(InvalidDoc::EmptyName));
    assert!(!fixture.file().exists());
}

/// An agent adding a doc leaves its id and page out; the ones it gets must then stay put. One
/// copying another's page gets its own, rather than both writing one file.
#[test]
fn an_entry_without_an_id_or_page_gets_them_and_keeps_them() {
    let mut fixture = Fixture::new();
    std::fs::write(
        fixture.file(),
        r#"{"docs":[
            {"id":"f1","name":"Git tab","description":"","page":"wiki/git.md"},
            {"name":"Docs tab","description":"Lists docs."},
            {"name":"Git copy","description":"","page":"wiki/git.md"}
        ]}"#,
    )
    .unwrap();

    let first = fixture.store.list().unwrap();
    let second = fixture.store.list().unwrap();

    assert_eq!(first[0].doc.id().as_str(), "f1");
    assert!(!first[1].doc.id().as_str().is_empty());
    assert_eq!(first, second, "the same ids and pages on every read");
    let pages: Vec<&str> = first.iter().map(|stored| stored.page.as_str()).collect();
    assert_eq!(pages, ["wiki/git.md", "wiki/docs-tab.md", "wiki/git-copy.md"]);
    let index = fixture.index();
    assert_eq!(index["docs"][1]["id"], first[1].doc.id().as_str());
    assert_eq!(index["docs"][1]["page"], "wiki/docs-tab.md");
}

/// An agent that wrote a page, then added its entry without a page: the page is the entry's.
#[test]
fn an_entry_without_a_page_keeps_the_page_already_written_where_it_goes() {
    let mut fixture = Fixture::new();
    fixture.write_page("wiki/design/design-doc.md", "# Design\n\nThe plan.\n");
    std::fs::write(fixture.file(), r#"{"docs":[{"name":"Design doc","description":"d","dir":"design"}]}"#).unwrap();

    let listed = fixture.listed();

    assert_eq!(listed[0].page, "wiki/design/design-doc.md");
    assert_eq!(listed[0].doc.documentation(), "# Design\n\nThe plan.");
    assert_eq!(fixture.read_page("wiki/design/design-doc.md"), "# Design\n\nThe plan.\n");
}

/// A limit lowered below an existing page does not stop a read, only a write that makes it worse.
#[test]
fn a_lowered_limit_stops_a_larger_write_never_a_read() {
    let mut fixture = Fixture::new();
    let git = fixture.add("Git tab");
    fixture.edit(&git, written(&"x".repeat(50)));
    fixture.store.limits = Limits { page_chars: 10, sources: 1 };

    assert_eq!(fixture.listed()[0].doc.documentation().len(), 50, "read");
    let rename = fixture.store.update(git.doc.id(), renamed("Git page"));
    let longer = fixture.store.update(git.doc.id(), written(&"x".repeat(51)));
    let shorter = fixture.store.update(git.doc.id(), written(&"x".repeat(40)));

    assert!(rename.is_ok(), "a rename does not make it larger: {rename:?}");
    assert_eq!(longer.expect_err("larger").to_string(), "a doc's documentation must be at most 50 characters");
    assert!(shorter.is_ok());
}

#[test]
fn a_rename_that_takes_another_page_past_its_limit_writes_nothing() {
    let mut fixture = Fixture::new();
    let git = fixture.add("Git");
    let docs = fixture.add("Docs");
    fixture.edit(&docs, written("[[Git]]"));
    fixture.store.limits = Limits { page_chars: 7, sources: 500 };

    let error = fixture.store.update(git.doc.id(), renamed("Git page")).expect_err("too long");

    assert_eq!(error.to_string(), "a doc's documentation must be at most 7 characters");
    assert_eq!(fixture.names(), ["Git", "Docs"]);
}

/// Each create must land, and the lock goes with each write.
#[test]
fn writes_one_after_another_each_land_and_leave_no_lock() {
    let mut fixture = Fixture::new();
    for n in 0..10 {
        fixture.store.create(details(&format!("Doc {n}"), "")).expect("created");
    }

    assert_eq!(fixture.names().len(), 10);
    assert!(!fixture.store.layout.lock_file().exists());
}

/// Two stores on one folder (two Papote windows, say) take turns through the lock file.
#[test]
fn two_writers_racing_take_turns() {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.path().join(".papote")).unwrap();
    let writers: Vec<_> = (0..4)
        .map(|w| {
            let root = dir.path().to_path_buf();
            std::thread::spawn(move || {
                let mut store = store_in(&root, DEFAULT_FOLDER);
                store.clock = Box::new(crate::lock::SystemClock::default());
                for n in 0..5 {
                    store.create(details(&format!("Doc {w}-{n}"), "")).expect("created");
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().expect("no writer panicked");
    }

    let mut store = store_in(dir.path(), DEFAULT_FOLDER);
    assert_eq!(store.list().unwrap().len(), 20);
    assert!(!store.layout.lock_file().exists());
}

#[test]
fn the_lock_file_is_gone_after_a_failed_write() {
    let mut fixture = Fixture::new();
    let git = fixture.add("Git tab");

    let error = fixture
        .store
        .update(
            git.doc.id(),
            DocChange {
                dir: Some("a/../b".to_owned()),
                ..DocChange::default()
            },
        )
        .expect_err("refused");

    assert!(matches!(error, DocError::Invalid(_)), "got {error:?}");
    assert!(!fixture.store.layout.lock_file().exists());
}

#[test]
fn a_write_while_another_writer_holds_the_lock_is_busy() {
    let mut fixture = Fixture::new();
    let _held = lock::take(&fixture.store.layout.lock_file(), &mut super::FakeClock::default(), "other").expect("free");

    let error = fixture.store.create(details("Git tab", "")).expect_err("busy");

    assert_eq!(error.to_string(), "another change to the wiki is in progress; try again");
}

#[test]
fn a_workspace_without_the_index_folder_gets_one_on_the_first_create() {
    let dir = TempDir::new();
    let mut store = store_in(dir.path(), DEFAULT_FOLDER);

    store.create(details("Git tab", "")).expect("created");

    assert!(dir.path().join(".papote").join("wiki.json").exists());
}

#[test]
fn without_the_index_folder_another_change_finds_no_page_and_writes_nothing() {
    let dir = TempDir::new();
    let mut store = store_in(dir.path(), DEFAULT_FOLDER);

    let error = store.update(&DocId::new("x"), renamed("y")).expect_err("none");

    assert_eq!(error.to_string(), "no doc has id x");
    assert!(!dir.path().join(".papote").exists());
}

#[test]
fn an_index_that_is_not_json_names_the_file() {
    let mut fixture = Fixture::new();
    std::fs::write(fixture.file(), "{ not json").unwrap();

    let error = fixture.store.list().expect_err("not JSON").to_string();

    assert!(error.starts_with(".papote/wiki.json is not a valid doc index"), "{error}");
}

/// A folder the writer may not write in refuses the lock with access denied, which may be a
/// lock being removed (Windows says so for a moment): it is waited for, then said as it is,
/// not as a busy wiki.
#[cfg(unix)]
#[test]
fn a_lock_denied_throughout_is_the_error_after_the_wait() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let locked = dir.path().join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::File::create(locked.join("probe")).is_ok() {
        eprintln!("this user writes in a read-only folder (root): skipped");
        return;
    }
    let mut clock = super::FakeClock::default();
    let error = lock::take(&locked.join("wiki.lock"), &mut clock, "me").expect_err("denied");
    assert!(matches!(&error, lock::LockError::Failed(why) if why.contains("failed to take")), "{error:?}");
    assert!(clock.at >= lock::WAIT_AT_MOST, "waited first: {:?}", clock.at);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
}
