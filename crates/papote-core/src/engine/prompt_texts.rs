//! Reading back the exact text a model call was given ([`crate::prompt_texts`]), for the
//! Instructions details of a reply (`conversation.promptText`).

use super::{Engine, EngineError};
use crate::ids::ConversationId;
use crate::prompt_texts::is_fingerprint;

impl Engine {
    /// The text kept under `fingerprint`, one a message of `conversation` names: the whole
    /// system prompt a call sent, or one of the files that went into it. `None` when it is not
    /// stored: the call was recorded before texts were kept, or no message of this conversation
    /// names that fingerprint, so a text is never read through a conversation it was not given
    /// in. An unknown conversation (or one pending deletion) is not found; a `fingerprint` that
    /// is not 40 lowercase hex digits is invalid.
    pub async fn prompt_text(
        &self,
        conversation: &ConversationId,
        fingerprint: &str,
    ) -> Result<Option<String>, EngineError> {
        if !is_fingerprint(fingerprint) {
            return Err(EngineError::Invalid(
                "fingerprint must be 40 lowercase hexadecimal digits".into(),
            ));
        }
        self.conversation(conversation).await?;
        Ok(self
            .ports
            .store
            .prompt_text(conversation, fingerprint)
            .await?)
    }
}
