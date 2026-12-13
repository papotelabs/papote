//! Ending a conversation through an end action of the plugin that made its folder
//! (`conversation.endPlan`, `conversation.end`; wiki: Core slot handlers, End actions).
//!
//! The filler declares its actions in its manifest; the core asks it what one would do
//! (`endPlan`, read-only), asks it to do it (`end`), and **then ends the conversation itself**,
//! so a failed action leaves the conversation as it was. `conversation.setState` to `ended`
//! keeps the folder, as before.
//!
//! **Ending while a card waits** (wiki: Core slot handlers, Ending while a card waits): with
//! `card`, a pending `confirmation` the filler's own plugin raised through `confirm.ask` with a
//! choice naming the action, the conversation may be working, its turn waiting on that tool
//! call. The core takes the question off the card (so neither a Stop nor another answer
//! interrupts the end once it runs), calls `end`, answers the card `confirmed` with the pick
//! and a one-line `result` so the tool returns, then waits for the turn to stop and ends the
//! conversation. A failed `end` puts the question back: the card stays pending.

use super::plugin_confirm::{HeldAsk, NO_LONGER_WAITS, is_plugin_confirm};
use super::{Engine, EngineError};
use crate::card::{Card, CardBody, CardStatus};
use crate::card_text::{cut, visible};
use crate::confirm::{ConfirmDecision, ConfirmationOutcome, RESULT_MAX};
use crate::conversation::{Conversation, ConversationState, WorkingFolder};
use crate::ids::{CardId, ConversationId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use crate::plugin::working_folder::{Filler, check_path};
use crate::plugin::working_folder_end::{self as end_calls, EndDone, EndPlan, check_options};
use crate::store::ChangeSet;
use serde_json::{Map, Value};

impl Engine {
    /// What ending conversation `id` with `action` would do, asked of the plugin that made its
    /// folder; changes nothing. Errors: `NotFound` for an unknown conversation; `Invalid` for
    /// bad `options`, a conversation with no folder of a filler still added, or an `action`
    /// that filler does not declare; `Plugin` when the filler fails or answers out of shape.
    pub async fn end_plan(
        &self,
        id: &ConversationId,
        action: &str,
        options: Option<&Value>,
    ) -> Result<EndPlan, EngineError> {
        let options = check_options(options).map_err(EngineError::Invalid)?;
        let conv = self.conversation(id).await?;
        let (slug, filler, folder) = self.end_filler(&conv, action).await?;
        let host = self.ports.plugins.as_ref();
        end_calls::end_plan(host, &slug, &filler, id, &folder.path, action, &options)
            .await
            .map_err(EngineError::Plugin)
    }

    /// Ends conversation `id` with `action`: asks the filler to do the action, then, when the
    /// filler removed the folder, clears the saved one (keeping `own_working_folder`, so a
    /// reopen makes a new one) and forgets it for the session; sets `ended`, saves, publishes
    /// and closes its page. Returns the conversation and what the filler said.
    ///
    /// Without `card`, holds the conversation for the whole call (as [`Engine::set_state`]).
    /// With `card`, see the module: the call returns once the turn has stopped.
    ///
    /// Errors, the conversation unchanged in each: `NotFound` (the conversation, or `card`);
    /// `Invalid` as for [`Engine::end_plan`], and for a `card` that is not a confirmation of
    /// this conversation raised by the filler's plugin with a choice `action`; `Conflict`
    /// without `card` unless the conversation is `your-turn` or `done`, with it when the card
    /// was answered or its call has ended (`Ended` when the conversation has ended); `Busy`
    /// while another action holds it, or answers the card; `EndRefused` when the filler
    /// refused, failed or timed out.
    pub async fn end_conversation(
        &self,
        id: &ConversationId,
        action: &str,
        options: Option<&Value>,
        card: Option<&CardId>,
    ) -> Result<(Conversation, EndDone), EngineError> {
        let options = check_options(options).map_err(EngineError::Invalid)?;
        match card {
            None => self.end_on_their_turn(id, action, &options).await,
            Some(card) => self.end_answering(id, action, &options, card).await,
        }
    }

    /// [`Engine::end_conversation`] without a card.
    async fn end_on_their_turn(
        &self,
        id: &ConversationId,
        action: &str,
        options: &Map<String, Value>,
    ) -> Result<(Conversation, EndDone), EngineError> {
        let _hold = self.hold(id)?;
        let conv = self.conversation(id).await?;
        match conv.state {
            ConversationState::YourTurn | ConversationState::Done => {}
            ConversationState::Ended => return Err(EngineError::Ended),
            ConversationState::Working => {
                return Err(EngineError::Conflict(
                    "a turn is running; stop it first".into(),
                ));
            }
            ConversationState::NeedsYou => {
                return Err(EngineError::Conflict(
                    "a card waits for an answer; answer it first".into(),
                ));
            }
        }
        let (slug, filler, folder) = self.end_filler(&conv, action).await?;
        let host = self.ports.plugins.as_ref();
        let done = end_calls::end(host, &slug, &filler, id, &folder.path, action, options)
            .await
            .map_err(EngineError::EndRefused)?;
        let conv = self.mark_ended(conv, done.removed).await?;
        Ok((conv, done))
    }

    /// [`Engine::end_conversation`] with the pending card `card` the turn waits on.
    async fn end_answering(
        &self,
        id: &ConversationId,
        action: &str,
        options: &Map<String, Value>,
        card: &CardId,
    ) -> Result<(Conversation, EndDone), EngineError> {
        let conv = self.conversation(id).await?;
        if conv.state == ConversationState::Ended {
            return Err(EngineError::Ended);
        }
        let (slug, filler, folder) = self.end_filler(&conv, action).await?;
        let answering = self.answering(card)?;
        let (card, title) = self.end_card(id, card, &folder.plugin, action).await?;
        let Some(taken) = self.permits().confirms.remove(&card.id) else {
            return Err(EngineError::Conflict(NO_LONGER_WAITS.into()));
        };
        let host = self.ports.plugins.as_ref();
        let done = match end_calls::end(host, &slug, &filler, id, &folder.path, action, options)
            .await
        {
            Ok(done) => done,
            Err(refusal) => {
                self.hold_again(&card.id, taken).await;
                return Err(EngineError::EndRefused(refusal));
            }
        };
        let mut outcome = ConfirmationOutcome::of(ConfirmDecision::Confirmed, None);
        outcome.pick = Some(action.to_owned());
        outcome.result = Some(result_line(done.message.as_deref(), &title));
        // Read again: a Stop meanwhile expired it; it still says what was done.
        let card = self.card(&card.id).await?;
        self.settle_plugin_confirm(card, outcome, taken).await?;
        drop(answering);
        let conv = self.end_after_turn(id, done.removed).await?;
        Ok((conv, done))
    }

    /// `card` checked for ending `id` with `action`: a pending plugin's `confirmation` of that
    /// conversation, raised by `plugin` (the folder's maker), listing a choice `action`. With
    /// the title of that choice.
    async fn end_card(
        &self,
        id: &ConversationId,
        card: &CardId,
        plugin: &str,
        action: &str,
    ) -> Result<(Card, String), EngineError> {
        let card = self.card(card).await?;
        let data = match &card.body {
            CardBody::Confirmation(data)
                if card.conversation_id == *id && is_plugin_confirm(&card) =>
            {
                data
            }
            _ => {
                return Err(EngineError::Invalid(format!(
                    "card {} is not a plugin's confirmation in conversation {id}",
                    card.id
                )));
            }
        };
        if data.plugin.as_ref().is_none_or(|p| p.id != plugin) {
            return Err(EngineError::Invalid(format!(
                "card {} was not raised by {plugin}, which made the folder",
                card.id
            )));
        }
        let Some(choice) = data.choices.iter().find(|c| c.id == action) else {
            return Err(EngineError::Invalid(format!(
                "card {} lists no choice {action:?}",
                card.id
            )));
        };
        let title = choice.title.clone();
        if card.status != Some(CardStatus::Pending) {
            return Err(EngineError::Conflict(
                "this card was already answered".into(),
            ));
        }
        Ok((card, title))
    }

    /// Holds the question `taken` on card `card` again after a failed end, when the card is
    /// still pending; otherwise (a Stop expired it meanwhile) drops it, which a plugin still
    /// waiting reads as `declined` / `stopped`.
    async fn hold_again(&self, card: &CardId, taken: HeldAsk) {
        let pending = matches!(
            self.ports.store.card(card).await,
            Ok(Some(c)) if c.status == Some(CardStatus::Pending)
        );
        if pending {
            self.permits().confirms.insert(card.clone(), taken);
        }
    }

    /// Ends conversation `id` once its turn has stopped: waits while a loop drives it (the
    /// tool that waited on the card goes on, then the agent's last words), stops a turn that
    /// then waits on another card (the folder is gone), and ends it as
    /// [`Engine::mark_ended`] does, holding it.
    async fn end_after_turn(
        &self,
        id: &ConversationId,
        removed: bool,
    ) -> Result<Conversation, EngineError> {
        let mut stopped = false;
        loop {
            let _hold = match self.hold_when_free(id, None).await {
                Ok(hold) => hold,
                Err(Some(signals)) => {
                    signals.ended.wait().await;
                    continue;
                }
                Err(None) => return Err(EngineError::Conflict(super::shutdown::STOPPING.into())),
            };
            let conv = self.conversation(id).await?;
            let open = matches!(
                conv.state,
                ConversationState::Working | ConversationState::NeedsYou
            );
            if open && !stopped {
                stopped = true;
                drop(_hold);
                match self.stop(id).await {
                    Ok(_) | Err(EngineError::Busy) => continue,
                    Err(e) => return Err(e),
                }
            }
            return self.mark_ended(conv, removed).await;
        }
    }

    /// Ends `conv` after its filler's `end`: clears the saved folder when the filler removed
    /// it (and forgets it for the session), sets `ended`, saves, publishes and closes its page.
    /// The caller holds the conversation.
    async fn mark_ended(
        &self,
        mut conv: Conversation,
        removed: bool,
    ) -> Result<Conversation, EngineError> {
        if removed {
            conv.working_folder = None;
            self.forget_folder(&conv.id);
        }
        conv.state = ConversationState::Ended;
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        self.close_page(&conv.id).await;
        Ok(conv)
    }

    /// The workspace, the filler and the saved folder of `conv` for `action`: the plugin that
    /// made the folder, still added to the workspace, still filling the slot and declaring
    /// `action`. `Invalid` otherwise.
    async fn end_filler(
        &self,
        conv: &Conversation,
        action: &str,
    ) -> Result<(WorkspaceSlug, Filler, WorkingFolder), EngineError> {
        let no_folder = || {
            EngineError::Invalid(format!(
                "conversation {} has no folder of its own to end with an action",
                conv.id
            ))
        };
        let (Some(slug), Some(folder)) = (&conv.workspace, &conv.working_folder) else {
            return Err(no_folder());
        };
        // A saved path that leaves the workspace folder is never handed to a plugin.
        check_path(&folder.path).map_err(EngineError::Invalid)?;
        let plugin = PluginId::parse(&folder.plugin).map_err(|_| no_folder())?;
        let added = self.ports.store.added_plugins(slug).await?;
        if !added.iter().any(|g| g.plugin == plugin) {
            return Err(EngineError::Invalid(format!(
                "{plugin}, which made the folder, is not added to the workspace: it has no end actions"
            )));
        }
        let found = self.ports.plugins.found();
        let filler = end_calls::end_filler(&plugin, &found, action).ok_or_else(|| {
            EngineError::Invalid(format!("{plugin} declares no end action {action:?}"))
        })?;
        Ok((slug.clone(), filler, (**folder).clone()))
    }
}

/// The one line a card answered by an end settles to: the filler's `message`, its first line,
/// else the choice's `title`; made visible and cut to [`RESULT_MAX`].
fn result_line(message: Option<&str>, title: &str) -> String {
    let first = message
        .and_then(|m| m.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or(title);
    cut(&visible(first), RESULT_MAX)
}
