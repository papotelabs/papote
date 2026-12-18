//! The record of who wrote the uncommitted lines (`owners.rs`): the shifting of ranges, an
//! overwrite, the bounds, and the record an agent's `edit` and `write` leave in `.git`.

use super::Ws;
use crate::owners::{Hunk, KEEP_SECS, MAX_FILES, MAX_RANGES, Owned, Store, apply, conversation_of, hunk_of, prune};
use serde_json::{Value, json};

fn owned(c: &str, start: u32, end: u32, at: u64) -> Owned {
    Owned {
        conversation: c.to_owned(),
        start,
        end,
        at,
    }
}

fn spans(ranges: &[Owned]) -> Vec<(&str, u32, u32)> {
    ranges.iter().map(|r| (r.conversation.as_str(), r.start, r.end)).collect()
}

#[test]
fn a_hunk_is_what_the_two_texts_do_not_share_at_the_ends() {
    assert_eq!(hunk_of("a\nb\nc\n", "a\nb\nc\n"), None);
    assert_eq!(
        hunk_of("a\nb\nc\n", "a\nB\nc\n"),
        Some(Hunk {
            start: 2,
            removed: 1,
            added: 1
        })
    );
    assert_eq!(
        hunk_of("a\nc\n", "a\nb\nb2\nc\n"),
        Some(Hunk {
            start: 2,
            removed: 0,
            added: 2
        })
    );
    assert_eq!(
        hunk_of("a\nb\nc\n", "a\nc\n"),
        Some(Hunk {
            start: 2,
            removed: 1,
            added: 0
        })
    );
    assert_eq!(
        hunk_of("", "x\ny\n"),
        Some(Hunk {
            start: 1,
            removed: 0,
            added: 2
        })
    );
    // The last line gaining its line break is a change of that line.
    assert_eq!(
        hunk_of("a\nb", "a\nb\n"),
        Some(Hunk {
            start: 2,
            removed: 1,
            added: 1
        })
    );
}

#[test]
fn an_insertion_above_moves_a_range_and_one_inside_cuts_it_in_two() {
    let mut r = vec![owned("c_1", 5, 8, 10)];
    apply(
        &mut r,
        Hunk {
            start: 1,
            removed: 0,
            added: 3,
        },
        "c_2",
        20,
    );
    assert_eq!(spans(&r), [("c_2", 1, 3), ("c_1", 8, 11)]);

    let mut r = vec![owned("c_1", 5, 8, 10)];
    apply(
        &mut r,
        Hunk {
            start: 7,
            removed: 0,
            added: 2,
        },
        "c_2",
        20,
    );
    assert_eq!(spans(&r), [("c_1", 5, 6), ("c_2", 7, 8), ("c_1", 9, 10)]);
}

#[test]
fn a_removal_above_moves_a_range_up_and_one_across_it_is_trimmed() {
    let mut r = vec![owned("c_1", 5, 8, 10)];
    apply(
        &mut r,
        Hunk {
            start: 1,
            removed: 2,
            added: 0,
        },
        "c_2",
        20,
    );
    assert_eq!(spans(&r), [("c_1", 3, 6)]);

    // Lines 7 and 8 removed: only 5 and 6 are left.
    let mut r = vec![owned("c_1", 5, 8, 10)];
    apply(
        &mut r,
        Hunk {
            start: 7,
            removed: 2,
            added: 0,
        },
        "c_2",
        20,
    );
    assert_eq!(spans(&r), [("c_1", 5, 6)]);

    // Everything removed: the range is gone.
    let mut r = vec![owned("c_1", 5, 8, 10)];
    apply(
        &mut r,
        Hunk {
            start: 4,
            removed: 6,
            added: 0,
        },
        "c_2",
        20,
    );
    assert!(r.is_empty());
}

#[test]
fn lines_overwritten_belong_to_the_new_conversation_and_neighbours_join() {
    let mut r = vec![owned("c_1", 2, 5, 10), owned("c_1", 9, 9, 10)];
    apply(
        &mut r,
        Hunk {
            start: 4,
            removed: 3,
            added: 3,
        },
        "c_2",
        20,
    );
    assert_eq!(spans(&r), [("c_1", 2, 3), ("c_2", 4, 6), ("c_1", 9, 9)]);
    assert_eq!(r[1].at, 20);

    // The same conversation again, next to its range: one range.
    apply(
        &mut r,
        Hunk {
            start: 7,
            removed: 0,
            added: 2,
        },
        "c_2",
        30,
    );
    assert_eq!(spans(&r), [("c_1", 2, 3), ("c_2", 4, 8), ("c_1", 11, 11)]);
}

#[test]
fn the_ranges_of_a_file_are_bounded_and_the_oldest_go_first() {
    let mut r = Vec::new();
    for i in 0..(MAX_RANGES as u32 + 5) {
        // Alternating owners keep neighbours from joining.
        let who = if i % 2 == 0 { "c_a" } else { "c_b" };
        apply(
            &mut r,
            Hunk {
                start: 1 + i * 2,
                removed: 0,
                added: 1,
            },
            who,
            u64::from(i),
        );
    }
    assert_eq!(r.len(), MAX_RANGES);
    assert!(r.iter().all(|x| x.at >= 5), "the five oldest went");
}

#[test]
fn old_ranges_empty_files_and_files_past_the_bound_are_pruned() {
    let now = 10 * KEEP_SECS;
    let mut files = serde_json::Map::new();
    files.insert("old.txt".into(), json!([{ "c": "c_1", "s": 1, "e": 2, "at": now - KEEP_SECS - 1 }]));
    files.insert(
        "new.txt".into(),
        json!([{ "c": "c_1", "s": 1, "e": 2, "at": now }, { "c": "c_1", "s": 5, "e": 6, "at": 1 }]),
    );
    for i in 0..MAX_FILES {
        files.insert(format!("f{i}.txt"), json!([{ "c": "c_1", "s": 1, "e": 1, "at": now - 100 + i as u64 }]));
    }
    let mut record = json!({ "version": 1, "folders": { "": files, "empty": { "x": [] } } });
    prune(&mut record, now);
    let kept = record["folders"][""].as_object().unwrap();
    assert_eq!(kept.len(), MAX_FILES, "bounded");
    assert!(!kept.contains_key("old.txt") && !kept.contains_key("f0.txt"), "the oldest went");
    assert_eq!(kept["new.txt"].as_array().unwrap().len(), 1, "the old range of a young file went");
    assert!(record["folders"].get("empty").is_none());
}

/// A workspace that is a repository's top, as far as Files can tell.
fn repo_ws(name: &str, files: &[(&str, &[u8])]) -> Ws {
    let mut all: Vec<(&str, &[u8])> = vec![(".git/HEAD", b"ref: refs/heads/main\n")];
    all.extend_from_slice(files);
    Ws::new(name, &all)
}

/// A tool call made by conversation `who`; its answer must succeed.
fn by(ws: &mut Ws, who: &str, tool: &str, args: Value) -> Value {
    let params = json!({ "name": tool, "arguments": args, "_meta": { "papote/conversation": { "id": who, "title": "T" } } });
    let msg = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": params });
    let answer: Value = serde_json::from_str(&ws.send(&msg).unwrap()).unwrap();
    let r = &answer["result"];
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(r["isError"] != true, "{tool} failed: {text}");
    serde_json::from_str(text).unwrap()
}

/// The record's ranges of `path` in `folder`, as `(conversation, start, end)`.
fn recorded(ws: &Ws, folder: &str, path: &str) -> Vec<(String, u64, u64)> {
    let bytes = std::fs::read(ws.path(".git/papote-line-owners.json")).unwrap_or_default();
    let record: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let list = record["folders"][folder][path].as_array().cloned().unwrap_or_default();
    list.iter()
        .map(|r| (r["c"].as_str().unwrap().to_owned(), r["s"].as_u64().unwrap(), r["e"].as_u64().unwrap()))
        .collect()
}

#[test]
fn an_agents_edits_and_writes_leave_the_lines_they_changed_with_its_conversation() {
    let mut ws = repo_ws("owners-tools", &[("a.txt", b"one\ntwo\nthree\nfour\n")]);
    by(
        &mut ws,
        "c_1",
        "edit",
        json!({ "path": "a.txt", "old": "three", "new": "THREE\nthree and a half" }),
    );
    assert_eq!(recorded(&ws, "", "a.txt"), [("c_1".to_owned(), 3, 4)]);

    // Another conversation adds two lines at the top: c_1's lines move down.
    by(&mut ws, "c_2", "edit", json!({ "path": "a.txt", "old": "one\n", "new": "zero\nzero b\none\n" }));
    assert_eq!(recorded(&ws, "", "a.txt"), [("c_2".to_owned(), 1, 2), ("c_1".to_owned(), 5, 6)]);

    // c_2 overwrites c_1's second line by lines: the version is the one it read.
    let version = ws.version("a.txt");
    by(
        &mut ws,
        "c_2",
        "edit",
        json!({ "path": "a.txt", "lines": "6", "new": "mine", "version": version }),
    );
    assert_eq!(
        recorded(&ws, "", "a.txt"),
        [("c_2".to_owned(), 1, 2), ("c_1".to_owned(), 5, 5), ("c_2".to_owned(), 6, 6)]
    );

    // A new file belongs to its writer; a write over a file changes only what differs.
    by(&mut ws, "c_3", "write", json!({ "path": "b.txt", "content": "x\ny\n" }));
    assert_eq!(recorded(&ws, "", "b.txt"), [("c_3".to_owned(), 1, 2)]);
    let version = ws.version("b.txt");
    by(&mut ws, "c_4", "write", json!({ "path": "b.txt", "content": "x\nY\nz\n", "version": version }));
    assert_eq!(recorded(&ws, "", "b.txt"), [("c_3".to_owned(), 1, 1), ("c_4".to_owned(), 2, 3)]);
}

#[test]
fn nothing_is_recorded_without_a_conversation_a_repository_or_a_change() {
    let mut ws = repo_ws("owners-none", &[("a.txt", b"one\n")]);
    // No conversation in the call (`_meta` absent).
    ws.ok_json("edit", json!({ "path": "a.txt", "old": "one", "new": "uno" }));
    assert!(!ws.path(".git/papote-line-owners.json").exists());
    // An edit that changes nothing.
    by(&mut ws, "c_1", "edit", json!({ "path": "a.txt", "old": "uno", "new": "uno" }));
    assert!(recorded(&ws, "", "a.txt").is_empty());

    // Not a repository: no `.git`, so no file is made.
    let mut plain = Ws::new("owners-plain", &[("a.txt", b"one\n")]);
    by(&mut plain, "c_1", "edit", json!({ "path": "a.txt", "old": "one", "new": "uno" }));
    assert!(!plain.path(".git").exists());
}

#[test]
fn a_worktrees_lines_are_kept_under_its_folder_and_a_deleted_file_is_forgotten() {
    let ws = repo_ws("owners-forget", &[]);
    let store = Store::open(&ws.root).unwrap();
    store
        .record(
            ".papote/work/fix",
            "a.txt",
            Hunk {
                start: 1,
                removed: 0,
                added: 2,
            },
            "c_1",
            crate::owners::now_secs(),
        )
        .unwrap();
    store
        .record(
            "",
            "a.txt",
            Hunk {
                start: 3,
                removed: 0,
                added: 1,
            },
            "c_2",
            crate::owners::now_secs(),
        )
        .unwrap();
    assert_eq!(recorded(&ws, ".papote/work/fix", "a.txt"), [("c_1".to_owned(), 1, 2)]);
    assert_eq!(recorded(&ws, "", "a.txt"), [("c_2".to_owned(), 3, 3)]);
    store.forget("", "a.txt");
    assert!(recorded(&ws, "", "a.txt").is_empty());
    assert_eq!(recorded(&ws, ".papote/work/fix", "a.txt").len(), 1);
}

#[test]
fn a_conversation_id_is_taken_from_the_calls_meta_only_when_an_address_can_carry_it() {
    let meta = |id: &str| json!({ "papote/conversation": { "id": id } });
    assert_eq!(conversation_of(&meta("c_01ABC-x")), Some("c_01ABC-x"));
    assert_eq!(conversation_of(&meta("../x")), None);
    assert_eq!(conversation_of(&meta("")), None);
    assert_eq!(conversation_of(&json!({})), None);
}
