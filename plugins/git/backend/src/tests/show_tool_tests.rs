//! `git.show_changes` through the protocol on real temporary repositories: which folder and which
//! change it shows, its card, and its answers when nothing changed. Its refusals are in
//! `show_refusal_tests.rs`.

use std::path::Path;

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::finish_tests::{lab, worktree};
use super::review_worktree_tests::edit_record;
use super::{Rig, TempDir, plugin, sh, write};

/// Calls the tool as a conversation working in `folder` (None: the call names no working folder);
/// answers its JSON and its card (`null` when it showed none), or Err with its error's text.
pub fn show(p: &mut Rig, arguments: Value, folder: Option<&Path>) -> Result<(Value, Value), String> {
    let meta = folder.map_or_else(|| json!({}), |f| json!({ "papote/workingFolder": f.display().to_string() }));
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "show_changes", "arguments": arguments, "_meta": meta } });
    let answer: Value = serde_json::from_str(&p.handle(&message.to_string()).unwrap()).unwrap();
    let result = &answer["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_owned();
    if result["isError"] == json!(true) {
        return Err(text);
    }
    Ok((serde_json::from_str(&text).unwrap(), result["_meta"]["papote/card"].clone()))
}

/// The main checkout with two uncommitted files (`a.txt` changed, `m.txt` new) and the worktree
/// `fix` with one commit (`b.txt`) and one uncommitted file (`w.txt`). Answers the worktree's folder.
pub fn both(p: &mut Rig, lab: &TempDir) -> std::path::PathBuf {
    let wt = worktree(p, lab);
    write(&lab.ws(), "a.txt", "one\n2\nthree\n");
    write(&lab.ws(), "m.txt", "main\n");
    commit(&wt, "b.txt", "b\n", "Add b");
    write(&wt, "w.txt", "w\n");
    wt
}

fn query(card: &Value) -> &Value {
    &card["data"]["route"]["query"]
}

const MAIN: [&str; 3] = [".", "uncommitted", "the uncommitted changes of the main checkout"];
const FIX: [&str; 3] = [".papote/work/fix", "branch", "papote/fix with its uncommitted changes, against main, in the worktree .papote/work/fix"];

fn said(answer: &Value) -> [&str; 3] {
    ["folder", "show", "compared"].map(|key| answer[key].as_str().unwrap())
}

#[test]
fn the_folder_is_the_one_the_call_works_in_and_each_folder_shows_its_own_change() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = both(&mut p, &lab);

    // From the main checkout: its uncommitted changes.
    let (answer, card) = show(&mut p, json!({}), None).unwrap();
    assert_eq!(said(&answer), MAIN, "{answer}");
    assert_eq!((&answer["files"], &answer["added"], &answer["removed"], &answer["card"]), (&json!(2), &json!(2), &json!(1), &json!(true)), "{answer}");
    assert_eq!(
        (&answer["base"], &answer["head"], &answer["uncommitted"], &answer["conversation"]),
        (&json!("HEAD"), &json!("main"), &json!(true), &Value::Null)
    );
    assert!(answer["message"].as_str().unwrap().contains("Nothing was opened"), "{answer}");
    assert_eq!(card["kind"], "changes");
    assert_eq!(card["data"]["route"], json!({ "tab": "git", "path": [], "query": { "view": "review", "kind": "folder", "base": "HEAD" }, "pane": "review" }));
    assert_eq!(card["data"]["folder"], json!({ "slug": null, "title": null }));
    assert_eq!(
        card["fallback"],
        "Changes to see: the uncommitted changes of the main checkout (2 files changed, +2 −1). Open the Git tab's Review pane to read them."
    );

    // From the worktree: its branch with its uncommitted work, against what it started from.
    let (answer, card) = show(&mut p, json!({}), Some(&wt)).unwrap();
    assert_eq!(said(&answer), FIX, "{answer}");
    assert_eq!(
        (&answer["files"], &answer["conversation"], &answer["base"], &answer["head"]),
        (&json!(2), &json!("Fix"), &json!("main"), &json!("papote/fix")),
        "{answer}"
    );
    assert_eq!(query(&card), &json!({ "view": "review", "kind": "branches", "base": "main", "head": "papote/fix", "uncommitted": "1", "folder": "fix" }));
    let data = &card["data"];
    assert_eq!(
        (&data["v"], &data["folder"], &data["files"], &data["cut"]),
        (&json!(1), &json!({ "slug": "fix", "title": "Fix" }), &json!(2), &json!(false)),
        "{data}"
    );

    // The change made in the main checkout, asked from the worktree.
    let (answer, _) = show(&mut p, json!({ "folder": "." }), Some(&wt)).unwrap();
    assert_eq!(said(&answer), MAIN, "{answer}");
}

#[test]
fn a_folder_is_named_in_each_form() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = both(&mut p, &lab);
    for folder in [".papote/work/fix", "fix", ".papote\\work\\fix", "./.papote/work/fix/", " fix "] {
        let (answer, card) = show(&mut p, json!({ "folder": folder }), None).unwrap();
        assert_eq!(said(&answer), FIX, "{folder}");
        assert_eq!(query(&card)["folder"], "fix", "{folder}");
    }
    for folder in [".", "./", " . "] {
        let (answer, card) = show(&mut p, json!({ "folder": folder }), Some(&wt)).unwrap();
        assert_eq!(said(&answer), MAIN, "{folder}");
        assert!(query(&card).get("folder").is_none(), "{folder}");
    }
}

#[test]
fn each_kind_of_change_is_shown_as_its_own_source() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = both(&mut p, &lab);

    // A worktree's uncommitted changes alone.
    let (answer, card) = show(&mut p, json!({ "folder": "fix", "show": "uncommitted" }), None).unwrap();
    assert_eq!((&answer["files"], &answer["compared"]), (&json!(1), &json!("the uncommitted changes of the worktree .papote/work/fix")), "{answer}");
    assert_eq!(query(&card), &json!({ "view": "review", "kind": "folder", "base": "HEAD", "folder": "fix" }));

    // The main checkout's branch against a base: a folder source, which reads no other folder.
    sh(&lab.ws(), &["checkout", "-q", "-b", "topic"]);
    commit(&lab.ws(), "c.txt", "c\n", "Add c");
    let (answer, card) = show(&mut p, json!({ "show": "branch" }), None).unwrap();
    assert_eq!(
        (&answer["files"], &answer["compared"]),
        (&json!(3), &json!("topic with its uncommitted changes, against main, in the main checkout")),
        "{answer}"
    );
    assert_eq!(query(&card), &json!({ "view": "review", "kind": "folder", "base": "main" }));

    // Another branch named as head: committed work only, and no folder. `base` alone means branch.
    let (answer, card) = show(&mut p, json!({ "base": "main", "head": "papote/fix" }), None).unwrap();
    assert_eq!(
        (&answer["files"], &answer["show"], &answer["compared"], &answer["uncommitted"]),
        (&json!(1), &json!("branch"), &json!("papote/fix against main"), &json!(false)),
        "{answer}"
    );
    assert_eq!(query(&card), &json!({ "view": "review", "kind": "branches", "base": "main", "head": "papote/fix" }));
    let (answer, _) = show(&mut p, json!({ "base": "topic" }), Some(&wt)).unwrap();
    assert_eq!(answer["compared"], "papote/fix with its uncommitted changes, against topic, in the worktree .papote/work/fix");

    // One commit against its parent, both full hashes: `rev` alone means commit.
    let (tip, parent) = (sh(&wt, &["rev-parse", "HEAD"]), sh(&wt, &["rev-parse", "HEAD^"]));
    for (arguments, folder) in [(json!({ "rev": "papote/fix" }), None), (json!({ "show": "commit" }), Some(wt.as_path()))] {
        let (answer, card) = show(&mut p, arguments, folder).unwrap();
        assert_eq!(
            (&answer["show"], &answer["base"], &answer["head"], &answer["files"]),
            (&json!("commit"), &json!(parent), &json!(tip), &json!(1)),
            "{answer}"
        );
        assert_eq!(answer["compared"], format!("commit {} (Add b) against its parent {}", &tip[..7], &parent[..7]));
        assert_eq!(query(&card), &json!({ "view": "review", "kind": "branches", "base": parent, "head": tip }));
        assert_eq!(card["data"]["subject"], "Add b");
    }

    // A worktree on no branch is shown by its commit.
    sh(&wt, &["checkout", "-q", "--detach"]);
    let (answer, card) = show(&mut p, json!({}), Some(&wt)).unwrap();
    assert_eq!((&answer["head"], &query(&card)["head"]), (&json!(tip), &json!(tip)), "{answer}");
    assert!(answer["compared"].as_str().unwrap().starts_with(&format!("{} with its uncommitted changes", &tip[..7])), "{answer}");
}

fn base_of(p: &mut Rig, wt: &Path) -> Result<String, String> {
    show(p, json!({}), Some(wt)).map(|(answer, _)| answer["base"].as_str().unwrap().to_owned())
}

#[test]
fn the_base_is_what_the_worktree_started_from_then_the_default_branch() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let wt = both(&mut p, &lab);
    let start = sh(&ws, &["rev-parse", "main"]);
    assert_eq!(base_of(&mut p, &wt).unwrap(), "main");

    // The branch it started from is gone, or was never kept: the commit it started from.
    edit_record(&lab, |entry| entry["baseBranch"] = json!("gone"));
    assert_eq!(base_of(&mut p, &wt).unwrap(), start);
    edit_record(&lab, |entry| {
        entry.as_object_mut().unwrap().remove("baseBranch");
    });
    assert_eq!(base_of(&mut p, &wt).unwrap(), start);

    // Neither: the first of main, master, develop and dev there is.
    edit_record(&lab, |entry| {
        entry.as_object_mut().unwrap().remove("base");
    });
    sh(&ws, &["branch", "-q", "develop"]);
    assert_eq!(base_of(&mut p, &wt).unwrap(), "main");

    // The branch origin names as its default comes first: the remote-tracking one, then the local.
    sh(&ws, &["update-ref", "refs/remotes/origin/dev", "HEAD"]);
    sh(&ws, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/dev"]);
    assert_eq!(base_of(&mut p, &wt).unwrap(), "origin/dev");
    sh(&ws, &["branch", "-q", "dev"]);
    assert_eq!(base_of(&mut p, &wt).unwrap(), "dev");

    // None of them: refused, saying to name one.
    sh(&ws, &["symbolic-ref", "-d", "refs/remotes/origin/HEAD"]);
    sh(&ws, &["update-ref", "-d", "refs/remotes/origin/dev"]);
    sh(&ws, &["branch", "-q", "-D", "dev", "develop"]);
    sh(&ws, &["branch", "-q", "-m", "trunk"]);
    let refused = base_of(&mut p, &wt).unwrap_err();
    assert!(refused.starts_with("there is no branch to compare with") && refused.ends_with("Name the base with `base`"), "{refused}");
    let (answer, _) = show(&mut p, json!({ "base": "trunk" }), Some(&wt)).unwrap();
    assert_eq!(answer["base"], "trunk");
}

#[test]
fn nothing_changed_is_said_without_a_card() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    let nothing = |p: &mut Rig, arguments: Value, folder: Option<&Path>| {
        let (answer, card) = show(p, arguments, folder).unwrap();
        assert_eq!((&answer["card"], &answer["files"], &card), (&json!(false), &json!(0), &Value::Null), "{answer}");
        answer["message"].as_str().unwrap().to_owned()
    };
    assert_eq!(
        nothing(&mut p, json!({}), None),
        "Nothing changed: the main checkout has no uncommitted change. No card was shown: tell the person there is nothing to see."
    );
    assert!(nothing(&mut p, json!({}), Some(&wt)).contains("papote/fix has no change against main, committed or not, in the worktree .papote/work/fix"));
    assert!(nothing(&mut p, json!({ "base": "main", "head": "papote/fix" }), None).contains("papote/fix has no change against main."));
    sh(&wt, &["commit", "-q", "--allow-empty", "-m", "Empty"]);
    let (tip, parent) = (sh(&wt, &["rev-parse", "HEAD"]), sh(&wt, &["rev-parse", "HEAD^"]));
    let said = nothing(&mut p, json!({ "show": "commit" }), Some(&wt));
    assert!(said.contains(&format!("commit {} changes no file against its parent {}", &tip[..7], &parent[..7])), "{said}");
}

#[test]
fn a_file_of_the_change_is_selected_even_past_the_list_limit() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = both(&mut p, &lab);
    write(&wt, "docs/read me.md", "read\n");
    // The list the views draw is cut at one file: the tool still counts and checks them all.
    p.plugin.limits.max_status_files = 1;
    for (path, segments) in [("w.txt", json!(["w.txt"])), ("docs/read me.md", json!(["docs", "read me.md"])), ("./b.txt", json!(["b.txt"]))] {
        let (answer, card) = show(&mut p, json!({ "path": path }), Some(&wt)).unwrap();
        let plain = path.trim_start_matches("./");
        assert_eq!(
            (&answer["files"], &answer["path"], &card["data"]["path"], &card["data"]["route"]["path"]),
            (&json!(3), &json!(plain), &json!(plain), &segments),
            "{answer}"
        );
        assert!(card["fallback"].as_str().unwrap().contains(&format!(", opening on {plain})")), "{card}");
    }
    let (answer, card) = show(&mut p, json!({}), Some(&wt)).unwrap();
    assert_eq!((&answer["path"], &card["data"]["path"], &card["data"]["route"]["path"]), (&Value::Null, &Value::Null, &json!([])));
}
