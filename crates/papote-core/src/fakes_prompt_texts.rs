//! The instruction texts of [`super::MemoryStore`] ([`crate::prompt_texts`]), kept as the
//! SQLite store keeps them: once per fingerprint, and only while a message names it.

use super::{MemoryStore, Tables, lock};
use crate::ids::ConversationId;
use crate::message::Message;
use crate::prompt_texts::{PromptText, PromptTextStore};
use crate::store::StoreError;
use async_trait::async_trait;

/// Whether `message`'s record names `fingerprint`.
fn names(message: &Message, fingerprint: &str) -> bool {
    message
        .prompt_sources
        .as_ref()
        .is_some_and(|record| record.fingerprints().any(|f| f == fingerprint))
}

impl Tables {
    /// Keeps each of `texts` that a message held names and that is not kept yet. Called once
    /// the commit's messages are written.
    pub(super) fn keep_prompt_texts(&mut self, texts: Vec<PromptText>) {
        for text in texts {
            let named = self.messages.values().any(|m| names(m, &text.fingerprint));
            if named {
                self.prompt_texts
                    .entry(text.fingerprint)
                    .or_insert(text.text);
            }
        }
    }

    /// Drops the texts no message names any more. Called once messages are removed, or saved
    /// again with another record.
    pub(super) fn sweep_prompt_texts(&mut self) {
        let messages = &self.messages;
        self.prompt_texts
            .retain(|fingerprint, _| messages.values().any(|m| names(m, fingerprint)));
    }
}

impl MemoryStore {
    /// How many texts are kept, to check that one is kept once and dropped when unnamed.
    pub fn prompt_texts_kept(&self) -> usize {
        lock(&self.tables).prompt_texts.len()
    }
}

#[async_trait]
impl PromptTextStore for MemoryStore {
    async fn prompt_text(
        &self,
        conversation: &ConversationId,
        fingerprint: &str,
    ) -> Result<Option<String>, StoreError> {
        let t = lock(&self.tables);
        let named = t
            .messages
            .values()
            .any(|m| &m.conversation_id == conversation && names(m, fingerprint));
        let text = t.prompt_texts.get(fingerprint).filter(|_| named);
        Ok(text.map(|text| text.to_string()))
    }
}
