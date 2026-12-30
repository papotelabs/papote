//! Who may watch which page (wiki: Browser plugin, decisions 7, 14 and 16; piece 9).
//!
//! A stream is started by the shell for one of a plugin's views, which it names as it names the
//! view of a `plugin.call` (`shell.tab:browser`, decision 16). The rules:
//!
//! - the plugin is added to the workspace and its grant there holds `permissions.host:
//!   ["browser"]` (the same grant its backend's `browser.*` requests need, piece 7);
//! - the view is one its manifest declares (else `-32602`, as `plugin.call`) and marks
//!   `actsForPerson`: only such a view shows the person what a browser page holds;
//! - the page is the **person's**, or the page of a **conversation of that same workspace**:
//!   the watch view of an agent's page (decision 7), read-only until the person takes it over
//!   ([`super::relay::may_relay`]).
//!   A conversation of another workspace, or of none, is refused exactly as one that does not
//!   exist ([`of_workspace`]): a workspace's Browser tab lists its own conversations' pages,
//!   and learns nothing of the others'.
//!
//! The shell is trusted (it holds the per-launch token) and could name any view; what is checked
//! is that the named view may do this, so a plugin whose tab does not act for the person, or
//! that lacks the grant, never gets a page drawn for it.

use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::plugin::browser::{PageOwner, of_workspace};
use crate::plugin::view_ref::ViewRef;

/// What [`may_watch`] judges, as the server reads it at the stream's start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchFacts {
    /// The plugin is added to the workspace.
    pub added: bool,
    /// Its grant there holds `browser` and `browser.person`.
    pub granted: bool,
    /// Whether the view acts for the person; `Err` (why) when the manifest declares no such
    /// view, or the plugin is not found.
    pub acts_for_person: Result<bool, String>,
    /// For a conversation's page: `None` when the conversation does not exist, else its
    /// workspace (`None` for one outside any). Ignored for the person's page.
    pub conversation: Option<Option<WorkspaceSlug>>,
}

/// Why a stream was refused, by the JSON-RPC error it becomes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WatchRefusal {
    /// A view the manifest does not declare: `-32602`, as `plugin.call` answers.
    #[error("{0}")]
    Invalid(String),
    /// The plugin is not added, or the conversation is not this workspace's (it does not exist,
    /// or is another workspace's or none's): `-32001`.
    #[error("{1}")]
    NotFound(NotFoundReason, String),
    /// The plugin may not show this page: `-32002`.
    #[error("{0}")]
    Refused(String),
}

/// Whether `view` of `plugin` in `workspace` may watch `page`, from `facts`.
pub fn may_watch(
    workspace: &WorkspaceSlug,
    plugin: &str,
    view: &ViewRef,
    page: &PageOwner,
    facts: &WatchFacts,
) -> Result<(), WatchRefusal> {
    if !facts.added {
        return Err(WatchRefusal::NotFound(
            NotFoundReason::NotAdded,
            format!("plugin {plugin} is not added to workspace {workspace}"),
        ));
    }
    let acts = facts
        .acts_for_person
        .clone()
        .map_err(|why| WatchRefusal::Invalid(format!("plugin {plugin}: {why}")))?;
    if !facts.granted {
        return Err(WatchRefusal::Refused(format!(
            "plugin {plugin} is not granted the browser for the person (permissions.host: \
             [\"browser\", \"browser.person\"]) in workspace {workspace}, so none of its views \
             shows a browser page"
        )));
    }
    if !acts {
        return Err(WatchRefusal::Refused(format!(
            "the plugin's view {view} does not act for the person (its manifest entry has no \
             `actsForPerson: true`), so it shows no browser page"
        )));
    }
    let PageOwner::Conversation(id) = page else {
        return Ok(());
    };
    // Another workspace's conversation, or one outside any, is answered as one that does not
    // exist: the refusal never tells this workspace's view that it does, nor where.
    match of_workspace(workspace, facts.conversation.as_ref()) {
        true => Ok(()),
        false => Err(WatchRefusal::NotFound(
            NotFoundReason::UnknownConversation,
            format!("conversation {id}"),
        )),
    }
}
