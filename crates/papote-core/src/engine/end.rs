//! Ending a conversation through an end action of the plugin that made its folder
//! (`conversation.endPlan`, `conversation.end`; wiki: Core slot handlers, End actions).
//!
//! The filler declares its actions in its manifest; the core asks it what one would do
//! (`endPlan`, read-only), asks it to do it (`end`), and **then ends the conversation itself**,
//! so a failed action leaves the conversation as it was. `conversation.setState` to `ended`
//! keeps the folder, as before.
//!
//! **Ending while a card waits** ([`Engine::end_through_card`]): the filler's own plugin asked
//! `confirm.ask` with a choice naming the action, and its tool call waits on that card. The
//! plugin cannot serve `end` meanwhile (a wasm component handles one message at a time), so
//! the core does not call it: it answers the card `{ confirmed, choice, options }`, the
//! waiting tool does the action itself in the same call, and the conversation ends, its saved
//! folder cleared, when the turn that made the call completes with that call's result not an
//! error, as `papote.close` ends it. When that turn ends otherwise (stopped, or failed then
//! dismissed), a folder the call removed (its result not an error) is still cleared; the
//! conversation stays open.
//!
//! **Runs inside the folder** are stopped first, on both paths, before the folder's removal
//! can start ([`crate::plugin::working_folder_runs`]).

use super::plugin_confirm::{NO_LONGER_WAITS, is_plugin_confirm};
use super::{Engine, EngineError};
use crate::card::{Card, CardBody, CardStatus};
use crate::confirm::{ConfirmDecision, ConfirmationOutcome};
use crate::conversation::{Conversation, ConversationState, WorkingFolder};
use crate::ids::{CardId, ConversationId, RunId, ToolCallId, WorkspaceSlug};
use crate::message::{Block, Message, Role};
use crate::plugin::names::PluginId;
use crate::plugin::working_folder::{Filler, check_path};
use crate::plugin::working_folder_end::{
    self as end_calls, EndDone, EndPlan, check_against_plan, check_options,
};
use crate::plugin::working_folder_runs::{FOLDER_RUNS_STOP_TIMEOUT, with_warning};
use crate::store::ChangeSet;
use serde_json::Value;

/// A conversation to end when the turn `turn` completes, if the tool call `call` (the one
/// whose card `conversation.end` answered) returned a result that is not an error.
pub(super) struct EndMark {
    turn: RunId,
    call: ToolCallId,
}

impl Engine {
    /// What ending conversation `id` with `action` would do, asked of the plugin that made its
    /// folder; changes nothing. Errors: `NotFound` for an unknown conversation; `Invalid` for
    /// bad `options`, a conversation with no folder of a filler still added or with a folder
    /// it does not own, or an `action` that filler does not declare; `Plugin` when the filler
    /// fails or answers out of shape.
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

    /// What ending conversation `id` with `action` would do, read from the plan `card` stored for
    /// that choice, without calling the filler (which waits inside its tool: see the module).
    /// Changes nothing. Errors as for [`Engine::end_through_card`]'s card checks, plus `Invalid`
    /// when the card holds no plan for `action`.
    pub async fn end_plan_through_card(
        &self,
        id: &ConversationId,
        action: &str,
        card: &CardId,
    ) -> Result<EndPlan, EngineError> {
        let conv = self.conversation(id).await?;
        let (_, _, folder) = self.end_filler(&conv, action).await?;
        let (card, _) = self.end_card(id, card, &folder.plugin, action).await?;
        stored_plan(&card, action).cloned()
    }

    /// Ends conversation `id` with `action`: holds it for the whole call (as
    /// [`Engine::set_state`]), asks the filler to do the action, then, when the filler removed
    /// the folder, clears the saved one (keeping `own_working_folder`, so a reopen makes a new
    /// one); sets `ended`, saves, forgets the folder for the session (a reopen asks `resolve`
    /// again, the folder kept or not), publishes and closes its page.
    /// Returns the conversation and what the filler said.
    ///
    /// Before the filler is asked, stops the runs inside the folder
    /// ([`Engine::stop_folder_runs`]); one still live is named first among the warnings. They
    /// stay stopped when the filler then refuses.
    ///
    /// Errors, the conversation unchanged in each: `NotFound`; `Invalid` as for
    /// [`Engine::end_plan`]; `Conflict` unless the conversation is `your-turn` or `done`
    /// (`Ended` when it has ended); `Busy` while another action holds it; `EndRefused` when the
    /// filler refused, failed or timed out.
    pub async fn end_conversation(
        &self,
        id: &ConversationId,
        action: &str,
        options: Option<&Value>,
    ) -> Result<(Conversation, EndDone), EngineError> {
        let options = check_options(options).map_err(EngineError::Invalid)?;
        let _hold = self.hold(id)?;
        let mut conv = self.conversation(id).await?;
        match conv.state {
            ConversationState::YourTurn | ConversationState::Done => {}
            ConversationState::Ended => return Err(EngineError::Ended),
            ConversationState::Working => {
                return Err(EngineError::Conflict(
                    "a turn is running; stop it first".into(),
                ));
            }
            ConversationState::NeedsYou | ConversationState::Interrupted => {
                return Err(EngineError::Conflict(
                    "a card waits for an answer; answer it first".into(),
                ));
            }
        }
        let (slug, filler, folder) = self.end_filler(&conv, action).await?;
        let host = self.ports.plugins.as_ref();
        let warning = self.stop_folder_runs(&slug, &folder.path).await;
        let mut done = end_calls::end(host, &slug, &filler, id, &folder.path, action, &options)
            .await
            .map_err(EngineError::EndRefused)?;
        done.warnings = with_warning(warning, std::mem::take(&mut done.warnings));
        if done.removed {
            conv.leave_working_folder();
            // Gone whether the save below succeeds or not.
            self.forget_folder(id);
        }
        conv.state = ConversationState::Ended;
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        // Kept or not, the folder may be removed while it is ended: a reopen asks again.
        self.forget_folder(id);
        self.publish_conversation(&conv);
        self.end_page(&conv).await;
        Ok((conv, done))
    }

    /// Ends conversation `id` with `action` from the end dialog a choice of `card` opened:
    /// `card` is the pending `confirmation` the plugin that made the folder raised with
    /// `confirm.ask`, listing a choice `action`, in a top-level turn whose tool call still
    /// waits on it. Does not call the filler (see the module) and does not hold the
    /// conversation, whose turn runs: answers the card `{ confirmed, choice: action, options }`
    /// and marks the conversation to end when that turn completes. Returns the conversation as
    /// it is now, and the end's warnings (a run inside the folder still live).
    ///
    /// Before the card is answered, so before the waiting tool can remove the folder, stops the
    /// runs inside the folder ([`Engine::stop_folder_runs`]); a card that then turns out to
    /// wait no more has had them stopped all the same.
    ///
    /// Errors, nothing answered in each: `NotFound` (the conversation or the card); `Invalid`
    /// as for [`Engine::end_plan`], and for a card that is not such a card (another
    /// conversation's, another plugin's, no choice `action`, a called agent's); `Conflict` when
    /// the card was answered or its call has ended; `Ended`; `Busy` while it is being answered.
    pub async fn end_through_card(
        &self,
        id: &ConversationId,
        action: &str,
        options: Option<&Value>,
        card: &CardId,
    ) -> Result<(Conversation, Vec<String>), EngineError> {
        let options = check_options(options).map_err(EngineError::Invalid)?;
        let conv = self.conversation(id).await?;
        if conv.state == ConversationState::Ended {
            return Err(EngineError::Ended);
        }
        let (slug, _, folder) = self.end_filler(&conv, action).await?;
        let _answering = self.answering(card)?;
        let (card, call) = self.end_card(id, card, &folder.plugin, action).await?;
        if let Ok(plan) = stored_plan(&card, action) {
            check_against_plan(plan, &options).map_err(EngineError::Invalid)?;
        }
        let warning = self.stop_folder_runs(&slug, &folder.path).await;
        let Some(taken) = self.permits().confirms.remove(&card.id) else {
            // Nobody waits any more (its call ended, Papote restarted): the card closes.
            self.settle_plugin_cards(id, vec![card]).await?;
            return Err(EngineError::Conflict(NO_LONGER_WAITS.into()));
        };
        let mark = EndMark {
            turn: card.turn_id.clone(),
            call,
        };
        // Marked before the plugin is told, so its call cannot complete the turn unseen.
        self.permits().ends.insert(id.clone(), mark);
        let mut outcome = ConfirmationOutcome::of(ConfirmDecision::Confirmed, None);
        outcome.pick = Some(action.to_owned());
        if let Err(e) = self
            .settle_plugin_confirm(card, outcome, Some(options), taken)
            .await
        {
            self.permits().ends.remove(id);
            return Err(e);
        }
        Ok((
            self.conversation(id).await?,
            with_warning(warning, Vec::new()),
        ))
    }

    /// Stops the live runs whose folder lies inside `folder`, the working folder about to be
    /// ended (relative to the workspace `slug`), waiting at most
    /// [`FOLDER_RUNS_STOP_TIMEOUT`]: on Windows a process inside a worktree keeps it from
    /// being removed. A run still live then does not block the end: the warning names it.
    async fn stop_folder_runs(&self, slug: &WorkspaceSlug, folder: &str) -> Option<String> {
        self.ports
            .plugins
            .stop_runs_under(slug, folder, FOLDER_RUNS_STOP_TIMEOUT)
            .await
            .warning()
    }

    /// `card` checked for ending `id` with `action`: a pending plugin's `confirmation` of that
    /// conversation, raised by `plugin` (the folder's maker) in a top-level turn, listing a
    /// choice `action`. With the tool call it waits in.
    async fn end_card(
        &self,
        id: &ConversationId,
        card: &CardId,
        plugin: &str,
        action: &str,
    ) -> Result<(Card, ToolCallId), EngineError> {
        let card = self.card(card).await?;
        let invalid = |why: &str| EngineError::Invalid(format!("card {}: {why}", card.id));
        let (CardBody::Confirmation(data), Some(call)) = (&card.body, &card.tool_call_id) else {
            return Err(invalid("not a plugin's confirmation"));
        };
        if card.conversation_id != *id || !is_plugin_confirm(&card) {
            return Err(invalid(&format!(
                "not a plugin's confirmation in conversation {id}"
            )));
        }
        if data.plugin.as_ref().is_none_or(|p| p.id != plugin) {
            return Err(invalid(&format!(
                "not raised by {plugin}, which made the folder"
            )));
        }
        if !data.choices.iter().any(|c| c.id == action) {
            return Err(invalid(&format!("lists no choice {action:?}")));
        }
        if self.turn(&card.turn_id).await?.is_nested() {
            return Err(invalid("a called agent's card cannot end the conversation"));
        }
        if card.status != Some(CardStatus::Pending) {
            return Err(EngineError::Conflict(
                "this card was already answered".into(),
            ));
        }
        let call = call.clone();
        Ok((card, call))
    }

    /// Whether the top-level turn `turn`, ending with `messages` saved, was marked by
    /// [`Engine::end_through_card`] and the call whose card was answered returned a result that
    /// is not an error: the plugin's tool did the end action and removed the folder, so the
    /// saved folder is cleared from `conv`. A completing turn then ends the conversation; every
    /// other end of the turn (stopped, failed then dismissed) still clears the folder, so the
    /// next turn does not reuse it. A failed call keeps the folder.
    ///
    /// Leaves the mark: the caller takes it with [`Engine::end_mark_saved`] once `conv` is
    /// saved, so an end whose save fails can be tried again with the mark still there.
    pub(super) fn end_mark_clears(
        &self,
        conv: &mut Conversation,
        turn: &RunId,
        messages: &[Message],
    ) -> bool {
        let clears =
            self.permits().ends.get(&conv.id).is_some_and(|mark| {
                mark.turn == *turn && call_succeeded(messages, turn, &mark.call)
            });
        if clears {
            conv.leave_working_folder();
        }
        clears
    }

    /// The end of a top-level turn of `conv` is saved: takes its end mark, and when
    /// [`Engine::end_mark_clears`] cleared the folder (`cleared`), forgets it for the session.
    pub(super) fn end_mark_saved(&self, conv: &ConversationId, cleared: bool) {
        self.permits().ends.remove(conv);
        if cleared {
            self.forget_folder(conv);
        }
    }

    /// Whether `pick`, a choice of the plugin confirmation `card`, is an end action of its
    /// conversation's folder: the card was raised by the plugin that made the folder, still
    /// added and declaring `pick` (as [`Engine::end_through_card`] would accept). Such a choice
    /// is confirmed only through `conversation.end`, which marks the end.
    pub(super) async fn picks_end_action(
        &self,
        card: &Card,
        pick: &str,
    ) -> Result<bool, EngineError> {
        let conv = self.conversation(&card.conversation_id).await?;
        // Whoever owns the folder: in a conversation that only shares it the choice is still
        // an end action, which `conversation.end` then refuses, so it is never confirmed.
        let folder = match self.folder_filler(&conv, pick).await {
            Ok((_, _, folder)) => folder,
            Err(EngineError::Invalid(_)) => return Ok(false),
            Err(e) => return Err(e),
        };
        Ok(matches!(&card.body, CardBody::Confirmation(data)
            if data.plugin.as_ref().is_some_and(|p| p.id == folder.plugin)))
    }

    /// [`Engine::folder_filler`] for a conversation that owns its folder
    /// ([`Conversation::owns_working_folder`]). `Invalid` for one that works in a folder made
    /// for another conversation (prepared with `workingFolder: "caller"`, or proposed in it):
    /// no plan is asked for and nothing is ended, so the folder is never removed or merged
    /// from under its owner.
    async fn end_filler(
        &self,
        conv: &Conversation,
        action: &str,
    ) -> Result<(WorkspaceSlug, Filler, WorkingFolder), EngineError> {
        if conv.working_folder.is_some() && !conv.owns_working_folder() {
            return Err(EngineError::Invalid(format!(
                "conversation {} works in a folder it does not own: only the conversation the \
                 folder was made for ends it with an action",
                conv.id
            )));
        }
        self.folder_filler(conv, action).await
    }

    /// The workspace, the filler and the saved folder of `conv` for `action`: the plugin that
    /// made the folder, still added to the workspace, still filling the slot and declaring
    /// `action`. `Invalid` otherwise. Does not ask whether `conv` owns the folder.
    async fn folder_filler(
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

/// The plan the pending `confirmation` `card` stored for choice `action`.
fn stored_plan<'c>(card: &'c Card, action: &str) -> Result<&'c EndPlan, EngineError> {
    let CardBody::Confirmation(data) = &card.body else {
        return Err(EngineError::Invalid("not a confirmation".into()));
    };
    data.plans
        .as_ref()
        .and_then(|plans| plans.get(action))
        .ok_or_else(|| {
            EngineError::Invalid(format!("card {} holds no end plan for {action:?}", card.id))
        })
}

/// Whether `messages` hold a result of the turn `turn` for its tool call `call` that is not an
/// error.
fn call_succeeded(messages: &[Message], turn: &RunId, call: &ToolCallId) -> bool {
    messages
        .iter()
        .filter(|m| m.turn_id == *turn && m.role == Role::Tool)
        .flat_map(|m| &m.blocks)
        .any(|b| {
            matches!(b, Block::ToolResult { tool_call_id, is_error: false, .. } if tool_call_id == call)
        })
}
