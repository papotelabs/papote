//! The titles the record gives conversations' worktrees, kept to what the conversations are called
//! now (wiki: Git plugin › Worktrees › The worktree selector). The record names a worktree by the
//! title its conversation had when the worktree was made; a conversation renamed since would be
//! listed by its old title, two renamed ones started alike by the same one. So the `worktrees`
//! handler asks the core for the workspace's conversations (`conversation.list`, behind
//! `capability:conversations.read`, which sees titles and states, never what is said) and puts
//! their titles in the record, written back when one changed, for the cards and banners that read
//! it too. The core is asked at most every [`FRESH_MS`] (the Dashboard polls the worktrees, and
//! the record keeps the titles between asks, so a rename shows within that), and only while the
//! call has [`LEAST_LEFT_MS`] of its time left. Without the grant the record's titles stay, and the
//! core, which reads the grant at each request, is asked again only after [`NOT_GRANTED_MS`], so
//! each read of the chip does not log a refusal in Activity; a title is back that long after the
//! person grants it. Another failure is asked again at the next ask.

use std::cell::Cell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::git::Git;
use crate::host::NO_CONVERSATIONS;
use crate::record::{is_removed, write_record};

/// The core's request.
pub const LIST: &str = "conversation.list";
/// The most conversations the core lists in one answer, the last active first.
const MOST: u32 = 200;
/// How long a read of the titles serves: a rename shows at most this late.
pub const FRESH_MS: u64 = 3_000;
/// How long after the core said the plugin is not granted the conversations it is asked again.
pub const NOT_GRANTED_MS: u64 = 30_000;
/// The least of the call's time left to ask the core (it answers from memory, in a moment).
pub const LEAST_LEFT_MS: u64 = 2_000;

/// How the last ask went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Answered, or failed in a way that may pass.
    Read,
    /// The core said the plugin is not granted `conversations.read`.
    NotGranted,
    /// This host keeps no conversations: it never will.
    NoCore,
}

thread_local! {
    /// When the core was last asked, and how it went.
    static LAST: Cell<Option<(Instant, Asked)>> = const { Cell::new(None) };
}

/// Whether the core is asked again at `now`, after the ask `last`.
pub fn due(last: Option<(Instant, Asked)>, now: Instant) -> bool {
    let Some((at, asked)) = last else { return true };
    let wait = match asked {
        Asked::Read => FRESH_MS,
        Asked::NotGranted => NOT_GRANTED_MS,
        Asked::NoCore => return false,
    };
    now.saturating_duration_since(at) >= Duration::from_millis(wait)
}

/// How a failed ask went, from the core's sentence.
pub fn failed_as(why: &str) -> Asked {
    if why == NO_CONVERSATIONS {
        Asked::NoCore
    } else if why.contains("not granted") {
        Asked::NotGranted
    } else {
        Asked::Read
    }
}

/// Puts each conversation's title as it is now into the record's live entries; writes the record
/// back when one changed. A conversation the core does not list keeps the record's title.
pub fn retitle(git: &mut Git, record: &mut Map<String, Value>) {
    let asked = record.values().any(|entry| !is_removed(entry) && entry["conversation"].is_string());
    let now = git.host().now();
    let short = git.time_left().is_some_and(|left| left < Duration::from_millis(LEAST_LEFT_MS));
    if !asked || short || !due(LAST.get(), now) {
        return;
    }
    let result = git.conversation(LIST, &json!({ "limit": MOST }));
    let answer = match result {
        Ok(answer) => {
            LAST.set(Some((now, Asked::Read)));
            answer
        }
        Err(why) => {
            LAST.set(Some((now, failed_as(&why))));
            eprintln!("git: the conversations' titles were not read, the worktrees keep the record's: {why}");
            return;
        }
    };
    if !titled(record, &answer) {
        return;
    }
    if let Err(why) = write_record(git, record) {
        eprintln!("git: the worktrees' record could not be written with the new titles: {why}");
    }
}

/// Puts the titles of the core's `answer` (`{ conversations: [{ id, title }] }`) into the live
/// entries of `record`; whether one changed. An empty title changes nothing.
pub fn titled(record: &mut Map<String, Value>, answer: &Value) -> bool {
    let Some(rows) = answer["conversations"].as_array() else { return false };
    let titles: HashMap<&str, &str> =
        rows.iter().filter_map(|row| Some((row["id"].as_str()?, row["title"].as_str()?.trim()))).filter(|(_, title)| !title.is_empty()).collect();
    let mut changed = false;
    for entry in record.values_mut().filter(|entry| !is_removed(entry)) {
        let Some(&title) = entry["conversation"].as_str().and_then(|id| titles.get(id)) else { continue };
        if entry["title"].as_str() != Some(title) {
            entry["title"] = json!(title);
            changed = true;
        }
    }
    changed
}
