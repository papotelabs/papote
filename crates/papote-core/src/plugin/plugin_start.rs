//! What a plugin's **view** may ask to have run, after the person's go-ahead on a card Papote's
//! shell draws (never a backend: [`crate::plugin::plugin_asks`] has what a backend may ask):
//! - **`conversation.startPrepare`** `{ conversations: [{ agent, task, title? }] }` → `{ token,
//!   conversations: [{ agent, title, task }] }`: one to [`START_MAX`] conversations, each checked
//!   as `conversation.propose` checks, the whole list refused when one entry is not valid.
//!   Nothing starts. The list is kept here under a one-time token bound to the workspace, the
//!   plugin and the list, and the shell draws its card from the answer.
//! - **`conversation.start`** `{ token }` → `{ started: [{ id, title }] }`: the person pressed
//!   Start. The token is taken once ([`PendingStarts::take`]) and exactly the list it holds
//!   starts, each as `papote.call_agent` in mode `start` does, running at once.
//! - **`conversation.startCancel`** `{ token }` → `{}`: drops the token.
//!
//! Each conversation started counts against the limit of `conversation.propose`
//! ([`crate::plugin::plugin_asks::PROPOSE_RATE`] a minute per plugin and workspace), checked for
//! the whole list before the first starts. The token is never put in an error or an Activity
//! entry.

use crate::ids::{ConversationId, IdGen, WorkspaceSlug};
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::names::PluginId;
use crate::plugin::plugin_asks::{AskRefusal, PROPOSE, Proposal};
use crate::time::Timestamp;
use std::collections::HashMap;
use std::sync::Mutex;

/// The server method (a view only) that checks a list and keeps it for the person's go-ahead.
pub const START_PREPARE: &str = "conversation.startPrepare";
/// The server method (a view only) that starts the list a token holds.
pub const START: &str = "conversation.start";
/// The server method (a view only) that drops a token.
pub const START_CANCEL: &str = "conversation.startCancel";
/// Most conversations one `conversation.startPrepare` may list.
pub const START_MAX: usize = 10;
/// How long a token lives, in milliseconds.
pub const TOKEN_TTL_MS: i64 = 10 * 60_000;
/// Most lists waiting for a go-ahead at once, over every workspace and plugin.
pub const PENDING_MAX: usize = 64;
/// Most lists waiting at once for one plugin in one workspace, so one plugin cannot fill the
/// store for the others.
pub const PENDING_PER_PLUGIN: usize = 4;

/// One entry of a `conversation.startPrepare`, as the view sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartInput {
    /// The agent's name.
    pub agent: String,
    /// The task, the conversation's first message.
    pub task: String,
    /// The title, one line; `None`: made from the task.
    pub title: Option<String>,
}

impl StartInput {
    /// An entry of a list to start.
    pub fn new(agent: String, task: String, title: Option<String>) -> Self {
        Self { agent, task, title }
    }
}

/// A checked entry, with its final title: what the card shows and what then starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartEntry {
    /// The agent's name, one the workspace has.
    pub agent: String,
    /// The title: the one given, else made from the task.
    pub title: String,
    /// The task, trimmed.
    pub task: String,
}

/// A conversation that was started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartedConversation {
    /// Its id.
    pub id: ConversationId,
    /// The agent it runs.
    pub agent: String,
    /// Its title.
    pub title: String,
}

/// Checks `inputs` as `conversation.propose` checks each: one to [`START_MAX`] entries, none
/// refused.
///
/// # Errors
/// [`AskRefusal::Invalid`] for an empty or too long list, or the first entry that is not valid
/// (the message names its index); nothing is kept of the others.
pub fn check_inputs(inputs: Vec<StartInput>) -> Result<Vec<Proposal>, AskRefusal> {
    if inputs.is_empty() || inputs.len() > START_MAX {
        return Err(AskRefusal::Invalid(format!(
            "{START_PREPARE}: `conversations` takes 1 to {START_MAX} entries, not {}",
            inputs.len()
        )));
    }
    inputs
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            Proposal::checked(e.agent, e.task, e.title, None).map_err(|refusal| {
                let said = refusal.to_string();
                let why = said.strip_prefix(&format!("{PROPOSE}: ")).unwrap_or(&said);
                AskRefusal::Invalid(format!("{START_PREPARE}: conversations[{i}]: {why}"))
            })
        })
        .collect()
}

#[derive(Debug)]
struct Pending {
    ws: WorkspaceSlug,
    plugin: PluginId,
    entries: Vec<StartEntry>,
    expires: i64,
}

/// The lists waiting for the person's go-ahead, each under a one-time token. In memory: a
/// restart forgets them, and the card's Start is then refused.
#[derive(Default)]
pub struct PendingStarts {
    kept: Mutex<HashMap<String, Pending>>,
}

/// Only the count: the keys are live tokens, never printed.
impl std::fmt::Debug for PendingStarts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingStarts")
            .field("waiting", &self.len())
            .finish()
    }
}

/// A fresh go-ahead token: `st_` and 128 random bits in hex, from `ids`
/// ([`IdGen::secret_bytes`]).
///
/// # Errors
/// [`AskRefusal::Unavailable`] when `ids` has no randomness to give.
pub fn new_token(ids: &dyn IdGen) -> Result<String, AskRefusal> {
    let bytes = ids.secret_bytes().ok_or_else(|| {
        AskRefusal::Unavailable(format!(
            "{START_PREPARE}: no source of randomness for the go-ahead"
        ))
    })?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("st_{hex}"))
}

fn gone() -> AskRefusal {
    AskRefusal::Refused(format!(
        "{START}: this go-ahead is unknown, expired or already used: nothing was started"
    ))
}

impl PendingStarts {
    fn kept(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pending>> {
        self.kept.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Keeps `entries` for `plugin` in `ws` under `token` until `now` + [`TOKEN_TTL_MS`]; the
    /// lists past their time leave first.
    ///
    /// # Errors
    /// [`AskRefusal::Unavailable`] when [`PENDING_MAX`] lists already wait, or
    /// [`PENDING_PER_PLUGIN`] for this plugin in this workspace.
    pub fn put(
        &self,
        token: String,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        entries: Vec<StartEntry>,
        now: Timestamp,
    ) -> Result<(), AskRefusal> {
        let mut kept = self.kept();
        kept.retain(|_, p| p.expires > now.0);
        if kept.len() >= PENDING_MAX {
            return Err(AskRefusal::Unavailable(format!(
                "{START_PREPARE}: too many conversations wait for a go-ahead, try again later"
            )));
        }
        if kept
            .values()
            .filter(|p| &p.ws == ws && &p.plugin == plugin)
            .count()
            >= PENDING_PER_PLUGIN
        {
            return Err(AskRefusal::Unavailable(format!(
                "{START_PREPARE}: this plugin already has {PENDING_PER_PLUGIN} lists waiting for a \
                 go-ahead, try again when the person has answered one"
            )));
        }
        kept.insert(
            token,
            Pending {
                ws: ws.clone(),
                plugin: plugin.clone(),
                entries,
                expires: now.0.saturating_add(TOKEN_TTL_MS),
            },
        );
        Ok(())
    }

    /// Takes the list under `token`, once: the token is gone whatever the outcome.
    ///
    /// # Errors
    /// [`AskRefusal::Refused`] when the token is unknown, expired, used, or bound to another
    /// workspace or plugin (the answer does not say which).
    pub fn take(
        &self,
        token: &str,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        now: Timestamp,
    ) -> Result<Vec<StartEntry>, AskRefusal> {
        let pending = self.kept().remove(token).ok_or_else(gone)?;
        if pending.expires <= now.0 || &pending.ws != ws || &pending.plugin != plugin {
            return Err(gone());
        }
        Ok(pending.entries)
    }

    /// Drops the list under `token` when it is `plugin`'s in `ws`; nothing otherwise.
    pub fn cancel(&self, token: &str, ws: &WorkspaceSlug, plugin: &PluginId) {
        let mut kept = self.kept();
        if kept
            .get(token)
            .is_some_and(|p| &p.ws == ws && &p.plugin == plugin)
        {
            kept.remove(token);
        }
    }

    /// How many lists wait.
    pub fn len(&self) -> usize {
        self.kept().len()
    }

    /// Whether none waits.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The Activity entries of a `conversation.start` by `plugin` in `ws`: one per conversation
/// started (interface `conversation`, target its id, reason the agent and the title), or one
/// `no conversation` entry with the refusal. Never the token.
pub fn start_activities(
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    done: &Result<Vec<StartedConversation>, AskRefusal>,
) -> Vec<Activity> {
    let entry = |target: String, outcome, reason| {
        Activity::one(
            ws.clone(),
            plugin,
            ActivityInterface::Conversation,
            target,
            outcome,
            0,
            reason,
        )
    };
    match done {
        Ok(started) => started
            .iter()
            .map(|s| {
                entry(
                    s.id.to_string(),
                    ActivityOutcome::Allowed,
                    Some(format!("started for {}: {}", s.agent, s.title)),
                )
            })
            .collect(),
        Err(e) => {
            let outcome = match e {
                AskRefusal::Unavailable(_) => ActivityOutcome::Failed,
                _ => ActivityOutcome::Refused,
            };
            vec![entry(
                "no conversation".to_owned(),
                outcome,
                Some(e.to_string()),
            )]
        }
    }
}

#[cfg(test)]
#[path = "plugin_start_tests.rs"]
mod tests;
