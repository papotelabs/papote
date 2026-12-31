//! The Activity events Git learns from GitHub, where the plugin already reads it: the Pull requests
//! panel's refresh (`pulls.rs`, one GraphQL request for the open pull requests and their checks).
//! No loop of its own is added: the events come when that panel is refreshed.
//!
//! What is seen, against what the last refresh left in `/data/pulls-seen.json`:
//!
//! - a pull request open now that was not (`pull-request.opened`);
//! - a pull request that was open and is not in the list now: asked of GitHub's REST API for its
//!   state (at most [`LOOKUPS`] a refresh, taking turns: the next refresh starts after the last
//!   number looked up), `pull-request.merged` or `pull-request.closed`; one still open (pushed off
//!   the list's first page) stays in the open set;
//! - the checks of an open pull request's head commit that ended (`checks.completed`, `success` or
//!   `failure`, once per commit and conclusion).
//!
//! The first refresh of a repository only records what is open and reports nothing, so a restart
//! or a new workspace never replays old news. What was reported is kept per repository (the last
//! [`KEPT`] keys, and always those of the open pull requests), so one merge is one event however often the panel refreshes. A pull request
//! that `create_pull_request` opened is noted by [`note_opened`]. `review.submitted` is not
//! reported: nothing in the plugin reads reviews (only review threads, unresolved or not).

use serde_json::{Value, json};

use crate::events::{self, PullFacts};
use crate::git::Git;
use crate::github::{self, Repository};
use crate::host::HttpResponse;
use crate::pr_states::next_turn;

/// Where the seen pull requests are kept: the plugin's data folder.
pub const FILE: &str = "/data/pulls-seen.json";
/// The reported keys kept per repository.
const KEPT: usize = 300;
/// The most events one refresh reports: Activity takes 60 a minute from a plugin.
const MAX_EVENTS: usize = 10;
/// The most closed pull requests one refresh asks GitHub about.
const LOOKUPS: usize = 3;

/// What one repository's refreshes left.
#[derive(Default)]
struct Seen {
    open: Vec<u64>,
    reported: Vec<String>,
    /// The last unlisted number looked up: the next lookups start after it.
    after: Option<u64>,
}

impl Seen {
    fn from_value(value: &Value) -> Self {
        Self {
            after: value["after"].as_u64(),
            open: value["open"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect(),
            reported: value["reported"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_owned)).collect(),
        }
    }

    fn to_value(&self) -> Value {
        let still_open = |key: &str| key.split(':').nth(1).and_then(|n| n.parse::<u64>().ok()).is_some_and(|n| self.open.contains(&n));
        let mut others = self.reported.iter().filter(|key| !still_open(key)).count().saturating_sub(KEPT);
        let reported: Vec<&String> = self
            .reported
            .iter()
            .filter(|key| {
                let drop = others > 0 && !still_open(key);
                others -= usize::from(drop);
                !drop
            })
            .collect();
        let mut value = json!({ "open": self.open, "reported": reported });
        if let Some(after) = self.after {
            value["after"] = json!(after);
        }
        value
    }

    /// Records `key`; whether it was new.
    fn add(&mut self, key: String) -> bool {
        let new = !self.reported.contains(&key);
        if new {
            self.reported.push(key);
        }
        new
    }
}

fn read(git: &Git) -> Value {
    let raw: Value = git.host().read(FILE).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or(Value::Null);
    if raw["repos"].is_object() { raw } else { json!({ "version": 1, "repos": {} }) }
}

fn save(git: &Git, file: &Value) {
    let written = serde_json::to_vec(file).map_err(|e| e.to_string()).and_then(|bytes| git.host().put(FILE, &bytes));
    if let Err(why) = written {
        eprintln!("git: the pull requests seen could not be kept ({FILE}): {why}");
    }
}

/// Notes that this plugin opened pull request `number` of `slug`, so the panel does not report it
/// again. Nothing is kept for a repository the panel has not seen yet: its first refresh records
/// what is open then, this one included.
pub fn note_opened(git: &mut Git, slug: &str, number: u64) {
    let mut file = read(git);
    if file["repos"][slug].is_null() {
        return;
    }
    let mut seen = Seen::from_value(&file["repos"][slug]);
    if !seen.open.contains(&number) {
        seen.open.push(number);
    }
    seen.add(format!("opened:{number}"));
    file["repos"][slug] = seen.to_value();
    save(git, &file);
}

/// One open pull request of the panel's answer.
struct Open {
    number: u64,
    title: String,
    url: String,
    base: String,
    head: String,
    draft: bool,
    sha: String,
    /// `success` or `failure` when the head's checks have ended.
    conclusion: Option<&'static str>,
}

fn opens(body: &Value, repository: &Repository) -> Option<Vec<Open>> {
    let nodes = body["data"]["repository"]["pullRequests"]["nodes"].as_array()?;
    let hex = |s: &str| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    Some(
        nodes
            .iter()
            .filter_map(|node| {
                let number = node["number"].as_u64()?;
                let name = |field: &str| node[field].as_str().filter(|n| github::is_branch(n)).map(str::to_owned);
                Some(Open {
                    number,
                    title: github::said(node["title"].as_str().unwrap_or_default()),
                    url: github::page(&node["url"], repository, number),
                    base: name("baseRefName")?,
                    head: name("headRefName")?,
                    draft: node["isDraft"].as_bool().unwrap_or(false),
                    sha: node["headRefOid"].as_str().filter(|s| hex(s)).unwrap_or_default().to_ascii_lowercase(),
                    conclusion: match crate::pulls::checks(&node["commits"]["nodes"][0]["commit"]["statusCheckRollup"]) {
                        "passing" => Some("success"),
                        "failing" => Some("failure"),
                        _ => None,
                    },
                })
            })
            .collect(),
    )
}

/// A pull request GitHub says is closed, from its REST answer: `(merged, base, head, title, url,
/// draft)`; None when it is still open or the answer is not one.
fn closed(response: &HttpResponse, repository: &Repository, number: u64) -> Option<(bool, Open)> {
    if response.status != 200 {
        return None;
    }
    let body: Value = serde_json::from_slice(&response.body).ok()?;
    if body["state"].as_str() != Some("closed") {
        return None;
    }
    let name = |side: &str| body[side]["ref"].as_str().filter(|n| github::is_branch(n)).map(str::to_owned);
    let open = Open {
        number,
        title: github::said(body["title"].as_str().unwrap_or_default()),
        url: github::page(&body["html_url"], repository, number),
        base: name("base")?,
        head: name("head")?,
        draft: body["draft"].as_bool().unwrap_or(false),
        sha: String::new(),
        conclusion: None,
    };
    Some((body["merged"] == json!(true), open))
}

/// Reports what the panel's answer to the open pull requests (`pulls::request`) shows new.
pub fn observe(git: &mut Git, repository: &Repository, response: &HttpResponse) {
    if response.status != 200 {
        return;
    }
    let Ok(body) = serde_json::from_slice::<Value>(&response.body) else { return };
    let Some(now) = opens(&body, repository) else { return };
    let slug = repository.slug();
    let mut file = read(git);
    let first = file["repos"][&slug].is_null();
    let mut seen = Seen::from_value(&file["repos"][&slug]);
    let mut budget = MAX_EVENTS;
    let mut report = |git: &mut Git, kind: &str, open: &Open, conclusion: Option<&str>| {
        if first || budget == 0 {
            return;
        }
        budget -= 1;
        let facts = PullFacts { repo: &slug, number: open.number, url: &open.url, title: &open.title, base: &open.base, head: &open.head, draft: open.draft };
        match conclusion {
            Some(conclusion) => events::checks_completed(git, &facts, &open.sha, conclusion),
            None => events::pull_request(git, kind, &facts, None),
        }
    };
    for open in &now {
        if !seen.open.contains(&open.number) {
            seen.open.push(open.number);
        }
        // Open again after a close: a later close is news again.
        seen.reported.retain(|key| *key != format!("closed:{}", open.number));
        if seen.add(format!("opened:{}", open.number)) {
            report(git, "pull-request.opened", open, None);
        }
        if let Some(conclusion) = open.conclusion.filter(|_| !open.sha.is_empty())
            && seen.add(format!("checks:{}:{}:{conclusion}", open.number, open.sha))
        {
            report(git, "checks.completed", open, Some(conclusion));
        }
    }
    let mut unlisted: Vec<u64> = seen.open.iter().copied().filter(|n| !now.iter().any(|o| o.number == *n)).collect();
    unlisted.sort_unstable();
    unlisted.dedup();
    let gone = if first { Vec::new() } else { next_turn(&unlisted, seen.after.as_ref(), LOOKUPS) };
    seen.after = if unlisted.len() > LOOKUPS { gone.last().copied() } else { None };
    for number in gone {
        let Ok(response) = git.http(&github::pull_request(repository, number)) else { continue };
        let Some((merged, open)) = closed(&response, repository, number) else { continue };
        seen.open.retain(|n| *n != number);
        let (kind, key) = if merged { ("pull-request.merged", format!("merged:{number}")) } else { ("pull-request.closed", format!("closed:{number}")) };
        if seen.add(key) {
            report(git, kind, &open, None);
        }
    }
    file["repos"][&slug] = seen.to_value();
    save(git, &file);
}
