//! Which conversations are a runner's workspace's, for the Browser plugin's requests that name
//! an agent's page or a conversation: the tab list, `tab_close`, `tab_duplicate`, `share` and
//! `browser.pages` ([`crate::requests_browser_tabs`]); and for an agent naming a person's tab,
//! which is its workspace's ([`agents_tab`]).
//!
//! Decided by the conversation's workspace as the core stores it, read at each request
//! ([`of_workspace`], the rule the shell's streams follow too), never by what the runner saw:
//! a runner restarted after an idle stop, a crash or a reload still knows every live page of
//! its workspace. A conversation of another workspace, or of none, is one that does not exist.

use crate::callers::Caller;
use crate::host::Inner;
use crate::requests_browser::BrowserAccess;
use crate::rpc_codes::REFUSED;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::browser::{PageOwner, TabId, TabList, TabRef, no_tab, of_workspace};
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Weak};

/// Whether a conversation is the runner's workspace's now; `Err` when the store could not say.
pub(crate) type Home = Arc<
    dyn Fn(ConversationId) -> Pin<Box<dyn Future<Output = Result<bool, String>> + Send>>
        + Send
        + Sync,
>;

/// The rule of `ws`, read from the host `inner`: what the core it is bound to stores of the
/// conversation ([`crate::Host::set_conversations`]). No conversation is once the host is gone.
pub(crate) fn home(inner: Weak<Inner>, ws: WorkspaceSlug) -> Home {
    Arc::new(move |conversation| {
        let (inner, ws) = (inner.clone(), ws.clone());
        Box::pin(async move {
            let Some(inner) = inner.upgrade() else {
                return Ok(false);
            };
            let core = inner.conversations();
            let stored = core
                .conversation_workspace(&conversation)
                .await
                .map_err(|e| e.to_string())?;
            Ok(of_workspace(&ws, stored.as_ref()))
        })
    })
}

/// No conversation is the workspace's: a runner with no core (the default, tests).
pub(crate) fn nobody() -> Home {
    Arc::new(|_| Box::pin(async { Ok(false) }))
}

/// Whether a list of the view (the tab list, `browser.pages`) keeps `conversation`'s page: one
/// of the workspace's. A store that cannot say leaves that page out, logged, and the rest of the
/// list stands: one agent's page never costs the person their own tabs. A request naming that
/// page is still refused ([`is_home`]).
pub(crate) async fn listed_here(
    access: &BrowserAccess,
    method: &str,
    conversation: &ConversationId,
) -> bool {
    match is_home(access, method, conversation).await {
        Ok(home) => home,
        Err((_, why)) => {
            eprintln!("papote-server: {why}; its page is left out of the list");
            false
        }
    }
}

/// Whether `conversation` is the workspace of `access`'s, for `method`. A store that cannot
/// say refuses the request: the page is neither taken for another's nor shown.
pub(crate) async fn is_home(
    access: &BrowserAccess,
    method: &str,
    conversation: &ConversationId,
) -> Result<bool, (i64, String)> {
    (access.home)(conversation.clone()).await.map_err(|why| {
        (
            REFUSED,
            format!("{method}: cannot read whose conversation {conversation} is: {why}"),
        )
    })
}

/// The conversations of `list`'s agent pages that are the workspace's, for the person's view
/// (an agent's list keeps its own page by its caller alone). A page whose conversation the store
/// could not place is left out, the rest kept ([`listed_here`]).
pub(crate) async fn own_pages(
    access: &BrowserAccess,
    method: &str,
    caller: &Caller,
    list: &TabList,
) -> HashSet<ConversationId> {
    let mut mine = HashSet::new();
    if matches!(caller, Caller::Tool(..)) {
        return mine;
    }
    for info in &list.tabs {
        if let PageOwner::Conversation(id) = &info.page
            && listed_here(access, method, id).await
        {
            mine.insert(id.clone());
        }
    }
    mine
}

/// Refuses an agent naming the person's tab `tab` when its conversation is not the workspace's
/// (another's, or none's): the workspace's tabs are not its to ask for nor to use, and the tab is
/// answered as one that is not there ([`no_tab`]), as the engine answers a tab it lacks.
pub(crate) async fn agents_tab(
    access: &BrowserAccess,
    method: &str,
    conversation: &ConversationId,
    tab: TabId,
) -> Result<(), (i64, String)> {
    match is_home(access, method, conversation).await? {
        true => Ok(()),
        false => Err(crate::requests_browser::code(no_tab(tab))),
    }
}

/// The agent page `text` names when it is another workspace's (or nobody's): a view's request
/// on it is answered as on a page that does not exist, without reaching the engine.
pub(crate) async fn foreign_page(
    access: &BrowserAccess,
    method: &str,
    text: &str,
) -> Result<Option<TabRef>, (i64, String)> {
    Ok(match TabRef::parse(text) {
        Ok(TabRef::Agent(id)) if !is_home(access, method, &id).await? => Some(TabRef::Agent(id)),
        _ => None,
    })
}
