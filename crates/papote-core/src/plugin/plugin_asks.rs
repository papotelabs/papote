//! What a plugin may ask of the person outside any card, from its backend or from one of its
//! views (wiki: Plugin runtime › Protocol):
//! - **`conversation.propose`** `{ agent, task, title?, workingFolder? }` → `{ conversation }`: a
//!   new conversation of its workspace, for the agent named, with the task **unsent** in its
//!   composer, as `papote.call_agent` in mode `new` prepares one. Nothing runs until the person
//!   presses Send. The conversation records the plugin that proposed it
//!   ([`crate::conversation::Conversation::proposed_by`]).
//! - **`notify`** `{ title, body?, action?: { label, link } }`: a bell entry of kind `notify`, as
//!   `papote.notify` raises (a toast, a desktop notification when Papote is not in front), its
//!   title signed with the plugin's name. The button is a link of the plugin's own workspace
//!   ([`own_workspace_link`]): never a command, an app action or an outside address.
//!
//! Each is limited per plugin and workspace ([`RateBook`]: [`PROPOSE_RATE`] and
//! [`crate::notify::RATE_LIMIT`] a minute), checked here; the engine acts on them.

use crate::conversation::WorkingFolder;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::notification::clip;
use crate::notify::{NotifyAction, RATE_WINDOW_MS, parse_notify};
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::names::PluginId;
use crate::time::Timestamp;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::hash::Hash;
use std::path::{Component, Path};
use std::sync::Mutex;

/// The request (backend) and the server method (a view) that propose a conversation.
pub const PROPOSE: &str = "conversation.propose";
/// The notification (backend) that tells the person something.
pub const PLUGIN_NOTIFY: &str = "notify";
/// Most characters of a proposed task.
pub const TASK_MAX: usize = 20_000;
/// Most characters of a proposed title.
pub const TITLE_MAX: usize = 120;
/// Conversations one plugin may propose in one workspace a minute.
pub const PROPOSE_RATE: usize = 10;

/// Why a plugin's ask was not done. The text goes back to the plugin.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AskRefusal {
    /// The params are not the ask's: a field missing or too long, an agent the workspace does
    /// not have, a folder that is not an absolute path (`-32602`).
    #[error("{0}")]
    Invalid(String),
    /// Refused by a rule: an unknown workspace, a plugin not added there, a folder outside the
    /// workspace folder, a link to elsewhere (`-32001`).
    #[error("{0}")]
    Refused(String),
    /// Past the limit of a minute (`-32001`).
    #[error("rate limited: too many {0} from this plugin, wait a minute before the next")]
    RateLimited(&'static str),
    /// The core could not do it (no bell, the store failing, the server stopping) (`-32001`).
    #[error("{0}")]
    Unavailable(String),
}

impl AskRefusal {
    /// Whether it is the params' fault: answered `-32602` rather than `-32001`.
    pub fn is_invalid(&self) -> bool {
        matches!(self, Self::Invalid(_))
    }
}

/// A checked `conversation.propose`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// The agent's name, as a conversation stores it (`assistant`, `wiki.writer`).
    pub agent: String,
    /// The task, trimmed: the composer's text.
    pub task: String,
    /// The conversation's title, one line; `None`: made from the task.
    pub title: Option<String>,
    /// The absolute folder to work in, as given; `None`: as any new conversation.
    pub working_folder: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProposeInput {
    agent: String,
    task: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    working_folder: Option<String>,
}

impl Proposal {
    /// Reads and checks `params` (`{ agent, task, title?, workingFolder? }`), but not whether
    /// the agent exists or the folder is the workspace's: the engine does.
    pub fn parse(params: &Value) -> Result<Self, AskRefusal> {
        let input: ProposeInput = serde_json::from_value(params.clone())
            .map_err(|e| AskRefusal::Invalid(format!("{PROPOSE}: invalid params: {e}")))?;
        Self::checked(input.agent, input.task, input.title, input.working_folder)
    }

    /// Checks each field as [`Proposal::parse`] does.
    pub fn checked(
        agent: String,
        task: String,
        title: Option<String>,
        working_folder: Option<String>,
    ) -> Result<Self, AskRefusal> {
        let invalid = |why: String| Err(AskRefusal::Invalid(format!("{PROPOSE}: {why}")));
        let agent = agent.trim().to_owned();
        if agent.is_empty() {
            return invalid("`agent` is empty".into());
        }
        let task = task.trim().to_owned();
        if task.is_empty() {
            return invalid("`task` is empty".into());
        }
        if task.chars().count() > TASK_MAX {
            return invalid(format!("`task` is over {TASK_MAX} characters"));
        }
        let title = title
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty());
        if title
            .as_ref()
            .is_some_and(|t| t.chars().count() > TITLE_MAX)
        {
            return invalid(format!("`title` is over {TITLE_MAX} characters"));
        }
        let working_folder = working_folder.filter(|f| !f.trim().is_empty());
        if let Some(folder) = &working_folder
            && (!Path::new(folder).is_absolute() || folder.chars().any(char::is_control))
        {
            return invalid(format!(
                "`workingFolder` must be an absolute path: {folder:?}"
            ));
        }
        Ok(Self {
            agent,
            task,
            title,
            working_folder,
        })
    }
}

/// Where `folder` lies in the workspace folder `root`, compared by path components (letter case
/// ignored on Windows), never on the disk: `Ok(None)` for `root` itself, `Ok(Some(path))` for a
/// folder inside it (`/`-separated, relative to `root`, as a [`WorkingFolder`] keeps it).
/// Refused when it is outside `root` or names `.` or `..`.
pub fn folder_within(root: &str, folder: &str) -> Result<Option<String>, AskRefusal> {
    let outside = || {
        AskRefusal::Refused(format!(
            "{PROPOSE}: `workingFolder` {folder:?} is not the workspace folder nor inside it"
        ))
    };
    let parts = |p: &str| -> Option<Vec<String>> {
        Path::new(p)
            .components()
            .map(|c| match c {
                Component::CurDir | Component::ParentDir => None,
                other => Some(other.as_os_str().to_string_lossy().into_owned()),
            })
            .collect()
    };
    let (Some(root), Some(folder)) = (parts(root), parts(folder)) else {
        return Err(outside());
    };
    if folder.len() < root.len() || !root.iter().zip(&folder).all(|(a, b)| same(a, b)) {
        return Err(outside());
    }
    let rest = folder[root.len()..].join("/");
    if rest.is_empty() {
        return Ok(None);
    }
    crate::plugin::working_folder::check_path(&rest).map_err(|_| outside())?;
    Ok(Some(rest))
}

fn same(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// The working folder of a conversation proposed in `path` (relative to the workspace folder):
/// the one a conversation of the workspace already has there, as its filler made it, so the
/// chip reads the same; else one named after its last part, recorded as `plugin`'s.
pub fn proposed_folder<'a>(
    path: &str,
    plugin: &str,
    known: impl IntoIterator<Item = &'a WorkingFolder>,
) -> WorkingFolder {
    if let Some(found) = known.into_iter().find(|f| f.path == path) {
        return found.clone();
    }
    let label = path.rsplit('/').next().unwrap_or(path).to_owned();
    WorkingFolder {
        plugin: plugin.to_owned(),
        path: path.to_owned(),
        label,
        details: None,
    }
}

/// A checked `notify`: what the bell entry says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginNote {
    /// One line, at most [`crate::notify::TITLE_MAX`] characters (before the plugin's name).
    pub title: String,
    /// Plain text, at most [`crate::notify::BODY_MAX`].
    pub body: Option<String>,
    /// The button: a link of the plugin's own workspace.
    pub action: Option<NotifyAction>,
}

impl PluginNote {
    /// Reads `params` as `papote.notify` reads its input ([`parse_notify`]), then keeps the
    /// button to a link of `ws` ([`own_workspace_link`]).
    pub fn parse(ws: &WorkspaceSlug, params: &Value) -> Result<Self, AskRefusal> {
        let data = parse_notify(params)
            .map_err(|e| AskRefusal::Invalid(format!("{PLUGIN_NOTIFY}: {e}")))?;
        match &data.action {
            None => {}
            Some(NotifyAction::Link { link, .. }) if own_workspace_link(link, ws) => {}
            Some(NotifyAction::Link { link, .. }) => {
                return Err(AskRefusal::Refused(format!(
                    "{PLUGIN_NOTIFY}: action.link {link:?} leaves workspace {ws}: a plugin's \
                     button opens a place of its own workspace"
                )));
            }
            Some(_) => {
                return Err(AskRefusal::Refused(format!(
                    "{PLUGIN_NOTIFY}: a plugin's button takes a link, never a command"
                )));
            }
        }
        Ok(Self {
            title: data.title,
            body: data.body,
            action: data.action,
        })
    }
}

/// Whether `link`, a Papote link ([`crate::notify::is_papote_link`]: an in-app route or a
/// `show:` link), stays in workspace `ws`: a `/w/<slug>` path names `ws`, and so does every
/// `ws=` of its query. Any other route (Settings, Home) names no workspace and is kept.
pub fn own_workspace_link(link: &str, ws: &WorkspaceSlug) -> bool {
    if !crate::notify::is_papote_link(link) {
        return false;
    }
    let route = link
        .strip_prefix(crate::show_link::SHOW_PREFIX)
        .unwrap_or(link);
    let (path, after) = match route.find(['?', '#']) {
        Some(i) => route.split_at(i),
        None => (route, ""),
    };
    let mut segments = path.trim_start_matches('/').split('/');
    if segments.next() == Some("w") && segments.next() != Some(ws.as_str()) {
        return false;
    }
    let query = after
        .strip_prefix('?')
        .map(|q| q.split('#').next().unwrap_or_default())
        .unwrap_or_default();
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .all(|(key, value)| key != "ws" || value == ws.as_str())
}

/// The Activity entry of a `notify` titled `title` by `plugin` in `ws`, done or refused.
/// Interface `notify`, target the title (cut to [`crate::notify::TITLE_MAX`]).
pub fn notify_activity(
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    title: &str,
    done: &Result<(), AskRefusal>,
) -> Activity {
    let (outcome, reason) = outcome_of(done);
    let target = clip(title, crate::notify::TITLE_MAX, true).unwrap_or_else(|| "(no title)".into());
    Activity::one(
        ws.clone(),
        plugin,
        ActivityInterface::Notify,
        target,
        outcome,
        0,
        reason,
    )
}

/// The Activity entry of a `conversation.propose` by `plugin` in `ws`: interface
/// `conversation`, target the new conversation's id (or `no conversation`), reason the agent
/// and the title, or why it was refused.
pub fn propose_activity(
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    agent: Option<&str>,
    done: &Result<(ConversationId, String), AskRefusal>,
) -> Activity {
    let (target, outcome, reason) = match done {
        Ok((id, title)) => (
            id.to_string(),
            ActivityOutcome::Allowed,
            Some(format!(
                "proposed for {}: {title}",
                agent.unwrap_or("an agent")
            )),
        ),
        Err(e) => {
            let (outcome, reason) = outcome_of(&Err::<(), _>(e.clone()));
            ("no conversation".to_owned(), outcome, reason)
        }
    };
    Activity::one(
        ws.clone(),
        plugin,
        ActivityInterface::Conversation,
        target,
        outcome,
        0,
        reason,
    )
}

fn outcome_of(done: &Result<(), AskRefusal>) -> (ActivityOutcome, Option<String>) {
    match done {
        Ok(()) => (ActivityOutcome::Allowed, None),
        Err(e @ AskRefusal::Unavailable(_)) => (ActivityOutcome::Failed, Some(e.to_string())),
        Err(e) => (ActivityOutcome::Refused, Some(e.to_string())),
    }
}

/// At most `limit` uses a minute per key (a plugin in a workspace): the times of the uses in the
/// last minute, in memory (a restart forgets them). A key leaves once its minute has passed.
#[derive(Debug)]
pub struct RateBook<K> {
    limit: usize,
    sent: Mutex<HashMap<K, Vec<Timestamp>>>,
}

impl<K: Eq + Hash + Clone> RateBook<K> {
    /// A book allowing `limit` uses a minute per key.
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            sent: Mutex::default(),
        }
    }

    /// Whether one more use by `key` fits at `now`; when it does, it is counted.
    pub fn take(&self, key: &K, now: Timestamp) -> bool {
        self.take_many(key, now, 1)
    }

    /// Whether `n` more uses by `key` fit at `now`, all or none: when they do, all are counted.
    pub fn take_many(&self, key: &K, now: Timestamp, n: usize) -> bool {
        let mut sent = self.sent.lock().unwrap_or_else(|p| p.into_inner());
        let times = sent.entry(key.clone()).or_default();
        times.retain(|t| now.0 - t.0 < RATE_WINDOW_MS);
        let fits = times.len().saturating_add(n) <= self.limit;
        if fits {
            times.extend(std::iter::repeat_n(now, n));
        }
        sent.retain(|_, times| times.last().is_some_and(|t| now.0 - t.0 < RATE_WINDOW_MS));
        fits
    }
}

#[cfg(test)]
#[path = "plugin_asks_tests.rs"]
mod tests;
