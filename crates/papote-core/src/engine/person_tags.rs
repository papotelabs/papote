//! The person's tags on a conversation (`conversation.setTags`): the whole list replaced, by
//! the rules of `papote.tag` ([`normalize_tags`]: lower case, white space as `-`, 1 to 32
//! characters each, duplicates dropped), at most 12, or refused whole.
//!
//! **While a turn runs** the loop owns the conversation's record, so the list is handed to it
//! as a plugin's change is ([`super::plugin_tags`]): a [`TagOp::Replace`] its next save puts in
//! its record ([`super::run::Run::sync_tags`]) and publishes with the header, or that
//! [`Engine::settle_tags`] saves once it is done. **Otherwise** the list is saved and published
//! here (`conversation/<id>`, `conversations`, the workspace's topic), the conversation held.

use super::{Engine, EngineError};
use crate::housekeeping::normalize_tags;
use crate::ids::ConversationId;
use crate::plugin::conversation_tags::TagOp;
use crate::store::ChangeSet;

impl Engine {
    /// Replaces conversation `id`'s tags with `tags`, normalised ([`normalize_tags`]); answers
    /// the list as kept. The same list changes nothing. Works inside a workspace or outside any,
    /// on an ended conversation too.
    ///
    /// # Errors
    /// `Invalid` for a tag empty or longer than 32 characters once normalised, or more than 12
    /// tags; `NotFound` for an unknown conversation; `Conflict` for an automation's hidden run
    /// (read only), and once the server is stopping.
    pub async fn set_conversation_tags(
        &self,
        id: &ConversationId,
        tags: &[String],
    ) -> Result<Vec<String>, EngineError> {
        let tags = normalize_tags(tags).map_err(EngineError::Invalid)?;
        self.refuse_hidden(id).await?;
        loop {
            let signals = match self.hold_when_free(id, None).await {
                Ok(_hold) => return self.save_person_tags(id, tags).await,
                Err(Some(signals)) => signals,
                Err(None) => {
                    return Err(EngineError::Conflict(super::shutdown::STOPPING.into()));
                }
            };
            // Known: else `NotFound`, as when no turn runs.
            self.conversation(id).await?;
            let handed = signals.change_tags(|pending| pending.push(TagOp::Replace(tags.clone())));
            if handed.is_some() {
                return Ok(tags);
            }
            // The loop is done saving: once it let go, the conversation is held here.
            signals.ended.wait().await;
        }
    }

    /// Saves and publishes `tags` on conversation `id`, which the caller holds.
    async fn save_person_tags(
        &self,
        id: &ConversationId,
        tags: Vec<String>,
    ) -> Result<Vec<String>, EngineError> {
        let mut conv = self.conversation(id).await?;
        if conv.tags == tags {
            return Ok(tags);
        }
        conv.tags.clone_from(&tags);
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(tags)
    }
}
