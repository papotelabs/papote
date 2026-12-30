//! Which conversations' pages are a workspace's (wiki: Browser plugin, decisions 14 and 16): the
//! one rule behind every request of a workspace's view that names an agent's page. The streams
//! of the shell ([`super::screencast::may_watch`]) and the host's tab family, `browser.pages`
//! and `browser.share` all decide by it.
//!
//! The engine is one for every workspace, so it holds every conversation's page; a workspace's
//! view acts only on its own conversations' pages, and one of another workspace, or of none,
//! is answered exactly as one that does not exist: the view never learns it is there.
//!
//! Decided by the conversation's workspace **as stored**, read at each request, never by what
//! a runner saw: a runner restarted (idle, crashed, reloaded) still knows its workspace's pages.

use crate::ids::WorkspaceSlug;

/// Whether a conversation whose stored workspace is `stored` is one of `workspace`'s. `stored`
/// is `None` when no such conversation exists, `Some(None)` for one outside any workspace:
/// neither is.
pub fn of_workspace(workspace: &WorkspaceSlug, stored: Option<&Option<WorkspaceSlug>>) -> bool {
    matches!(stored, Some(Some(home)) if home == workspace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_stored_conversation_of_that_workspace_is_its() {
        let ws = |s: &str| WorkspaceSlug::parse(s).expect("a slug");
        assert!(of_workspace(&ws("dev"), Some(&Some(ws("dev")))));
        assert!(!of_workspace(&ws("dev"), Some(&Some(ws("other")))));
        assert!(!of_workspace(&ws("dev"), Some(&None)));
        assert!(!of_workspace(&ws("dev"), None));
    }
}
