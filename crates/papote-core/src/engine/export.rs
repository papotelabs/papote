//! `conversation.export`: a conversation as a document a reviewer can read
//! ([`crate::export`] shapes it; this reads it).

use super::{Engine, EngineError};
use crate::export::{ConversationExport, document};
use crate::ids::ConversationId;

impl Engine {
    /// The exported document of conversation `id`, stamped now and with `papote_version`.
    /// [`EngineError::NotFound`] for an unknown (or purged) conversation. Reads only: a turn
    /// under way is exported as last saved.
    pub async fn export_conversation(
        &self,
        id: &ConversationId,
        papote_version: &str,
    ) -> Result<ConversationExport, EngineError> {
        let snapshot = self.conversation_snapshot(id).await?;
        Ok(document(snapshot, self.ports.clock.now(), papote_version))
    }
}
