//! Secret conversations in the engine ([`crate::secret_conversations`]): how one starts, what
//! the person and the agent are told, what a conversation started from it inherits, and how it
//! is dropped.
//!
//! **Creation.** [`Engine::create_conversation_with_secret`] saves the header with
//! [`Conversation::secret`] set; the store then keeps it in memory. It works in no folder of its
//! own (nothing is made on disk) and refuses a provider that cannot run without keeping a
//! session file ([`Engine::ensure_secret_provider`]). A notice is saved in it, as a completed turn
//! of Papote's: the person reads it first, and it is part of the history every agent is sent.
//!
//! **Children.** A conversation started from a secret one (`papote.call_agent` in mode `new` or
//! `start`) is secret too; a nested run or a handoff stays in the caller's conversation.
//!
//! **Drop.** Closing or deleting a secret conversation removes it, and the secret conversations
//! started from it, from memory for good ([`Engine::drop_secret_held`]): there is no undo window.

use super::{Engine, EngineError};
use crate::conversation::{Conversation, ConversationState, Turn, TurnStatus};
use crate::ids::{ConversationId, MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::send_message::notice_text;
use crate::store::ChangeSet;
use crate::view::Topic;

/// The line the agent of a secret conversation reads in its instructions, on every step.
pub(super) const CONTEXT_LINE: &str = "This conversation is secret: Papote keeps it in memory \
only and it is lost when Papote restarts. Nothing of it is written to the Activity log, the \
logs, the usage or cost records, and the Teacher learns nothing from it. Conversations you \
start from it are secret too. The person may share secrets here: never repeat them outside \
this conversation, never put them in a file, a command or a conversation that is not secret.";

/// The first line of the notice saved when a secret conversation starts.
const NOTICE_HEAD: &str = "this conversation is secret";

/// The text of the notice: what a secret conversation is and what it is not.
pub(super) fn notice_body() -> String {
    "Kept in memory only: it is lost when Papote restarts, and closing or deleting it drops it \
     for good. Not in Activity, the logs, usage or cost: nothing about it is recorded. The \
     Teacher does not learn from it. Conversations started from it are secret too. With a CLI \
     provider (Claude Code), the CLI keeps no session: Papote sends it the whole history again \
     on each turn."
        .to_owned()
}

/// The conversations started from `id`, directly or through those it started, among `all`
/// (`prepared_by` links, whether the task was sent or left in the composer), deepest first.
fn started_from(all: &[Conversation], id: &ConversationId) -> Vec<Conversation> {
    let mut found: Vec<Conversation> = Vec::new();
    let mut frontier = vec![id.clone()];
    while let Some(parent) = frontier.pop() {
        for conv in all {
            let child = conv
                .prepared_by
                .as_ref()
                .is_some_and(|by| by.conversation == parent);
            if child && conv.id != *id && !found.iter().any(|f| f.id == conv.id) {
                found.push(conv.clone());
                frontier.push(conv.id.clone());
            }
        }
    }
    found.reverse();
    found
}

impl Engine {
    /// [`Engine::create_conversation_with`], secret when `secret`: it is kept in memory only,
    /// and told so ([`Conversation::secret`]). The answer holds the notice.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] when the chosen provider cannot run a secret conversation (a CLI
    /// that cannot turn its session saving off), as for any new conversation otherwise.
    pub async fn create_conversation_with_secret(
        &self,
        slug: Option<&crate::ids::WorkspaceSlug>,
        choice: &crate::choice::ChoicePatch,
        own_working_folder: Option<bool>,
        secret: bool,
    ) -> Result<Conversation, EngineError> {
        self.create_marked(slug, choice, own_working_folder, None, secret)
            .await
    }

    /// Whether `provider` can run a secret conversation: an outside agent that keeps no session
    /// file ([`crate::outside::OutsideAgent::keeps_no_session`]), or a provider that runs no
    /// whole turns.
    ///
    /// # Errors
    /// [`EngineError::Invalid`] naming the provider.
    pub(super) fn ensure_secret_provider(&self, provider: &str) -> Result<(), EngineError> {
        let Some(found) = self.ports.providers.get(provider) else {
            return Ok(());
        };
        match found.outside() {
            Some(agent) if !agent.keeps_no_session() => Err(EngineError::Invalid(format!(
                "{} cannot run a secret conversation: it cannot turn its session saving off, so \
                 the conversation would stay in its own files. Pick another provider.",
                found.label()
            ))),
            _ => Ok(()),
        }
    }

    /// Saves the notice of a new secret conversation `conv`, as the message of a completed turn
    /// of Papote's, and publishes it. Returns the header as saved.
    pub(super) async fn add_secret_notice(
        &self,
        conv: &Conversation,
    ) -> Result<Conversation, EngineError> {
        let now = self.ports.clock.now();
        let turn = Turn {
            id: RunId::generate(self.ports.ids.as_ref()),
            conversation_id: conv.id.clone(),
            status: TurnStatus::Completed,
            steps: 0,
            step_allowance: 0,
            cost_micros: 0,
            cost_allowance_micros: 0,
            plan_micros: None,
            plan_mark: None,
            interrupted: false,
            started_at: now,
            ended_at: Some(now),
            parent: None,
            handed_from: Vec::new(),
            unattended: false,
            pool: None,
        };
        let message = Message::new(
            MessageId::generate(self.ports.ids.as_ref()),
            conv.id.clone(),
            turn.id.clone(),
            Role::User,
            MessageStatus::Complete,
            now,
            vec![Block::Text {
                text: notice_text(NOTICE_HEAD, &notice_body()),
            }],
        );
        self.commit(ChangeSet {
            messages: vec![message.clone()],
            turns: vec![turn],
            ..Default::default()
        })
        .await?;
        self.publish_message(&message);
        let conv = self.conversation(&conv.id).await?;
        self.publish_conversation(&conv);
        Ok(conv)
    }

    /// Drops secret conversation `conv`, which the caller holds, and every secret conversation
    /// started from it, from memory for good: their turns' leftovers, pages and agent files go
    /// with them, and the lists and topics say they are gone.
    ///
    /// # Errors
    /// `Conflict` when one of them runs a turn (nothing is dropped then); `Busy` while another
    /// action holds one.
    pub(super) async fn drop_secret_held(&self, conv: &Conversation) -> Result<(), EngineError> {
        let all = self.ports.store.all_conversations().await?;
        let children = started_from(&all, &conv.id);
        let mut holds = Vec::new();
        for child in &children {
            if child.state == ConversationState::Working {
                return Err(EngineError::Conflict(
                    "a conversation started from this one is running a turn; stop it first".into(),
                ));
            }
            holds.push(self.hold(&child.id)?);
        }
        for dropped in children.iter().chain(std::iter::once(conv)) {
            self.drop_secret_one(dropped).await?;
        }
        drop(holds);
        Ok(())
    }

    /// Drops one secret conversation from the store and from what the engine keeps of it.
    async fn drop_secret_one(&self, conv: &Conversation) -> Result<(), EngineError> {
        let open: Vec<Turn> = self
            .ports
            .store
            .turns(&conv.id)
            .await?
            .into_iter()
            .filter(|t| matches!(t.status, TurnStatus::Running | TurnStatus::Waiting))
            .collect();
        // For a secret conversation the store purges at once.
        self.ports
            .store
            .mark_deleted(&conv.id, self.ports.clock.now())
            .await?;
        for turn in &open {
            self.turn_over(&turn.id);
        }
        self.publish_removed(conv);
        self.ports.sink.gone(&Topic::Conversation(conv.id.clone()));
        self.forget(&conv.id);
        self.close_page(&conv.id).await;
        self.tell_outside_agents(&conv.id).await;
        Ok(())
    }
}
