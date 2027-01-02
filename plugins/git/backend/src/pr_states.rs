//! The state of the pull request pills (`pr_meta.rs`): `open` and `draft` move to `merged` or
//! `closed` once GitHub says so. Never a timer of the plugin's own, and never a guess.
//!
//! - **Two triggers.** The Dashboard's Pull requests panel's own read ([`refresh`], `pulls.summary`,
//!   which already has the open list), and the plugin's next call after the conversation list may
//!   have been opened ([`sweep`], from `plugin.rs`: the first call after the plugin starts, then
//!   any call at least [`EVERY`] after the last sweep). The core tells a backend nothing when the
//!   list opens, and the shell is not the plugin's to change, so a call is the lightest signal
//!   there is. Not after the editor's calls (Files' `slot.call`, whose time is short), nor after a
//!   call that read or attached pills itself; and a sweep never runs past the end of the call's
//!   own time ([`sweep_end`]). The panel's read and an attached pill cover one repository or one
//!   item: they do not count as a sweep.
//! - **Only what can still change.** An item `open` or `draft` is looked up; `merged` and `closed`
//!   are final and never asked about.
//! - **One request per repository**, GraphQL, naming each pull request by an alias
//!   (at most [`BATCH`] a request and [`REPOS`] repositories a sweep). Past either limit, the next
//!   read starts after the last one asked ([`Turns`]), so every pull request and every repository
//!   gets its turn.
//! - **A failed read is "unknown".** A refusal, a timeout, a pull request GitHub does not return
//!   (deleted, or beyond the token) or an answer that does not read leaves the item as it was.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::git::Git;
use crate::github::{self, Repository};
use crate::host::{HttpRequest, HttpResponse};
use crate::pr_meta::{KIND, open_state};

/// The least time between two sweeps.
pub const EVERY: Duration = Duration::from_secs(60);
/// The time a sweep has in all, in milliseconds (its requests share it).
pub const SWEEP_MS: u64 = 4_000;
/// Below this much of the call's time left, no sweep follows it: GitHub's answer could not come back in time.
pub const SWEEP_LEAST_MS: u64 = 2_000;
/// A call that took longer than this is not followed by a sweep: its answer must not wait.
pub const TOO_SLOW: Duration = Duration::from_secs(8);
/// The most pull requests asked about in one request.
pub const BATCH: usize = 50;
/// The most repositories a sweep reads.
pub const REPOS: usize = 5;

/// When the last sweep was, to keep to one a minute.
#[derive(Default)]
pub struct Pace {
    last: Option<Instant>,
}

impl Pace {
    /// Whether a sweep is due at `now`: the first one, or one [`EVERY`] after the last. When it
    /// is, it counts as made.
    pub fn take(&mut self, now: Instant) -> bool {
        if self.last.is_some_and(|last| now.saturating_duration_since(last) < EVERY) {
            return false;
        }
        self.last = Some(now);
        true
    }
}

/// When a sweep that starts at `now`, after a call whose own time ends at `call_end`, must end:
/// [`SWEEP_MS`] later, never past the call's end, whose answer must not be lost. None when that
/// leaves it under [`SWEEP_LEAST_MS`]: no sweep then.
pub fn sweep_end(now: Instant, call_end: Instant) -> Option<Instant> {
    let end = call_end.min(now + Duration::from_millis(SWEEP_MS));
    (end.saturating_duration_since(now) >= Duration::from_millis(SWEEP_LEAST_MS)).then_some(end)
}

/// Whose turn it is, between reads: the last repository a sweep read past [`REPOS`], and the last
/// pull request asked about in each repository past [`BATCH`]. A read starts after them, so the
/// ones past a limit are read next time. In memory: a restart starts again from the first.
#[derive(Default)]
pub struct Turns {
    repo: Option<String>,
    numbers: HashMap<String, u64>,
}

/// At most `max` of `sorted` (sorted, without duplicates), from the first after `after`, going
/// round to the start.
pub(crate) fn next_turn<T: Ord + Clone>(sorted: &[T], after: Option<&T>, max: usize) -> Vec<T> {
    let start = after.map_or(0, |after| sorted.partition_point(|x| x <= after));
    sorted.iter().cycle().skip(start).take(max.min(sorted.len())).cloned().collect()
}

/// An item of the plugin whose pull request may still be open.
struct Tracked<'a> {
    /// `{ conversation, item }`, as `conversation.meta.list` gave it.
    row: &'a Value,
    number: u64,
    repo: &'a str,
    current: &'a str,
}

/// The `open` and `draft` items of `listed` (`conversation.meta.list`'s answer) that say which
/// pull request they are.
fn tracked(listed: &Value) -> Vec<Tracked<'_>> {
    let rows = listed["items"].as_array().into_iter().flatten();
    rows.filter_map(|row| {
        let item = &row["item"];
        let current = item["state"].as_str().filter(|s| matches!(*s, "open" | "draft"))?;
        Some(Tracked { row, number: item["data"]["number"].as_u64()?, repo: item["data"]["repo"].as_str()?, current })
    })
    .collect()
}

/// `owner/name` as a repository, when both parts are what GitHub allows.
fn repository_of(slug: &str) -> Option<Repository> {
    let (owner, name) = slug.split_once('/')?;
    let part = |s: &str| !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    (part(owner) && part(name)).then(|| Repository { owner: owner.to_owned(), name: name.to_owned() })
}

/// One GraphQL request for the state of pull requests `numbers` of `repository`.
fn request(repository: &Repository, numbers: &[u64]) -> HttpRequest {
    let fields: Vec<String> = numbers.iter().map(|n| format!("p{n}:pullRequest(number:{n}){{state isDraft merged}}")).collect();
    let query = format!("query($owner:String!,$name:String!){{repository(owner:$owner,name:$name){{{}}}}}", fields.join(" "));
    let variables = json!({ "owner": repository.owner, "name": repository.name });
    github::request(format!("{}/graphql", github::API), Some(json!({ "query": query, "variables": variables })), github::READ_MS)
}

/// The state of each pull request `numbers` that GitHub's answer to [`request`] gives: `merged`,
/// `closed` or `open`/`draft`. One it does not give (not found, no access, a partial answer) is
/// left out: unknown.
pub fn states_of(response: &HttpResponse, numbers: &[u64]) -> HashMap<u64, &'static str> {
    let mut states = HashMap::new();
    if response.status != 200 {
        return states;
    }
    let Ok(body) = serde_json::from_slice::<Value>(&response.body) else { return states };
    let repository = &body["data"]["repository"];
    for number in numbers {
        let node = &repository[format!("p{number}").as_str()];
        let state = match node["state"].as_str() {
            Some("OPEN") => open_state(node["isDraft"] == json!(true)),
            Some("MERGED") => "merged",
            Some("CLOSED") if node["merged"] == json!(true) => "merged",
            Some("CLOSED") => "closed",
            _ => continue,
        };
        states.insert(*number, state);
    }
    states
}

/// What GitHub says of `numbers` in `repository`, in one request: all of them when they are at
/// most [`BATCH`], else the [`BATCH`] after the last asked last time ([`Turns`]). Empty when the
/// read failed.
fn read(git: &mut Git, repository: &Repository, numbers: &[u64], turns: &mut Turns) -> HashMap<u64, &'static str> {
    let mut numbers: Vec<u64> = numbers.to_vec();
    numbers.sort_unstable();
    numbers.dedup();
    let key = repository.slug().to_ascii_lowercase();
    let mut batch = next_turn(&numbers, turns.numbers.get(&key), BATCH);
    let Some(&last) = batch.last() else { return HashMap::new() };
    batch.sort_unstable();
    let Ok(response) = git.http(&request(repository, &batch)) else { return HashMap::new() };
    // Asked: the next read starts after them. A request not sent leaves the turn where it was.
    if numbers.len() > BATCH {
        turns.numbers.insert(key, last);
    } else {
        turns.numbers.remove(&key);
    }
    states_of(&response, &batch)
}

/// Sets `item`'s state to `now` on its conversation, when it differs. The owner is the core's to
/// say, never sent back.
fn apply(git: &mut Git, tracked: &Tracked, now: &str) -> bool {
    if now == tracked.current {
        return false;
    }
    let mut updated = tracked.row["item"].clone();
    if let Some(object) = updated.as_object_mut() {
        object.remove("plugin");
        object.insert("state".to_owned(), json!(now));
    }
    let params = json!({ "item": updated, "conversation": tracked.row["conversation"] });
    git.conversation("conversation.meta.set", &params).is_ok()
}

/// `conversation.meta.list` of the plugin's pull request items; None when the core says no.
fn list(git: &mut Git) -> Option<Value> {
    git.conversation("conversation.meta.list", &json!({ "kind": KIND })).ok()
}

/// Moves the state of the plugin's `pull-request` items on `repository` along: `open` is the
/// panel's list of open pull requests (`[{ number, draft }]`), which settles the items it holds;
/// the others are read from GitHub, in one request. Returns how many items changed. Quiet about
/// every failure: the panel's answer does not depend on it.
pub fn refresh(git: &mut Git, repository: &Repository, open: &Value, turns: &mut Turns) -> usize {
    let Some(listed) = list(git) else { return 0 };
    let slug = repository.slug();
    let mine: Vec<Tracked> = tracked(&listed).into_iter().filter(|t| t.repo.eq_ignore_ascii_case(&slug)).collect();
    let mut known: HashMap<u64, &'static str> = HashMap::new();
    let mut unlisted = Vec::new();
    for t in &mine {
        match open.as_array().into_iter().flatten().find(|pull| pull["number"].as_u64() == Some(t.number)) {
            Some(pull) => {
                known.insert(t.number, open_state(pull["draft"] == json!(true)));
            }
            None => unlisted.push(t.number),
        }
    }
    known.extend(read(git, repository, &unlisted, turns));
    mine.iter().filter(|t| known.get(&t.number).is_some_and(|now| apply(git, t, now))).count()
}

/// Moves the state of every `open` or `draft` pull request item along, repository by repository,
/// one request each: all of them when they are at most [`REPOS`], else the [`REPOS`] after the
/// last one read last time ([`Turns`]). Returns how many items changed.
pub fn sweep(git: &mut Git, turns: &mut Turns) -> usize {
    let Some(listed) = list(git) else { return 0 };
    let all = tracked(&listed);
    let mut repos: BTreeMap<String, Repository> = BTreeMap::new();
    for t in &all {
        if let Some(repository) = repository_of(t.repo) {
            repos.entry(t.repo.to_ascii_lowercase()).or_insert(repository);
        }
    }
    let slugs: Vec<String> = repos.keys().cloned().collect();
    let chosen = next_turn(&slugs, turns.repo.as_ref(), REPOS);
    turns.repo = if slugs.len() > REPOS { chosen.last().cloned() } else { None };
    let mut changed = 0;
    for lower in &chosen {
        let mine: Vec<&Tracked> = all.iter().filter(|t| t.repo.eq_ignore_ascii_case(lower)).collect();
        let numbers: Vec<u64> = mine.iter().map(|t| t.number).collect();
        let known = read(git, &repos[lower], &numbers, turns);
        changed += mine.iter().filter(|t| known.get(&t.number).is_some_and(|now| apply(git, t, now))).count();
    }
    changed
}
