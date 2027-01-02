//! New conversations, and those started from a prepared conversation (wiki: Prepared
//! conversations, Screens 1A): such a conversation keeps the preset's title of that time, so
//! the list says "prepared: <title>".

use super::{Engine, EngineError};
use crate::choice::ChoicePatch;
use crate::conversation::Conversation;
use crate::ids::WorkspaceSlug;
use crate::store::ChangeSet;

impl Engine {
    /// [`Engine::create_conversation_with`], marked as started from the prepared conversation
    /// titled `preset_title` ([`Conversation::preset_title`]). A title only: the preset's setup
    /// is what `choice` says, never an approval level from it.
    pub async fn create_preset_conversation(
        &self,
        slug: &WorkspaceSlug,
        choice: &ChoicePatch,
        own_working_folder: Option<bool>,
        preset_title: &str,
    ) -> Result<Conversation, EngineError> {
        self.create_marked(
            Some(slug),
            choice,
            own_working_folder,
            Some(preset_title.to_owned()),
            false,
        )
        .await
    }

    /// Creates, saves and publishes a new conversation: what
    /// [`Engine::create_conversation_with`] says, with `preset_title` set before it is saved.
    /// A `secret` one ([`Conversation::secret`]) is saved as such from the first write, works in
    /// no folder of its own and starts with its notice.
    pub(super) async fn create_marked(
        &self,
        slug: Option<&WorkspaceSlug>,
        choice: &ChoicePatch,
        own_working_folder: Option<bool>,
        preset_title: Option<String>,
        secret: bool,
    ) -> Result<Conversation, EngineError> {
        let (mut conv, ws) = self.resolved_conversation(slug, choice).await?;
        if secret {
            self.ensure_secret_provider(&conv.provider)?;
            conv.secret = true;
        } else if let (Some(slug), Some(ws)) = (slug, &ws) {
            let wanted = own_working_folder.unwrap_or(ws.settings.own_working_folder_by_default);
            conv.own_working_folder = wanted && self.has_working_folder_filler(slug).await?;
        }
        conv.preset_title = preset_title;
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        if secret {
            return self.add_secret_notice(&conv).await;
        }
        Ok(conv)
    }
}
