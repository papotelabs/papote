//! What `git.show_changes` refuses, **See diff** in a conversation's menu (`conversation.diff`) for
//! each place a conversation works in, and the Review screen's address (`show::route`) against the
//! fixture the views' tests read too (`test/fixtures/reviewRoutes.json`).

use serde_json::{Value, json};

use super::finish_tests::{end, ended, lab};
use super::review_worktree_tests::edit_record;
use super::show_tool_tests::{both, show};
use super::{Rig, TempDir, handler, plugin, sh, write};
use crate::review::{folder_of, parse_source};
use crate::{handlers, show as shown, show_tool};

fn refusal(p: &mut Rig, arguments: Value) -> String {
    show(p, arguments, None).unwrap_err()
}

#[test]
fn a_folder_that_cannot_be_shown_is_refused_with_what_to_give() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = both(&mut p, &lab);
    let outside = lab.path().display().to_string();
    for folder in ["../fix", "/etc", "C:\\Windows", ".papote/work", "src/app", "FIX", "", outside.as_str()] {
        let refused = refusal(&mut p, json!({ "folder": folder }));
        assert!(refused.contains("is not a folder Git can show: give `.` for the main checkout"), "{folder:?}: {refused}");
    }
    assert!(refusal(&mut p, json!({ "folder": 7 })).contains("folder"));

    // No worktree of that name: the ones there are, by name and conversation.
    let refused = refusal(&mut p, json!({ "folder": "nope" }));
    assert_eq!(
        refused,
        "there is no worktree .papote/work/nope. The worktrees now: fix (“Fix”). Give folder `.` for the main checkout, or show: commit with a commit it made"
    );

    // The conversation works in a folder that is neither: refused, never taken for the main checkout.
    write(&lab.ws(), "src/x.txt", "x\n");
    let elsewhere = show(&mut p, json!({}), Some(&lab.ws().join("src"))).unwrap_err();
    assert!(elsewhere.contains("works in src, which is neither the main checkout nor a conversation's worktree"), "{elsewhere}");
    let beyond = show(&mut p, json!({}), Some(&lab.path().join("data"))).unwrap_err();
    assert!(beyond.contains("cannot be placed inside the workspace"), "{beyond}");
    // Naming the folder is enough then.
    assert!(show(&mut p, json!({ "folder": "." }), Some(&lab.path().join("data"))).is_ok());

    // Its worktree was removed when its conversation ended: said, and the main checkout still shows.
    sh(&wt, &["reset", "-q", "--hard"]);
    sh(&wt, &["clean", "-q", "-fd"]);
    ended(&end(&mut p, "discard", json!({ "understand": true })));
    let refused = refusal(&mut p, json!({ "folder": "fix" }));
    assert!(refused.starts_with("the worktree .papote/work/fix was removed when its conversation ended"), "{refused}");
    assert!(refused.contains("No conversation has a worktree now. Give folder `.`"), "{refused}");
    assert!(show(&mut p, json!({ "folder": "." }), Some(&wt)).is_ok());
}

#[test]
fn what_does_not_name_a_change_is_refused() {
    let lab = lab();
    let mut p = plugin(&lab);
    both(&mut p, &lab);
    for (arguments, said) in [
        (json!({ "show": "all" }), "show must be uncommitted, branch or commit, not all"),
        (json!({ "file": "a.txt" }), "file"),
        (json!({ "show": "uncommitted", "base": "main" }), "base and head does not go with show: uncommitted"),
        (json!({ "show": "uncommitted", "rev": "HEAD" }), "rev does not go with show: uncommitted"),
        (json!({ "show": "branch", "rev": "HEAD" }), "rev does not go with show: branch, which takes no revision: use show: commit"),
        (json!({ "show": "commit", "head": "main" }), "base and head does not go with show: commit"),
        (json!({ "rev": "HEAD", "base": "main" }), "base and head does not go with show: commit"),
        (json!({ "base": "nope" }), "base nope is not a branch, a tag or a commit of this repository"),
        (json!({ "base": "main", "head": "nope" }), "head nope is not a branch, a tag or a commit of this repository"),
        (json!({ "base": "--all" }), "base:"),
        (json!({ "rev": "nope" }), "nope is not a commit of this repository: give a branch, a tag or a commit hash"),
        (json!({ "rev": "--all" }), "revision"),
        (json!({ "path": "../a.txt" }), "leaves the repository's top"),
        (json!({ "path": "/a.txt" }), "is absolute"),
        (json!({ "path": 3 }), "path"),
    ] {
        let refused = refusal(&mut p, arguments.clone());
        assert!(refused.contains(said), "{arguments}: {refused}");
    }
    // The repository's first commit has no parent: it is shown against the empty tree.
    let (first, _) = show(&mut p, json!({ "show": "commit" }), None).unwrap();
    assert_eq!(first["base"], crate::compare::EMPTY_TREES[0], "{first}");
    assert!(first["compared"].as_str().unwrap().ends_with("(First), the repository's first, against nothing"), "{first}");
}

#[test]
fn a_file_that_is_not_in_the_change_is_refused_naming_some_that_are() {
    let lab = lab();
    let mut p = plugin(&lab);
    both(&mut p, &lab);
    assert_eq!(
        refusal(&mut p, json!({ "path": "b.txt" })),
        "b.txt is not one of the 2 files changed (the uncommitted changes of the main checkout). Changed: a.txt, m.txt. Give one of them as path, or leave path out"
    );
    for n in 0..5 {
        write(&lab.ws(), &format!("n{n}.txt"), "n\n");
    }
    let refused = refusal(&mut p, json!({ "path": "zz.txt" }));
    assert!(
        refused.contains("is not one of the 7 files changed") && refused.contains("Changed: a.txt, m.txt, n0.txt, n1.txt, n2.txt and 2 more."),
        "{refused}"
    );
}

#[test]
fn a_repository_with_nothing_to_compare_is_refused() {
    // No commit yet.
    let empty = TempDir::new();
    sh(&empty.ws(), &["init", "-q"]);
    let mut p = plugin(&empty);
    assert_eq!(refusal(&mut p, json!({})), "the main checkout has no commit yet: there is nothing to compare");
    let context = json!({ "conversation": "c_1", "title": "Fix", "workPlace": "workspace" });
    assert_eq!(handler(&mut p, shown::MENU, json!({ "context": context })).unwrap_err(), "The repository has no commit yet: there is nothing to compare.");

    // Not a repository.
    let bare = TempDir::new();
    let mut p = plugin(&bare);
    assert!(refusal(&mut p, json!({})).contains("not a Git repository"));
    assert!(handler(&mut p, shown::MENU, json!({ "context": context })).unwrap_err().contains("not a Git repository"));

    // Two branches with no common history.
    let lab = lab();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "--orphan", "lone"]);
    sh(&ws, &["commit", "-q", "-m", "Lone"]);
    let mut p = plugin(&lab);
    let refused = refusal(&mut p, json!({ "base": "main", "head": "lone" }));
    assert!(refused.contains("main and lone have no common history"), "{refused}");
    let refused = refusal(&mut p, json!({ "base": "main" }));
    assert!(refused.contains("have no common history"), "{refused}");
}

fn menu(p: &mut Rig, context: Value) -> Result<Value, String> {
    let params = json!({ "workspace": "w", "place": "conversation/item", "context": context, "item": "see-diff" });
    handler(p, shown::MENU, params).map(|answer| {
        assert_eq!(answer.as_object().unwrap().len(), 1, "{answer}");
        answer["route"].clone()
    })
}

fn context(place: &str, folder: Option<&str>) -> Value {
    let mut context = json!({ "conversation": "c_1", "title": "Fix", "workPlace": place });
    if let Some(folder) = folder {
        context["folder"] = json!(folder);
    }
    context
}

#[test]
fn see_diff_opens_the_review_of_where_the_conversation_works() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = both(&mut p, &lab);
    let branch = json!({
        "tab": "git", "path": [], "pane": "review",
        "query": { "view": "review", "kind": "branches", "base": "main", "head": "papote/fix", "uncommitted": "1", "folder": "fix" },
    });
    // Its own worktree, one it shares with another conversation, the folder as Windows writes it.
    assert_eq!(menu(&mut p, context("own", Some(".papote/work/fix"))).unwrap(), branch);
    assert_eq!(menu(&mut p, json!({ "conversation": "c_2", "title": "Other", "workPlace": "shared", "folder": ".papote/work/fix" })).unwrap(), branch);
    assert_eq!(menu(&mut p, context("own", Some(".papote\\work\\fix\\"))).unwrap(), branch);
    // The workspace folder: the main checkout's uncommitted changes, whatever folder is sent along.
    let main = json!({ "tab": "git", "path": [], "pane": "review", "query": { "view": "review", "kind": "folder", "base": "HEAD" } });
    assert_eq!(menu(&mut p, context("workspace", None)).unwrap(), main);
    assert_eq!(menu(&mut p, context("workspace", Some(".papote/work/fix"))).unwrap(), main);

    // A worktree on no branch is compared by its commit.
    sh(&wt, &["checkout", "-q", "--detach"]);
    let tip = sh(&wt, &["rev-parse", "HEAD"]);
    assert_eq!(menu(&mut p, context("own", Some(".papote/work/fix"))).unwrap()["query"]["head"], json!(tip));
}

#[test]
fn see_diff_refuses_plainly_what_it_cannot_show() {
    let lab = lab();
    let mut p = plugin(&lab);
    both(&mut p, &lab);
    let outside = lab.path().display().to_string();
    for (context, said) in [
        (context("own-pending", None), "This conversation has no worktree yet"),
        (context("own-pending", Some(".papote/work/fix")), "This conversation has no worktree yet"),
        (context("own", Some(".papote/work/nope")), "The worktree of this conversation (.papote/work/nope) was removed"),
        (context("shared", Some("src")), "This conversation works in src, which is not a worktree Git made"),
        (context("own", Some("../fix")), "which is not a worktree Git made"),
        (context("own", Some(".papote/work/fix/sub")), "which is not a worktree Git made"),
        (context("own", Some(".papote/work/../..")), "which is not a worktree Git made"),
        (context("own", Some(outside.as_str())), "which is not a worktree Git made"),
        (context("own", None), "Git was not told which folder this conversation works in"),
        (json!({ "conversation": "c_1", "workPlace": "own", "folder": 7 }), "Git was not told which folder"),
        (context("elsewhere", Some(".papote/work/fix")), "Git was not told where this conversation works"),
        (json!({ "conversation": "c_1" }), "Git was not told where this conversation works"),
        (json!({ "workPlace": "workspace" }), "Git was not told which conversation this is"),
        (json!({ "conversation": "", "workPlace": "workspace" }), "Git was not told which conversation this is"),
        (json!({ "conversation": 4, "workPlace": "workspace" }), "Git was not told which conversation this is"),
        (json!({ "conversation": "c\n1", "workPlace": "workspace" }), "Git was not told which conversation this is"),
        (json!({ "conversation": "c".repeat(201), "workPlace": "workspace" }), "Git was not told which conversation this is"),
        (Value::Null, "Git was not told which conversation this is"),
    ] {
        let refused = menu(&mut p, context.clone()).unwrap_err();
        assert!(refused.contains(said), "{context}: {refused}");
    }
    assert!(handler(&mut p, shown::MENU, json!({})).is_err());

    // No base to compare a worktree with: said in the person's words, with where to pick one.
    edit_record(&lab, |entry| *entry = json!({ "conversation": "c_1", "title": "Fix" }));
    sh(&lab.ws(), &["branch", "-q", "-m", "trunk"]);
    let refused = menu(&mut p, context("own", Some(".papote/work/fix"))).unwrap_err();
    assert_eq!(refused, "Git found no branch to compare this conversation's work with: pick the two sides in the Git tab's Review pane.");
}

#[test]
fn the_route_is_the_one_the_views_read_and_write() {
    let cases: Value = serde_json::from_str(include_str!("../../../test/fixtures/reviewRoutes.json")).unwrap();
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 7);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let source = parse_source(&case["source"]).unwrap();
        let folder = folder_of(case).unwrap();
        let path = case["path"].as_str().filter(|p| !p.is_empty());
        assert_eq!(shown::route(&source, folder.as_deref(), path), case["route"], "{name}");
    }
    // A pull request reads no folder; a path's empty segments never reach the address.
    let pull = parse_source(&json!({ "kind": "pr", "number": 3 })).unwrap();
    assert!(shown::route(&pull, Some("fix"), None)["query"].get("folder").is_none());
    assert_eq!(shown::route(&pull, None, Some("/a//b.txt/"))["path"], json!(["a", "b.txt"]));
}

#[test]
fn the_manifest_declares_the_tool_its_card_and_the_menu_item() {
    let manifest: Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    assert_eq!(manifest["tools"][show_tool::NAME], json!({}), "read-only: no size, so it never asks");
    let cards = manifest["contribute"]["conversation.card"].as_array().unwrap();
    assert_eq!(cards, &[json!({ "kind": show_tool::CARD, "view": "dist/views/changesCard.js" })]);
    let items = manifest["contribute"]["shell.menu"].as_array().unwrap();
    let item = items.iter().find(|item| item["place"] == "conversation/item").unwrap();
    assert_eq!((item["handler"].as_str(), item["title"].as_str()), (Some(shown::MENU), Some("See diff")), "{item}");
    assert!(handlers::NAMES.contains(&shown::MENU));
    // An older core refuses the menu place and the route's `pane`: the manifest keeps the plugin off it
    // (0.1.17 is out; dev's own 0.2.0-beta.1 is in, so not a later beta).
    assert_eq!(manifest["papote"], ">=0.2.0-beta.1");
    // Sorted: an object keeps its keys in order only under serde_json's `preserve_order`.
    let mut properties = show_tool::schema()["inputSchema"]["properties"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    let mut keys = show_tool::KEYS.to_vec();
    properties.sort_unstable();
    keys.sort_unstable();
    assert_eq!(properties, keys);
}
