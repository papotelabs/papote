//! The titles a prepared conversation's `conversation` inputs show (wiki: Prepared
//! conversations, A preset): read from the store at each render and start, so a title changed
//! since the preview changes the text and `prepared.start` answers `changed`.

use super::{Engine, EngineError};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::presets::inputs::ConversationTitles;

impl Engine {
    /// The titles of `ids` that are conversations of workspace `slug`, not deleted (the store
    /// hides those). Any other id is left out, whether unknown, deleted or of another
    /// workspace, so the render refuses each the same way and tells nothing of the others.
    pub async fn prepared_titles(
        &self,
        slug: &WorkspaceSlug,
        ids: impl IntoIterator<Item = ConversationId>,
    ) -> Result<ConversationTitles, EngineError> {
        let mut titles = ConversationTitles::new();
        for id in ids {
            if titles.contains_key(&id) {
                continue;
            }
            if let Some(conv) = self.ports.store.conversation(&id).await?
                && conv.workspace.as_ref() == Some(slug)
            {
                titles.insert(id, conv.title);
            }
        }
        Ok(titles)
    }
}
