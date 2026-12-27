//! The agent's tools: `list` carries
//! `sources` and a workspace-relative `page`.

use serde_json::{Value, json};

use super::Fixture;
use crate::tools::{call, tools};

fn run(fixture: &mut Fixture, name: &str, arguments: Value) -> Result<Value, String> {
    call(&mut fixture.store, name, &arguments)
}

/// The names and schemas the agent files are written against hold.
#[test]
fn the_tools_are_the_ones_agents_are_written_against() {
    let fixture: Value = serde_json::from_str(include_str!("../../fixtures/tools.json")).expect("the fixture is JSON");

    assert_eq!(tools(), fixture);
}

#[test]
fn a_doc_is_created_listed_updated_and_deleted() {
    let mut fixture = Fixture::new();

    let created = run(
        &mut fixture,
        "create",
        json!({ "name": "Git tab", "description": "d", "markdown": "# Git tab", "extra": 1, "dir": null }),
    )
    .expect("created");
    let id = created["id"].as_str().expect("an id").to_owned();
    let updated = run(
        &mut fixture,
        "update",
        json!({ "id": id, "dir": "tabs", "sources": [{ "kind": "file", "path": "src/git.rs" }] }),
    )
    .expect("updated");
    let listed = run(&mut fixture, "list", json!({})).expect("listed");
    let deleted = run(&mut fixture, "delete", json!({ "id": id })).expect("deleted");

    assert_eq!(created["page"], ".papote/wiki/git-tab.md", "relative to the workspace folder");
    assert_eq!(updated, json!({ "id": id, "name": "Git tab", "page": ".papote/wiki/tabs/git-tab.md" }));
    assert_eq!(
        listed,
        json!({
            "docs": [{
                "id": id, "name": "Git tab", "description": "d", "dir": "tabs", "page": ".papote/wiki/tabs/git-tab.md",
                "sources": [{ "kind": "file", "path": "src/git.rs" }],
            }],
            "orphans": [],
        })
    );
    assert!(!fixture.page("wiki/tabs/git-tab.md").exists(), "the page goes with its doc");
    assert_eq!(deleted, json!({ "deleted": id }));
}

#[test]
fn the_unlisted_pages_are_listed_with_their_paths() {
    let mut fixture = Fixture::new();
    fixture.write_page("wiki/notes/draft.md", "# Draft\n");

    let listed = run(&mut fixture, "list", json!({})).expect("listed");

    assert_eq!(
        listed["orphans"],
        json!([{ "page": ".papote/wiki/notes/draft.md", "path": "wiki/notes/draft.md", "title": "Draft" }])
    );
}

/// `sources` is the way; the old `files` of paths still works, and both end up as sources.
#[test]
fn sources_and_the_old_files_are_both_taken() {
    let mut fixture = Fixture::new();
    let created = run(
        &mut fixture,
        "create",
        json!({ "name": "Git tab", "description": "d", "markdown": "", "sources": [{ "kind": "url", "url": "https://example.com", "title": "Spec" }, { "kind": "text", "text": "Note" }] }),
    )
    .expect("created");
    let old = run(
        &mut fixture,
        "create",
        json!({ "name": "Old", "description": "d", "markdown": "", "files": ["a.rs"] }),
    )
    .expect("created with files");
    run(&mut fixture, "update", json!({ "id": old["id"], "files": ["a.rs", "b.rs"] })).expect("updated with files");
    run(
        &mut fixture,
        "update",
        json!({ "id": created["id"], "sources": [{ "kind": "file", "path": "x.rs" }] }),
    )
    .expect("updated with sources");

    let index = fixture.index();

    assert_eq!(index["docs"][0]["sources"], json!([{ "kind": "file", "path": "x.rs" }]));
    assert_eq!(
        index["docs"][1]["sources"],
        json!([{ "kind": "file", "path": "a.rs" }, { "kind": "file", "path": "b.rs" }])
    );
}

#[test]
fn a_wrong_source_is_a_tool_error_naming_it() {
    let mut fixture = Fixture::new();

    let refused = run(
        &mut fixture,
        "create",
        json!({ "name": "Git tab", "description": "", "markdown": "", "sources": [{ "kind": "url", "url": "example.com" }] }),
    )
    .expect_err("not a URL");
    let unknown = run(
        &mut fixture,
        "create",
        json!({ "name": "Git tab", "description": "", "markdown": "", "sources": [{ "kind": "video" }] }),
    )
    .expect_err("no such kind");

    assert!(
        refused.starts_with("source 1 (url \"example.com\") is not valid: a URL must start with http:// or https:// and name a host"),
        "{refused}"
    );
    assert!(
        unknown.starts_with("invalid arguments: source 1 is not a file ({\"kind\":\"file\",\"path\":…}), a url"),
        "{unknown}"
    );
}

/// The errors the model sees, word for word (wiki: Wiki plugin › Errors).
#[test]
fn a_refusal_is_a_tool_error_with_the_message() {
    let mut fixture = Fixture::new();
    run(&mut fixture, "create", json!({ "name": "Git tab", "description": "", "markdown": "" })).expect("created");

    let blank = run(&mut fixture, "create", json!({ "name": " ", "description": "", "markdown": "" }));
    let unknown = run(&mut fixture, "delete", json!({ "id": "nope" }));
    let no_id = run(&mut fixture, "update", json!({ "name": "x" }));
    let taken = run(&mut fixture, "create", json!({ "name": "git tab", "description": "", "markdown": "" }));
    let wrong_type = run(&mut fixture, "create", json!({ "name": 3, "description": "", "markdown": "" }));
    let climbing = run(
        &mut fixture,
        "create",
        json!({ "name": "x", "description": "", "markdown": "", "dir": "a/../b" }),
    );

    assert_eq!(blank, Err("doc name must not be empty".to_owned()));
    assert_eq!(unknown, Err("no doc has id nope".to_owned()));
    assert_eq!(no_id, Err("id is required: the page's id, as list gives it".to_owned()));
    assert_eq!(taken, Err("another page is already named \"Git tab\"".to_owned()));
    assert!(wrong_type.expect_err("not a string").starts_with("invalid arguments: "));
    assert_eq!(
        climbing,
        Err("a doc's folder must be a relative path like backend/api, without .., a drive (C:) or a leading / or \\, got \"a/../b\"".to_owned())
    );
}

/// `create` and `update` share the folder's validation: an absolute folder is refused by both.
#[test]
fn an_absolute_folder_is_refused_by_create_and_update() {
    let mut fixture = Fixture::new();
    let created = run(&mut fixture, "create", json!({ "name": "Git tab", "description": "", "markdown": "" })).expect("created");
    let id = created["id"].as_str().expect("an id").to_owned();

    // `./C:/x` and `a/./../C:/x` hide their drive behind segments the normaliser drops or refuses.
    for dir in ["C:\\Windows\\Temp\\qaesc", "/abs", "\\\\server\\share", "./C:/x", ".\\c:\\x", "a/../C:/x"] {
        let on_create = run(&mut fixture, "create", json!({ "name": "x", "description": "", "markdown": "", "dir": dir }));
        let on_update = run(&mut fixture, "update", json!({ "id": id, "dir": dir }));
        for refused in [on_create, on_update] {
            let message = refused.expect_err(dir);
            assert!(message.starts_with("a doc's folder must be a relative path"), "{message}");
        }
    }
    // Nothing was stored with a drive: the next listing still reads the docs.
    let listed = run(&mut fixture, "list", json!({})).expect("listed");
    assert_eq!(listed["docs"].as_array().expect("docs").len(), 1);
    assert_eq!(listed["docs"][0]["dir"], "");
}

#[test]
fn a_name_over_the_limit_is_refused_by_create() {
    let mut fixture = Fixture::new();
    let long = run(&mut fixture, "create", json!({ "name": "a".repeat(400), "description": "", "markdown": "" }));
    assert_eq!(long, Err("a doc's name must be at most 200 characters".to_owned()));
}
