//! `owners` (wiki: Git plugin › Ask about these lines): which conversation last wrote the lines
//! `start` to `end` of a file. Lines a commit holds are answered by blame and the commit's
//! `Papote-Conversation:` trailer ([`crate::blame`]); lines no commit holds yet by the record Files
//! keeps of each agent `edit` and `write` (`plugins/files/backend/src/owners.rs` describes it and
//! its file, `.git/papote-line-owners.json`). A record is believed only for lines git says are
//! uncommitted, so one that went stale (a commit, a change made outside Papote's tools) cannot
//! name the author of a committed line. A file with no change left has its record dropped here:
//! the trailer takes over.
//!
//! The plugin does not know which conversations still exist: the shell, which lists them, says.
//!
//! Answer: `{ path, start, end, owners, unattributed }`. `owners` is one entry per conversation,
//! most recent first (conversations with uncommitted lines, newest write first; then those whose
//! commits hold lines, newest commit first): `{ conversation, lines: [[start, end]…], uncommitted,
//! at, commit, date }`, `at` the seconds of its latest uncommitted write (null when it has none),
//! `commit` and `date` its latest commit in the range (null when it has none). `unattributed` lists
//! the runs `{ start, end, uncommitted, commit }` no conversation is known for: written by a
//! person, or by an agent outside Papote's tools.

use serde_json::{Value, json};

use papote_plugin_sdk::Args;

use crate::blame::{self, BlameArgs};
use crate::git::{Git, Repo, WORKSPACE};
use crate::limits::Limits;
use crate::paths::repo_path;
use crate::viewed;
use crate::worktree;

/// The handler's name.
pub const NAME: &str = "owners";
/// The record Files keeps, inside the repository's `.git` folder.
pub const RECORD: &str = ".git/papote-line-owners.json";

/// Lines `start` to `end` of a file, last written by `conversation` at `at` (seconds since 1970).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owned {
    pub conversation: String,
    pub start: u32,
    pub end: u32,
    pub at: u64,
}

/// The record's ranges for `path` of the root `folder` (empty for the workspace folder).
pub fn owned_in(record: &Value, folder: &str, path: &str) -> Vec<Owned> {
    let Some(list) = record["folders"][folder][path].as_array() else { return Vec::new() };
    let mut owned: Vec<Owned> = list
        .iter()
        .filter_map(|r| {
            Some(Owned {
                conversation: r["c"].as_str()?.to_owned(),
                start: u32::try_from(r["s"].as_u64()?).ok()?,
                end: u32::try_from(r["e"].as_u64()?).ok()?,
                at: r["at"].as_u64().unwrap_or(0),
            })
        })
        .filter(|r| r.start >= 1 && r.start <= r.end)
        .collect();
    owned.sort_by_key(|r| r.start);
    owned
}

/// One conversation's lines in the answer, before it is written.
struct Entry {
    conversation: String,
    lines: Vec<(u32, u32)>,
    at: Option<u64>,
    commit: Option<(String, String)>,
}

fn add_lines(lines: &mut Vec<(u32, u32)>, start: u32, end: u32) {
    match lines.last_mut() {
        Some(last) if last.1.saturating_add(1) >= start => last.1 = last.1.max(end),
        _ => lines.push((start, end)),
    }
}

fn entry<'a>(entries: &'a mut Vec<Entry>, conversation: &str) -> &'a mut Entry {
    match entries.iter().position(|e| e.conversation == conversation) {
        Some(i) => &mut entries[i],
        None => {
            entries.push(Entry { conversation: conversation.to_owned(), lines: Vec::new(), at: None, commit: None });
            entries.last_mut().expect("just pushed")
        }
    }
}

/// The answer for blame's `rows` of the range, with the record's `owned` ranges.
pub fn answer(path: &str, start: u32, end: u32, rows: &[Value], owned: &[Owned]) -> Value {
    let mut entries: Vec<Entry> = Vec::new();
    let mut unattributed: Vec<Value> = Vec::new();
    for row in rows {
        let (from, to) = (
            row["start"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(start),
            row["end"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(end),
        );
        if row["uncommitted"] == json!(true) {
            let mut cursor = from;
            for r in owned.iter().filter(|r| r.end >= from && r.start <= to) {
                let (a, b) = (r.start.max(from), r.end.min(to));
                if a > cursor {
                    unattributed.push(json!({ "start": cursor, "end": a - 1, "uncommitted": true, "commit": null }));
                }
                let e = entry(&mut entries, &r.conversation);
                add_lines(&mut e.lines, a, b);
                e.at = e.at.max(Some(r.at));
                cursor = b.saturating_add(1);
            }
            if cursor <= to {
                unattributed.push(json!({ "start": cursor, "end": to, "uncommitted": true, "commit": null }));
            }
            continue;
        }
        let short = row["commit"].as_str().unwrap_or_default().to_owned();
        match row["conversation"].as_str() {
            Some(id) => {
                let date = row["date"].as_str().unwrap_or_default().to_owned();
                let e = entry(&mut entries, id);
                add_lines(&mut e.lines, from, to);
                if e.commit.as_ref().is_none_or(|(_, d)| date > *d) {
                    e.commit = Some((short, date));
                }
            }
            None => unattributed.push(json!({ "start": from, "end": to, "uncommitted": false, "commit": short })),
        }
    }
    // Uncommitted writers first, newest write first; then the commits, newest first.
    entries.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.commit.as_ref().map(|c| &c.1).cmp(&a.commit.as_ref().map(|c| &c.1))));
    let owners: Vec<Value> = entries
        .into_iter()
        .map(|mut e| {
            e.lines.sort_unstable();
            json!({
                "conversation": e.conversation,
                "lines": e.lines.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
                "uncommitted": e.at.is_some(),
                "at": e.at,
                "commit": e.commit.as_ref().map(|c| &c.0),
                "date": e.commit.as_ref().map(|c| &c.1),
            })
        })
        .collect();
    json!({ "path": path, "start": start, "end": end, "owners": owners, "unattributed": unattributed })
}

/// Drops `path` of `folder` from the record; best effort, a file the host cannot write is left.
fn forget(git: &mut Git, mut record: Value, folder: &str, path: &str) {
    let Some(files) = record["folders"][folder].as_object_mut() else { return };
    files.remove(path);
    if files.is_empty()
        && let Some(folders) = record["folders"].as_object_mut()
    {
        folders.remove(folder);
    }
    if let Ok(bytes) = serde_json::to_vec(&record) {
        let _ = git.host().put(&format!("{WORKSPACE}/{RECORD}"), &bytes);
    }
}

/// `owners { path, start?, end? }` in the folder `git` runs in (the workspace folder, or a
/// conversation's worktree): lines from 1, `start` defaulting to 1 and `end` to `start`.
pub fn owners(git: &mut Git, repo: &Repo, limits: &Limits, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["path", "start", "end"])?;
    let path = repo_path(args.string("path")?)?;
    let start = args.opt_int("start", 1..=u64::from(u32::MAX))?.unwrap_or(1);
    let end = args.opt_int("end", 1..=u64::from(u32::MAX))?.unwrap_or(start);
    if end < start {
        return Err("end must not be before start".to_owned());
    }
    let (start, end) = (u32::try_from(start).map_err(|e| e.to_string())?, u32::try_from(end).map_err(|e| e.to_string())?);
    let blame_args = BlameArgs { path: path.clone(), start: Some(start), end: Some(end), rev: None, whitespace: limits.whitespace };
    // A file git has no commit of (untracked, or a repository with no commit) is all uncommitted.
    let rows: Vec<Value> = match blame::tool(git, repo, &blame_args, limits) {
        Ok(answer) => answer["rows"].as_array().cloned().unwrap_or_default(),
        Err(message) if repo.unborn || message.contains("no such path") => vec![json!({ "start": start, "end": end, "uncommitted": true })],
        Err(message) => return Err(message),
    };
    let folder = viewed::slug_of(git).map(worktree::folder).unwrap_or_default();
    let record: Value = git.host().read(&format!("{WORKSPACE}/{RECORD}")).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let mut owned = owned_in(&record, &folder, &path);
    if !owned.is_empty() && git.ok(&["status", "--porcelain", "--", &path]).is_ok_and(|out| out.is_empty()) {
        forget(git, record, &folder, &path);
        owned.clear();
    }
    Ok(answer(&path, start, end, &rows, &owned))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::tests::{TempDir, handler, plugin, repo, sh, write};

    fn owned(c: &str, start: u32, end: u32, at: u64) -> Owned {
        Owned { conversation: c.to_owned(), start, end, at }
    }

    fn committed(start: u32, end: u32, commit: &str, date: &str, conversation: Option<&str>) -> Value {
        json!({ "start": start, "end": end, "commit": commit, "hash": commit, "date": date, "conversation": conversation })
    }

    fn uncommitted(start: u32, end: u32) -> Value {
        json!({ "start": start, "end": end, "uncommitted": true })
    }

    fn lines_of(owner: &Value) -> Value {
        owner["lines"].clone()
    }

    #[test]
    fn uncommitted_lines_take_the_record_and_commits_take_their_trailer_most_recent_first() {
        let rows = [
            committed(1, 1, "aaaaaaa", "2026-11-20T10:00:00+01:00", None),
            committed(2, 3, "bbbbbbb", "2026-11-21T10:00:00+01:00", Some("c_old")),
            committed(4, 4, "ccccccc", "2026-11-22T10:00:00+01:00", Some("c_new")),
            uncommitted(5, 9),
        ];
        let owned = [owned("c_a", 5, 6, 100), owned("c_b", 8, 8, 200)];
        let a = answer("a.txt", 1, 9, &rows, &owned);
        let who: Vec<&str> = a["owners"].as_array().unwrap().iter().map(|o| o["conversation"].as_str().unwrap()).collect();
        assert_eq!(who, ["c_b", "c_a", "c_new", "c_old"], "uncommitted writers newest first, then commits newest first");
        let o = &a["owners"];
        assert_eq!((o[0]["uncommitted"].clone(), o[0]["at"].clone(), lines_of(&o[0])), (json!(true), json!(200), json!([[8, 8]])));
        assert_eq!(lines_of(&o[1]), json!([[5, 6]]));
        assert_eq!((o[2]["uncommitted"].clone(), o[2]["commit"].clone(), lines_of(&o[2])), (json!(false), json!("ccccccc"), json!([[4, 4]])));
        assert_eq!(lines_of(&o[3]), json!([[2, 3]]));
        // What nobody is known for: a person's commit, and the uncommitted lines the record lacks.
        let un: Vec<(u64, u64, bool)> = a["unattributed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| (u["start"].as_u64().unwrap(), u["end"].as_u64().unwrap(), u["uncommitted"] == json!(true)))
            .collect();
        assert_eq!(un, [(1, 1, false), (7, 7, true), (9, 9, true)]);
    }

    #[test]
    fn one_conversation_with_uncommitted_and_committed_lines_is_one_owner() {
        let rows = [committed(1, 2, "aaaaaaa", "2026-11-20T10:00:00+01:00", Some("c_1")), uncommitted(3, 3)];
        let a = answer("a.txt", 1, 3, &rows, &[owned("c_1", 3, 3, 50)]);
        assert_eq!(a["owners"].as_array().unwrap().len(), 1);
        let o = &a["owners"][0];
        assert_eq!((o["uncommitted"].clone(), lines_of(o), o["commit"].clone()), (json!(true), json!([[1, 3]]), json!("aaaaaaa")));
    }

    #[test]
    fn the_record_is_read_for_a_file_and_a_folder_and_bad_entries_are_skipped() {
        let record = json!({ "folders": {
            "": { "a.txt": [{ "c": "c_2", "s": 5, "e": 6, "at": 2 }, { "c": "c_1", "s": 1, "e": 2, "at": 1 }, { "c": "x", "s": 0, "e": 1 }, { "s": 1, "e": 1 }, "junk"] },
            ".papote/work/fix": { "a.txt": [{ "c": "c_3", "s": 1, "e": 1, "at": 3 }] },
        } });
        assert_eq!(owned_in(&record, "", "a.txt"), [owned("c_1", 1, 2, 1), owned("c_2", 5, 6, 2)]);
        assert_eq!(owned_in(&record, ".papote/work/fix", "a.txt"), [owned("c_3", 1, 1, 3)]);
        assert!(owned_in(&record, "", "b.txt").is_empty() && owned_in(&Value::Null, "", "a.txt").is_empty());
    }

    /// `a.txt`: line 1 and 3 from First (no trailer), line 2 from conversation conv-42's commit.
    fn agent_repo() -> TempDir {
        let lab = repo();
        write(&lab.ws(), "a.txt", "one\ntwo by agent\nthree\n");
        sh(&lab.ws(), &["commit", "-q", "-am", "Agent change\n\nPapote-Conversation: conv-42"]);
        lab
    }

    fn record_file(lab: &TempDir, record: &Value) {
        write(&lab.ws(), RECORD, &record.to_string());
    }

    fn ask(lab: &TempDir, path: &str, start: u64, end: u64) -> Result<Value, String> {
        handler(&mut plugin(lab), NAME, json!({ "path": path, "start": start, "end": end }))
    }

    #[test]
    fn the_handler_names_the_agent_of_uncommitted_lines_and_the_trailer_of_committed_ones() {
        let lab = agent_repo();
        write(&lab.ws(), "a.txt", "one\ntwo by agent\nthree\nfour\nfive\n");
        record_file(&lab, &json!({ "version": 1, "folders": { "": { "a.txt": [{ "c": "c_9", "s": 4, "e": 5, "at": 7 }] } } }));
        let a = ask(&lab, "a.txt", 1, 5).unwrap();
        let who: Vec<(&str, Value)> = a["owners"].as_array().unwrap().iter().map(|o| (o["conversation"].as_str().unwrap(), lines_of(o))).collect();
        assert_eq!(who, [("c_9", json!([[4, 5]])), ("conv-42", json!([[2, 2]]))]);
        assert_eq!(a["unattributed"].as_array().unwrap().len(), 2, "lines 1 and 3 are the person's first commit");
        // Only the lines asked for.
        let a = ask(&lab, "a.txt", 2, 4).unwrap();
        let who: Vec<(&str, Value)> = a["owners"].as_array().unwrap().iter().map(|o| (o["conversation"].as_str().unwrap(), lines_of(o))).collect();
        assert_eq!(who, [("c_9", json!([[4, 4]])), ("conv-42", json!([[2, 2]]))]);
    }

    #[test]
    fn a_record_never_names_the_author_of_a_committed_line() {
        let lab = agent_repo();
        write(&lab.ws(), "a.txt", "one\ntwo by agent\nthree\nfour\n");
        // Stale: it claims line 1 to 3, which a commit holds.
        record_file(&lab, &json!({ "folders": { "": { "a.txt": [{ "c": "c_stale", "s": 1, "e": 3, "at": 7 }] } } }));
        let a = ask(&lab, "a.txt", 1, 4).unwrap();
        let who: Vec<&str> = a["owners"].as_array().unwrap().iter().map(|o| o["conversation"].as_str().unwrap()).collect();
        assert_eq!(who, ["conv-42"]);
    }

    #[test]
    fn a_file_with_no_change_left_loses_its_record_and_the_trailer_takes_over() {
        let lab = agent_repo();
        write(&lab.ws(), "a.txt", "one\ntwo by agent\nthree\nfour\n");
        record_file(
            &lab,
            &json!({ "folders": { "": { "a.txt": [{ "c": "c_9", "s": 4, "e": 4, "at": 7 }], "b.txt": [{ "c": "c_8", "s": 1, "e": 1, "at": 7 }] } } }),
        );
        assert_eq!(ask(&lab, "a.txt", 4, 4).unwrap()["owners"][0]["conversation"], "c_9");

        sh(&lab.ws(), &["commit", "-q", "-am", "Four\n\nPapote-Conversation: c_9"]);
        let a = ask(&lab, "a.txt", 4, 4).unwrap();
        assert_eq!((a["owners"][0]["conversation"].clone(), a["owners"][0]["uncommitted"].clone()), (json!("c_9"), json!(false)));
        let kept: Value = serde_json::from_slice(&std::fs::read(lab.ws().join(RECORD)).unwrap()).unwrap();
        assert!(kept["folders"][""].get("a.txt").is_none(), "{kept}");
        assert!(kept["folders"][""].get("b.txt").is_some(), "another file's record stays");
    }

    #[test]
    fn a_new_file_git_does_not_know_yet_is_all_uncommitted() {
        let lab = repo();
        write(&lab.ws(), "new.txt", "x\ny\n");
        record_file(&lab, &json!({ "folders": { "": { "new.txt": [{ "c": "c_5", "s": 1, "e": 2, "at": 1 }] } } }));
        let a = ask(&lab, "new.txt", 1, 2).unwrap();
        assert_eq!((a["owners"][0]["conversation"].clone(), lines_of(&a["owners"][0])), (json!("c_5"), json!([[1, 2]])));
        // Without a record, nobody is known.
        let lab = repo();
        write(&lab.ws(), "new.txt", "x\n");
        let a = ask(&lab, "new.txt", 1, 1).unwrap();
        assert!(a["owners"].as_array().unwrap().is_empty());
        assert_eq!(a["unattributed"], json!([{ "start": 1, "end": 1, "uncommitted": true, "commit": null }]));
    }

    #[test]
    fn a_bad_call_is_refused() {
        let lab = repo();
        assert!(ask(&lab, "a.txt", 3, 1).unwrap_err().contains("end"));
        assert!(ask(&lab, "../a.txt", 1, 1).is_err());
        assert!(handler(&mut plugin(&lab), NAME, json!({ "path": "a.txt", "start": 0 })).is_err());
        assert!(handler(&mut plugin(&lab), NAME, json!({ "path": "a.txt", "other": 1 })).is_err());
    }
}
