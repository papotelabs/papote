//! `git.blame` (wiki: Git plugin › Blame and history): `git blame --porcelain` of a range,
//! parsed into rows of consecutive lines from one commit, each with the conversation its
//! `Papote-Conversation:` trailer names (decision 8). A file above `maxBlameKB` is refused.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::git::{Git, Repo, WORKSPACE};
use crate::history;
use crate::limits::{Limits, Whitespace};

/// The hash git gives lines not committed yet.
const UNCOMMITTED: &str = "0000000000000000000000000000000000000000";

/// What porcelain says of one commit, the first time it names it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitInfo {
    pub author: String,
    pub email: String,
    pub time: i64,
    /// `+0100`.
    pub tz: String,
    pub summary: String,
}

/// Consecutive lines of the final file from one commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub start: u32,
    pub end: u32,
    pub hash: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Blame {
    pub rows: Vec<Row>,
    pub commits: HashMap<String, CommitInfo>,
}

/// Parses `git blame --porcelain`: a header `<hash> <orig line> <final line> [<lines in group>]`,
/// the commit's fields the first time it appears, then the line itself after a TAB.
pub fn parse(output: &[u8]) -> Blame {
    let text = String::from_utf8_lossy(output);
    let mut blame = Blame::default();
    let mut current: Option<(String, u32)> = None;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.starts_with('\t') {
            if let Some((hash, number)) = current.take() {
                push_line(&mut blame.rows, &hash, number);
            }
            continue;
        }
        let mut words = line.splitn(2, ' ');
        let (key, value) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        if key.len() == 40 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
            let final_line = value.split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
            blame.commits.entry(key.to_owned()).or_default();
            current = Some((key.to_owned(), final_line));
            continue;
        }
        let Some((hash, _)) = &current else { continue };
        let Some(info) = blame.commits.get_mut(hash) else { continue };
        match key {
            "author" => info.author = value.to_owned(),
            "author-mail" => info.email = value.trim_start_matches('<').trim_end_matches('>').to_owned(),
            "author-time" => info.time = value.parse().unwrap_or(0),
            "author-tz" => info.tz = value.to_owned(),
            "summary" => info.summary = value.to_owned(),
            _ => {}
        }
    }
    blame
}

fn push_line(rows: &mut Vec<Row>, hash: &str, number: u32) {
    if let Some(last) = rows.last_mut()
        && last.hash == hash
        && last.end + 1 == number
    {
        last.end = number;
        return;
    }
    rows.push(Row { start: number, end: number, hash: hash.to_owned() });
}

/// A Unix time and a `+hhmm` offset as ISO 8601 (`2026-11-23T14:05:00+01:00`).
pub fn iso_date(time: i64, tz: &str) -> String {
    let sign = if tz.starts_with('-') { -1 } else { 1 };
    let digits = tz.trim_start_matches(['+', '-']);
    let (hours, minutes) =
        (digits.get(..2).and_then(|h| h.parse::<i64>().ok()).unwrap_or(0), digits.get(2..4).and_then(|m| m.parse::<i64>().ok()).unwrap_or(0));
    let local = time + sign * (hours * 3600 + minutes * 60);
    let (days, seconds) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let offset = if sign < 0 { '-' } else { '+' };
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}{offset}{hours:02}:{minutes:02}", seconds / 3600, seconds % 3600 / 60, seconds % 60)
}

pub struct BlameArgs {
    pub path: String,
    pub start: Option<u32>,
    pub end: Option<u32>,
    pub rev: Option<String>,
    pub whitespace: Whitespace,
}

/// The size in bytes of the file blamed: in the working folder, or in `rev`.
pub fn size_of(git: &mut Git, args: &BlameArgs) -> Result<u64, String> {
    let size = match &args.rev {
        Some(rev) => {
            let object = format!("{rev}:{}", args.path);
            let out = git.ok(&["cat-file", "-s", "--end-of-options", &object])?;
            String::from_utf8_lossy(&out).trim().parse::<u64>().ok()
        }
        None => git.host().file_size(&format!("{}/{}", git.cwd.trim_end_matches('/'), args.path)),
    };
    size.ok_or_else(|| format!("{} is not a file of {}", args.path, if args.rev.is_some() { "that revision" } else { "the working folder" }))
}

/// Why a file of `size` bytes is not blamed, when it is above `maxBlameKB`.
pub fn too_large(path: &str, size: u64, limits: &Limits) -> Option<String> {
    (size > limits.max_blame_bytes).then(|| {
        format!("{path} is {} KB, too large to blame (the setting Largest file blamed, maxBlameKB, is {} KB)", size / 1024, limits.max_blame_bytes / 1024)
    })
}

/// `git.blame`.
pub fn tool(git: &mut Git, repo: &Repo, args: &BlameArgs, limits: &Limits) -> Result<Value, String> {
    if repo.unborn && args.rev.is_none() {
        return Err("no commits yet: nothing to blame on this branch".to_owned());
    }
    let size = size_of(git, args)?;
    if let Some(message) = too_large(&args.path, size, limits) {
        return Err(message);
    }
    let range = match (args.start, args.end) {
        (Some(start), Some(end)) => Some(format!("{start},{end}")),
        (Some(start), None) => Some(format!("{start},")),
        (None, Some(end)) => Some(format!("1,{end}")),
        (None, None) => None,
    };
    let mut command = vec!["blame", "--porcelain"];
    if let Some(flag) = args.whitespace.blame_flag() {
        command.push(flag);
    }
    if let Some(range) = &range {
        command.extend(["-L", range]);
    }
    if let Some(rev) = &args.rev {
        command.push(rev);
    }
    command.extend(["--", &args.path]);
    let blame = parse(&git.ok(&command)?);
    let committed: Vec<String> = blame.commits.keys().filter(|h| h.as_str() != UNCOMMITTED).cloned().collect();
    let conversations: HashMap<String, Option<String>> = history::conversations(git, &committed)?.into_iter().collect();
    let rows: Vec<Value> = blame
        .rows
        .iter()
        .map(|row| {
            let info = blame.commits.get(&row.hash).cloned().unwrap_or_default();
            if row.hash == UNCOMMITTED {
                return json!({ "start": row.start, "end": row.end, "uncommitted": true, "commit": null, "author": null, "date": null, "summary": null, "conversation": null });
            }
            json!({
                "start": row.start, "end": row.end, "commit": &row.hash[..7], "hash": row.hash,
                "author": info.author, "email": info.email, "date": iso_date(info.time, &info.tz), "summary": info.summary,
                "conversation": conversations.get(&row.hash).cloned().flatten(),
            })
        })
        .collect();
    let mut answer = json!({ "path": args.path, "rev": args.rev, "rows": rows });
    if blame.rows.iter().any(|r| r.hash == UNCOMMITTED) {
        answer["note"] = json!(if git.cwd == WORKSPACE {
            "uncommitted lines are in the workspace folder, which belongs to no conversation"
        } else {
            "uncommitted lines are this working folder's own changes"
        });
    }
    Ok(answer)
}
