//! The handler `gutter`, Git's blame markers in Files' editor, through the protocol on real
//! temporary repositories, as the core's `slot.call` sends it: `{ workspace, slot, args }`.

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::{NativeHost, Rig, plugin, repo, sh, write};
use crate::gutter::{MAX_MARKERS, conversation_link, marker, markers};
use crate::host::RunError;
use crate::plugin::GitPlugin;

/// Calls `gutter` for `path`; its items, or Err with the error's message.
fn gutter(p: &mut Rig, path: &str) -> Result<Vec<Value>, String> {
    let params = json!({ "workspace": "lab", "slot": "files.editor.gutter", "args": { "path": path, "language": "plaintext", "version": "v1", "rev": 0 } });
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "gutter", "params": params });
    let answer: Value = serde_json::from_str(&p.handle(&message.to_string()).unwrap()).unwrap();
    match answer.get("result") {
        Some(result) => Ok(result["items"].as_array().unwrap().clone()),
        None => Err(answer["error"]["message"].as_str().unwrap().to_owned()),
    }
}

/// `a.txt`: line 1 from First, line 2 from an agent's commit with the trailer, line 3 from First.
fn agent_repo() -> super::TempDir {
    let lab = repo();
    write(&lab.ws(), "a.txt", "one\ntwo by agent\nthree\n");
    sh(&lab.ws(), &["commit", "-q", "-am", "Agent change\n\nPapote-Conversation: conv-42"]);
    lab
}

#[test]
fn one_marker_per_row_its_tone_saying_who_wrote_it() {
    let lab = agent_repo();
    let items = gutter(&mut plugin(&lab), "a.txt").unwrap();
    let lines: Vec<(u64, &str, &str)> = items.iter().map(|i| (i["line"].as_u64().unwrap(), i["tone"].as_str().unwrap(), i["icon"].as_str().unwrap())).collect();
    assert_eq!(lines, [(1, "neutral", "circle"), (2, "primary", "message-square"), (3, "neutral", "circle")]);
    assert_eq!(items[1]["action"], json!({ "link": "/w/lab/files/a.txt?c=conv-42" }));
    // No commit route in the Git tab yet: a person's commit opens a card with its facts, no link.
    let card = &items[0]["action"]["card"];
    assert!(card["title"].as_str().unwrap().contains("First"), "{card}");
    assert!(card["text"].as_str().unwrap().contains("Ada"), "{card}");
    assert!(card.get("items").is_none() && items[0]["action"].get("link").is_none());
    let title = items[1]["title"].as_str().unwrap();
    assert!(title.starts_with("Last change: ") && title.contains("Agent change") && title.contains("Ada") && title.contains("2026-11-20 10:00"), "{title}");
    assert!(title.contains("conversation conv-42"), "{title}");
}

#[test]
fn uncommitted_lines_are_marked_on_the_saved_file() {
    let lab = agent_repo();
    write(&lab.ws(), "a.txt", "one\ntwo by agent\nthree\nfour\nfive\n");
    let items = gutter(&mut plugin(&lab), "a.txt").unwrap();
    let last = items.last().unwrap();
    assert_eq!((last["line"].clone(), last["tone"].clone(), last["icon"].clone()), (json!(4), json!("warning"), json!("pencil")));
    assert!(last["title"].as_str().unwrap().contains("lines 4 to 5"));
}

#[test]
fn a_file_above_max_blame_kb_says_too_large_on_line_one() {
    let lab = repo();
    write(&lab.ws(), "big.txt", &"x\n".repeat(2000));
    sh(&lab.ws(), &["add", "big.txt"]);
    sh(&lab.ws(), &["commit", "-q", "-m", "Big"]);
    let mut p = plugin(&lab);
    p.plugin.limits.apply(&json!({ "maxBlameKB": 2 }));
    let items = gutter(&mut p, "big.txt").unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!((items[0]["line"].clone(), items[0]["tone"].clone()), (json!(1), json!("warning")));
    assert!(items[0]["title"].as_str().unwrap().contains("too large to blame"));
}

#[test]
fn nothing_to_blame_answers_no_marker() {
    let lab = repo();
    write(&lab.ws(), "new.txt", "not added\n");
    let mut p = plugin(&lab);
    assert_eq!(gutter(&mut p, "new.txt").unwrap(), Vec::<Value>::new(), "untracked");
    assert_eq!(gutter(&mut p, "missing.txt").unwrap(), Vec::<Value>::new(), "not on disk");
    assert!(gutter(&mut p, "../out.txt").unwrap_err().contains(".."), "a path out of the repository is refused");

    let lab = super::TempDir::new();
    write(&lab.ws(), "a.txt", "no repository\n");
    assert_eq!(gutter(&mut plugin(&lab), "a.txt").unwrap(), Vec::<Value>::new(), "not a repository");

    let lab = super::TempDir::new();
    sh(&lab.ws(), &["init", "-q"]);
    write(&lab.ws(), "a.txt", "unborn\n");
    assert_eq!(gutter(&mut plugin(&lab), "a.txt").unwrap(), Vec::<Value>::new(), "no commits yet");

    let lab = repo();
    let mut host = NativeHost::new(&lab);
    host.refuse = Some(RunError::ProgramMissing("git".to_owned()));
    assert_eq!(gutter(&mut Server::new(GitPlugin::new(Box::new(host))), "a.txt").unwrap(), Vec::<Value>::new(), "git missing");
}

#[test]
fn markers_are_capped_and_a_conversation_id_is_checked_before_it_is_a_link() {
    let row =
        |n: u64| json!({ "start": n, "end": n, "commit": "abc1234", "summary": "s", "author": "a", "date": "2026-01-02T03:04:05+00:00", "conversation": null });
    let rows: Vec<Value> = (1..=MAX_MARKERS as u64 + 10).map(row).collect();
    assert_eq!(markers(&rows, "lab", "a.txt").len(), MAX_MARKERS);
    let mut odd = row(1);
    odd["conversation"] = json!("../settings?x=1");
    let item = marker(&odd, "lab", "a.txt");
    assert_eq!(item["tone"], "neutral");
    assert!(item["action"].get("link").is_none(), "an id the address cannot carry is no link");
    assert_eq!(item["action"]["card"]["title"], "Last change: abc1234 · s");
    assert_eq!(item["title"], "Last change: abc1234 · s · a · 2026-01-02 03:04 · line 1");
}

#[test]
fn the_link_keeps_the_file_open_with_the_conversation_beside_it() {
    assert_eq!(conversation_link("dev", "src/a b#?.ts", "c_1"), "/w/dev/files/src/a%20b%23%3F.ts?c=c_1");
    assert_eq!(conversation_link("dév", "a.txt", "c_1"), "/c/c_1", "a slug the address cannot carry: the conversation alone");
    assert_eq!(conversation_link("", "a.txt", "c_1"), "/c/c_1");
}
