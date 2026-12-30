//! `conversation.search`: the conversations of a workspace found by title or message text
//! ([`crate::conversation_search`]).

use super::{Engine, EngineError};
use crate::conversation_search::{ConversationSearchAnswer, SearchQuery};
use crate::ids::WorkspaceSlug;

impl Engine {
    /// The conversations of workspace `slug` that match what the person `typed`, the best
    /// `limit` first (read as 1 to 100), with how many match in all. Only what the workspace's
    /// list shows: ended ones too, never one pending deletion nor an automation's hidden run.
    /// `typed` is plain text, read up to its first 200 characters; one that holds no word
    /// finds nothing. Reads only, so it waits on no turn. The slug must exist.
    pub async fn search_conversations(
        &self,
        slug: &WorkspaceSlug,
        typed: &str,
        limit: u32,
    ) -> Result<ConversationSearchAnswer, EngineError> {
        self.workspace(slug).await?;
        let Some(query) = SearchQuery::parse(typed) else {
            return Ok(ConversationSearchAnswer::default());
        };
        Ok(self
            .ports
            .store
            .search_conversations(slug, &query, limit)
            .await?)
    }
}
